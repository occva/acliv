use std::collections::HashMap;
use std::fs::{self, File};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::{self, BufRead, BufReader, Read, Seek, SeekFrom};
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

fn lines_lossy(bytes: &[u8]) -> Vec<String> {
    String::from_utf8_lossy(bytes)
        .lines()
        .map(str::to_string)
        .collect()
}

fn read_head_lines(path: &Path, head_n: usize) -> io::Result<Vec<String>> {
    if head_n == 0 {
        return Ok(Vec::new());
    }
    let mut reader = BufReader::new(File::open(path)?);
    let mut head = Vec::with_capacity(head_n);
    let mut buffer = Vec::new();
    while head.len() < head_n {
        buffer.clear();
        if reader.read_until(b'\n', &mut buffer)? == 0 {
            break;
        }
        let mut raw = buffer.as_slice();
        if let Some(stripped) = raw.strip_suffix(b"\n") {
            raw = stripped;
        }
        if let Some(stripped) = raw.strip_suffix(b"\r") {
            raw = stripped;
        }
        head.push(String::from_utf8_lossy(raw).into_owned());
    }
    Ok(head)
}

fn read_tail_lines(path: &Path, file_len: u64, tail_n: usize) -> io::Result<Vec<String>> {
    if tail_n == 0 || file_len == 0 {
        return Ok(Vec::new());
    }
    let mut reader = File::open(path)?;
    let mut chunks = Vec::new();
    let mut pos = file_len;
    let mut newline_count = 0usize;
    // Read backwards in UTF-8-safe chunks until enough complete tail lines are covered.
    while pos > 0 && newline_count <= tail_n {
        let start = pos.saturating_sub(16_384);
        let len = usize::try_from(pos - start).unwrap_or(16_384);
        let mut buffer = vec![0_u8; len];
        reader.seek(SeekFrom::Start(start))?;
        reader.read_exact(&mut buffer)?;
        newline_count += buffer.iter().filter(|byte| **byte == b'\n').count();
        chunks.push(buffer);
        pos = start;
    }
    let mut bytes = Vec::with_capacity(chunks.iter().map(Vec::len).sum());
    for chunk in chunks.into_iter().rev() {
        bytes.extend_from_slice(&chunk);
    }
    if pos > 0 {
        // Drop the partial first line when the window starts in the middle of a line.
        if let Some(index) = bytes.iter().position(|byte| *byte == b'\n') {
            bytes.drain(..=index);
        } else {
            bytes.clear();
        }
    }
    let all = lines_lossy(&bytes);
    let skip = all.len().saturating_sub(tail_n);
    Ok(all.into_iter().skip(skip).collect())
}

