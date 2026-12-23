use std::collections::HashMap;
use std::fs::{self, File};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::{self, BufRead, BufReader, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex};
use std::time::UNIX_EPOCH;

use crate::session_manager::SessionMeta;

use chrono::{DateTime, FixedOffset};
use regex::Regex;
use rusqlite::functions::{Aggregate, Context, FunctionFlags};
use rusqlite::types::ValueRef;
use rusqlite::{Connection, ErrorCode, OpenFlags};
use serde_json::Value;

static FILE_LINK_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\[([^\]]+)\]\(file://[^)]+\)").expect("valid file link regex"));

/// Read the first `head_n` lines and last `tail_n` lines from a file.
/// For small files (< 16 KB), reads all lines once to avoid unnecessary seeking.
pub fn read_head_tail_lines(
    path: &Path,
    head_n: usize,
    tail_n: usize,
) -> io::Result<(Vec<String>, Vec<String>)> {
    let file = File::open(path)?;
    let file_len = file.metadata()?.len();

    // For small files, read all lines once and split
    if file_len < 16_384 {
        let reader = BufReader::new(file);
        let all: Vec<String> = reader.lines().map_while(Result::ok).collect();
        let head = all.iter().take(head_n).cloned().collect();
        let skip = all.len().saturating_sub(tail_n);
        let tail = all.into_iter().skip(skip).collect();
        return Ok((head, tail));
    }

    // Read head lines from the beginning
    let reader = BufReader::new(file);
    let head: Vec<String> = reader.lines().take(head_n).map_while(Result::ok).collect();

    // Seek to last ~16 KB for tail lines
    let seek_pos = file_len.saturating_sub(16_384);
    let mut file2 = File::open(path)?;
    file2.seek(SeekFrom::Start(seek_pos))?;
    let tail_reader = BufReader::new(file2);
    let all_tail: Vec<String> = tail_reader.lines().map_while(Result::ok).collect();

    // Skip first partial line if we seeked into the middle of a line
    let skip_first = if seek_pos > 0 { 1 } else { 0 };
    let usable: Vec<String> = all_tail.into_iter().skip(skip_first).collect();
    let skip = usable.len().saturating_sub(tail_n);
    let tail = usable.into_iter().skip(skip).collect();

    Ok((head, tail))
}

pub fn parse_timestamp_to_ms(value: &Value) -> Option<i64> {
    let raw = value.as_str()?;
    DateTime::parse_from_rfc3339(raw)
        .ok()
        .map(|dt: DateTime<FixedOffset>| dt.timestamp_millis())
}

pub fn extract_text(content: &Value) -> String {
    match content {
        Value::String(text) => text.to_string(),
        Value::Array(items) => items
            .iter()
            .filter_map(extract_text_from_item)
            .filter(|text| !text.trim().is_empty())
            .collect::<Vec<_>>()
            .join("\n"),
        Value::Object(map) => map
            .get("text")
            .and_then(|v| v.as_str())
            .unwrap_or_default()
            .to_string(),
        _ => String::new(),
    }
}

fn extract_text_from_item(item: &Value) -> Option<String> {
    if let Some(text) = item.get("text").and_then(|v| v.as_str()) {
        return Some(text.to_string());
    }

    if let Some(text) = item.get("input_text").and_then(|v| v.as_str()) {
        return Some(text.to_string());
    }

    if let Some(text) = item.get("output_text").and_then(|v| v.as_str()) {
        return Some(text.to_string());
    }

    if let Some(content) = item.get("content") {
        let text = extract_text(content);
        if !text.is_empty() {
            return Some(text);
        }
    }

    None
}

pub fn truncate_summary(text: &str, max_chars: usize) -> String {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    if trimmed.chars().count() <= max_chars {
        return trimmed.to_string();
    }

    let mut result = trimmed.chars().take(max_chars).collect::<String>();
    result.push_str("...");
    result
}

pub fn normalize_title_candidate(text: &str, max_chars: usize) -> Option<String> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return None;
    }

    let without_file_links = FILE_LINK_RE.replace_all(trimmed, "$1");
    let decoded = decode_percent_escapes(without_file_links.as_ref());
    let normalized = decoded.split_whitespace().collect::<Vec<_>>().join(" ");
    if normalized.is_empty() {
        return None;
    }

    Some(truncate_summary(&normalized, max_chars))
}

fn decode_percent_escapes(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut output = Vec::with_capacity(bytes.len());
    let mut i = 0;

    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let hi = hex_value(bytes[i + 1]);
            let lo = hex_value(bytes[i + 2]);
            if let (Some(hi), Some(lo)) = (hi, lo) {
                output.push((hi << 4) | lo);
                i += 3;
                continue;
            }
        }

        output.push(bytes[i]);
        i += 1;
    }

    String::from_utf8_lossy(&output).into_owned()
}

fn hex_value(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

pub fn path_basename(value: &str) -> Option<String> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return None;
    }
    let normalized = trimmed.trim_end_matches(['/', '\\']);
    let last = normalized
        .split(['/', '\\'])
        .next_back()
        .filter(|segment| !segment.is_empty())?;
    Some(last.to_string())
}

pub fn log_scan_error(provider: &str, path: &Path, err: &io::Error) {
    eprintln!(
        "[WARN] provider={provider} failed to read {}: {}",
        path.display(),
        err
    );
}

/// SQLite writers commonly leave the newest state in `<db>-wal` until checkpoint.
/// The source fingerprint therefore covers both the main database and its WAL.
pub fn sqlite_source_state(path: &Path) -> (Option<i64>, Option<i64>) {
    let mut wal_name = path.as_os_str().to_os_string();
    wal_name.push("-wal");
    let candidates = [path.to_path_buf(), PathBuf::from(wal_name)];
    let mut latest_mtime = None;
    let mut total_size = 0_i64;
    let mut found = false;

    for candidate in candidates {
        let Ok(metadata) = fs::metadata(candidate) else {
            continue;
        };
        if !metadata.is_file() {
            continue;
        }
        found = true;
        if let Some(mtime) = metadata
            .modified()
            .ok()
            .and_then(|value| value.duration_since(UNIX_EPOCH).ok())
            .and_then(|value| i64::try_from(value.as_millis()).ok())
        {
            latest_mtime = Some(latest_mtime.map_or(mtime, |current: i64| current.max(mtime)));
        }
        total_size = total_size.saturating_add(i64::try_from(metadata.len()).unwrap_or(i64::MAX));
    }

    (latest_mtime, found.then_some(total_size))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct FileSignature {
    pub revision: u64,
    pub size: u64,
}

impl FileSignature {
    pub(crate) fn from_metadata(metadata: &fs::Metadata) -> Self {
        let mut hash = DefaultHasher::new();
        metadata.modified().ok().hash(&mut hash);
        metadata.len().hash(&mut hash);
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            metadata.dev().hash(&mut hash);
            metadata.ino().hash(&mut hash);
            metadata.ctime().hash(&mut hash);
            metadata.ctime_nsec().hash(&mut hash);
        }
        Self {
            revision: hash.finish(),
            size: metadata.len(),
        }
    }
}

pub(crate) fn file_signature(path: &Path) -> Option<FileSignature> {
    let metadata = fs::metadata(path).ok()?;
    metadata
        .is_file()
        .then(|| FileSignature::from_metadata(&metadata))
}

pub(crate) fn context_signature(paths: &[PathBuf]) -> u64 {
    let mut hasher = DefaultHasher::new();
    for path in paths {
        path.hash(&mut hasher);
        file_signature(path).hash(&mut hasher);
    }
    hasher.finish()
}

struct CachedMetadata {
    signature: FileSignature,
    context: u64,
    meta: SessionMeta,
}

static METADATA_CACHE: LazyLock<Mutex<HashMap<(String, PathBuf), CachedMetadata>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