/// Read the first `head_n` lines and last `tail_n` lines from a file.
pub fn read_head_tail_lines(
    path: &Path,
    head_n: usize,
    tail_n: usize,
) -> io::Result<(Vec<String>, Vec<String>)> {
    let file_len = fs::metadata(path)?.len();
    let head = read_head_lines(path, head_n)?;
    let tail = read_tail_lines(path, file_len, tail_n)?;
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

/// Keep visiting siblings after a failed entry, but never report an incomplete
/// directory as a valid manifest. The scanner can still use the files collected.
fn visit_omp_entries(
    dir: &Path,
    entries: impl IntoIterator<Item = io::Result<fs::DirEntry>>,
    mut visit: impl FnMut(&fs::DirEntry) -> io::Result<()>,
) -> io::Result<()> {
    let mut first_error = None;
    for entry in entries {
        let result = match entry {
            Ok(entry) => visit(&entry).map_err(|err| {
                io::Error::new(err.kind(), format!("{}: {err}", entry.path().display()))
            }),
            Err(err) => Err(io::Error::new(err.kind(), format!("{}: {err}", dir.display()))),
        };
        if let Err(err) = result {
            first_error.get_or_insert(err);
        }
    }
    first_error.map_or(Ok(()), Err)
}

/// Enumerate only `<root>/<project>/*.jsonl`, never artifact directories.
pub(crate) fn collect_omp_session_files(root: &Path, files: &mut Vec<PathBuf>) -> Result<(), String> {
    let projects = match fs::read_dir(root) {
        Ok(entries) => entries,
        Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(err) => return Err(format!("Failed to inspect {}: {err}", root.display())),
    };
    visit_omp_entries(root, projects, |entry| {
        let project = entry.path();
        if !project.metadata()?.is_dir() {
            return Ok(());
        }
        visit_omp_entries(&project, fs::read_dir(&project)?, |entry| {
            let path = entry.path();
            if is_omp_session_candidate(root, &path) && path.metadata()?.is_file() {
                files.push(path);
            }
            Ok(())
        })
    })
    .map_err(|err| format!("Failed to inspect OMP sessions: {err}"))
}

pub(crate) fn is_omp_session_candidate(root: &Path, path: &Path) -> bool {
    if path.extension().and_then(|value| value.to_str()) != Some("jsonl") {
        return false;
    }
    let Ok(relative) = path.strip_prefix(root) else {
        return false;
    };
    // omp loads sessions from `<encoded-cwd>/<timestamp>_<sessionId>.jsonl`
    // (docs/session.md, session-listing.ts `listSessionFiles`). Nested JSONL
    // files are session artifacts: traces, blobs metadata, and task subagent
    // transcripts whose headers carry `parentSession` + `forkTrigger: "task"`.
    use std::path::Component::Normal;
    let mut components = relative.components();
    matches!(
        (components.next(), components.next(), components.next()),
        (Some(Normal(_)), Some(Normal(_)), None)
    )
}

pub(crate) fn is_omp_ignored_jsonl_path(root: &Path, path: &Path) -> bool {
    path.extension().and_then(|value| value.to_str()) == Some("jsonl")
        && path.strip_prefix(root).is_ok()
        && !is_omp_session_candidate(root, path)
}

#[cfg(test)]
mod tests {
    use std::fs;

    use tempfile::tempdir;

    use super::{
        collect_omp_session_files, is_omp_ignored_jsonl_path, is_omp_session_candidate,
        normalize_title_candidate, read_head_tail_lines, sqlite_source_state,
    };

    #[test]
    fn normalize_title_candidate_decodes_file_links_and_percent_sequences() {
        let title = normalize_title_candidate(
            "[@%E7%A4%BE%E5%9B%A2%E9%A6%96%E9%A1%B5.htm](file:///D:/code/demo-script/web-tools/%E7%A4%BE%E5%9B%A2%E9%A6%96%E9%A1%B5.htm)",
            160,
        );

        assert_eq!(title.as_deref(), Some("@社团首页.htm"));
    }

    #[test]
    fn omp_only_top_level_session_files_are_candidates() {
        let dir = tempdir().expect("tempdir");
        let project = dir.path().join("project");
        let session = project.join("2026-06-01T00-00-00-000Z_session-1.jsonl");
        let sidecar_dir = project.join("2026-06-01T00-00-00-000Z_session-1");
        let sidecar_trace = sidecar_dir.join("changes.jsonl");
        let subagent = sidecar_dir.join("Reviewer.jsonl");
        let orphan = project.join("orphan-sidecar").join("Reviewer.jsonl");
        fs::create_dir_all(&sidecar_dir).expect("create sidecar");
        fs::create_dir_all(orphan.parent().unwrap()).expect("create orphan sidecar");
        fs::write(&session, "{}\n").expect("write session");
        fs::write(&sidecar_trace, "{}\n").expect("write trace");
        fs::write(&subagent, "{}\n").expect("write subagent transcript");
        fs::write(&orphan, "{}\n").expect("write orphan transcript");

        assert!(is_omp_session_candidate(dir.path(), &session));
        assert!(!is_omp_session_candidate(dir.path(), &sidecar_trace));
        assert!(!is_omp_session_candidate(dir.path(), &subagent));
        assert!(!is_omp_session_candidate(dir.path(), &orphan));
        assert!(is_omp_ignored_jsonl_path(dir.path(), &subagent));
        assert!(!is_omp_ignored_jsonl_path(dir.path(), &session));

        let mut collected = Vec::new();
        collect_omp_session_files(dir.path(), &mut collected).expect("collect omp sessions");
        assert_eq!(collected, vec![session]);
    }

    #[test]
    fn omp_visits_remaining_entries_after_directory_errors() {
        let dir = tempdir().unwrap();
        let project = dir.path().join("healthy");
        fs::create_dir(&project).unwrap();
        let entries = std::iter::once(Err(std::io::ErrorKind::PermissionDenied.into()))
            .chain(fs::read_dir(dir.path()).unwrap());
        let mut seen = Vec::new();
        let result = super::visit_omp_entries(dir.path(), entries, |entry| {
            seen.push(entry.path());
            Ok(())
        });
        assert_eq!(result.unwrap_err().kind(), std::io::ErrorKind::PermissionDenied);
        assert_eq!(seen, [project]);
    }

    #[test]
    fn tail_reader_skips_partial_multibyte_line_when_seeking() {
        let dir = tempdir().expect("tempdir");
        let path = dir.path().join("session.jsonl");
        let huge_multibyte_prefix = "中".repeat(6000);
        let tail = [
            r#"{"timestamp":"2026-11-30T08-30-43.165Z","text":"开头"}"#,
            r#"{"timestamp":"2026-11-30T09:19:05.202Z","text":"中间"}"#,
            r#"{"timestamp":"2026-11-30T09:32:01.251Z","text":"结束"}"#,
        ]
        .join("\n");
        fs::write(&path, format!("{huge_multibyte_prefix}\n{tail}\n")).expect("write session");

        let (head, tail) = read_head_tail_lines(&path, 2, 3).expect("read head/tail");
        assert_eq!(head.len(), 2);
        assert_eq!(tail.len(), 3);
        assert!(tail[2].contains("2026-11-30T09:32:01.251Z"));
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&tail[2])
                .expect("last tail line is complete JSON")
                .get("timestamp")
                .and_then(serde_json::Value::as_str),
            Some("2026-11-30T09:32:01.251Z")
        );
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