/// Providers call this after stat-ing the file. Unchanged files reuse the last
/// parsed metadata instead of re-reading file contents on every scan.
pub(crate) fn cached_metadata<F>(
    provider_id: &str,
    path: &Path,
    signature: FileSignature,
    context: u64,
    parse: F,
) -> Option<SessionMeta>
where
    F: FnOnce() -> Option<SessionMeta>,
{
    let key = (provider_id.to_string(), path.to_path_buf());
    if let Ok(cache) = METADATA_CACHE.lock() {
        if let Some(entry) = cache.get(&key) {
            if entry.signature == signature && entry.context == context {
                return Some(entry.meta.clone());
            }
        }
    }
    let meta = parse()?;
    if let Ok(mut cache) = METADATA_CACHE.lock() {
        cache.insert(
            key,
            CachedMetadata {
                signature,
                context,
                meta: meta.clone(),
            },
        );
    }
    Some(meta)
}

// Hash the borrowed columns during the existing GROUP BY scan, including row
// identity and ordering keys so equal-length edits invalidate just that session.
struct TranscriptHash;

impl Aggregate<DefaultHasher, i64> for TranscriptHash {
    fn init(&self, _: &mut Context<'_>) -> rusqlite::Result<DefaultHasher> {
        Ok(DefaultHasher::new())
    }

    fn step(&self, ctx: &mut Context<'_>, hash: &mut DefaultHasher) -> rusqlite::Result<()> {
        for i in 0..ctx.len() {
            let value = ctx.get_raw(i);
            std::mem::discriminant(&value).hash(hash);
            match value {
                ValueRef::Null => {}
                ValueRef::Integer(n) => n.hash(hash),
                ValueRef::Real(n) => n.to_bits().hash(hash),
                ValueRef::Text(bytes) | ValueRef::Blob(bytes) => bytes.hash(hash),
            }
        }
        Ok(())
    }

    fn finalize(&self, _: &mut Context<'_>, hash: Option<DefaultHasher>) -> rusqlite::Result<i64> {
        Ok(hash.map_or(0, |hash| hash.finish() as i64))
    }
}

pub(super) fn register_transcript_hash(connection: &Connection) -> rusqlite::Result<()> {
    connection.create_aggregate_function(
        "transcript_hash",
        -1,
        FunctionFlags::SQLITE_UTF8 | FunctionFlags::SQLITE_DIRECTONLY,
        TranscriptHash,
    )
}

pub(crate) struct ReadonlyDatabase {
    pub connection: Connection,
    _snapshot: Option<tempfile::TempDir>,
}

/// Open a SQLite database read-only with a bounded busy wait. If a read-only
/// mount prevents SQLite from rebuilding the WAL index, retry on a private
/// snapshot of the database and its WAL so committed data is still visible.
pub(crate) fn open_readonly_sqlite(path: &Path, label: &str) -> Result<ReadonlyDatabase, String> {
    let flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    let opened = Connection::open_with_flags(path, flags).and_then(|connection| {
        connection.pragma_update(None, "busy_timeout", 250)?;
        connection.query_row("SELECT count(*) FROM sqlite_schema", [], |_| Ok(()))?;
        Ok(connection)
    });
    match opened {
        Ok(connection) => Ok(ReadonlyDatabase {
            connection,
            _snapshot: None,
        }),
        Err(error)
            if matches!(
                error.sqlite_error_code(),
                Some(ErrorCode::ReadOnly | ErrorCode::CannotOpen)
            ) =>
        {
            open_sqlite_snapshot(path).map_err(|snapshot_error| {
                format!(
                    "Failed to read {label} database {} ({error}), snapshot failed: {snapshot_error}",
                    path.display()
                )
            })
        }
        Err(error) => Err(format!(
            "Failed to open {label} database {}: {error}",
            path.display()
        )),
    }
}

fn open_sqlite_snapshot(path: &Path) -> Result<ReadonlyDatabase, Box<dyn std::error::Error>> {
    let snapshot = tempfile::tempdir()?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(snapshot.path(), fs::Permissions::from_mode(0o700))?;
    }
    let copy = snapshot.path().join("state.db");
    let before = sqlite_source_state(path);
    copy_private_file(path, &copy)?;
    for suffix in ["-wal", "-journal"] {
        let source = PathBuf::from(format!("{}{suffix}", path.to_string_lossy()));
        if source.try_exists()? {
            let target = PathBuf::from(format!("{}{suffix}", copy.to_string_lossy()));
            copy_private_file(&source, &target)?;
        }
    }
    if sqlite_source_state(path) != before {
        return Err("database changed during snapshot".into());
    }
    let connection = Connection::open_with_flags(
        copy,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )?;
    connection.pragma_update(None, "busy_timeout", 250)?;
    Ok(ReadonlyDatabase {
        connection,
        _snapshot: Some(snapshot),
    })
}

fn copy_private_file(source: &Path, target: &Path) -> io::Result<()> {
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    io::copy(&mut File::open(source)?, &mut options.open(target)?)?;
    Ok(())
}

pub(crate) fn is_omp_session_candidate(root: &Path, path: &Path) -> bool {
    if path.extension().and_then(|value| value.to_str()) != Some("jsonl") {
        return false;
    }
    let Ok(relative) = path.strip_prefix(root) else {
        return true;
    };
    let components: Vec<_> = relative.components().collect();
    if components.len() < 2 {
        return false;
    }
    // OMP 会话的产物目录与会话文件同名（去掉 .jsonl）；其中的 trace/tool JSONL 不是独立会话。
    for index in 0..components.len().saturating_sub(1) {
        let mut ancestor = root.to_path_buf();
        for component in &components[..=index] {
            ancestor.push(component.as_os_str());
        }
        if ancestor.is_dir() {
            let mut sibling = ancestor.into_os_string();
            sibling.push(".jsonl");
            if PathBuf::from(sibling).is_file() {
                return false;
            }
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use std::fs;

    use tempfile::tempdir;

    use super::{is_omp_session_candidate, normalize_title_candidate, sqlite_source_state};

    #[test]
    fn normalize_title_candidate_decodes_file_links_and_percent_sequences() {
        let title = normalize_title_candidate(
            "[@%E7%A4%BE%E5%9B%A2%E9%A6%96%E9%A1%B5.htm](file:///D:/code/demo-script/web-tools/%E7%A4%BE%E5%9B%A2%E9%A6%96%E9%A1%B5.htm)",
            160,
        );

        assert_eq!(title.as_deref(), Some("@社团首页.htm"));
    }

    #[test]
    fn omp_sidecar_trace_files_are_not_sessions() {
        let dir = tempdir().expect("tempdir");
        let project = dir.path().join("project");
        let session = project.join("2026-06-01T00-00-00-000Z_session-1.jsonl");
        let sidecar_trace = project
            .join("2026-06-01T00-00-00-000Z_session-1")
            .join("changes.jsonl");
        fs::create_dir_all(
            session
                .parent()
                .unwrap()
                .join("2026-06-01T00-00-00-000Z_session-1"),
        )
        .expect("create sidecar");
        fs::write(&session, "{}\n").expect("write session");
        fs::write(&sidecar_trace, "{}\n").expect("write trace");

        assert!(is_omp_session_candidate(dir.path(), &session));
        assert!(!is_omp_session_candidate(dir.path(), &sidecar_trace));
    }

    #[test]
    fn sqlite_source_state_includes_wal_bytes() {
        let dir = tempdir().expect("tempdir");
        let database = dir.path().join("source.db");
        let wal = dir.path().join("source.db-wal");
        fs::write(&database, b"db").expect("write database");
        fs::write(&wal, b"wal!").expect("write wal");

        let (mtime, size) = sqlite_source_state(&database);
        assert!(mtime.is_some());
        assert_eq!(size, Some(6));
    }
}
