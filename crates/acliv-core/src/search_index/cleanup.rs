use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicU64;
use std::sync::{LazyLock, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use chrono::{Duration, Local, Months, NaiveDate, TimeZone};
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};

use crate::session_manager;

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryCleanupScanRequest {
    #[serde(default)]
    pub preset: Option<String>,
    #[serde(default)]
    pub start_date: Option<String>,
    #[serde(default)]
    pub end_date: Option<String>,
    #[serde(default)]
    pub provider_ids: Vec<String>,
    #[serde(default)]
    pub project_paths: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryCleanupExecuteRequest {
    pub scan_token: String,
    #[serde(default)]
    pub delete_files: bool,
    #[serde(default)]
    pub selected_ids: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryCleanupFile {
    pub path: String,
    pub size_bytes: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryCleanupCandidate {
    pub id: String,
    pub provider_id: String,
    pub session_id: String,
    pub title: Option<String>,
    pub project: String,
    pub project_name: String,
    pub last_active_at: Option<i64>,
    pub archived: bool,
    pub message_count: i64,
    pub category: String,
    pub has_index: bool,
    pub has_local: bool,
    pub files: Vec<HistoryCleanupFile>,
    pub file_count: i64,
    pub file_size_bytes: i64,
    pub file_delete_supported: bool,
    pub file_delete_reason: Option<String>,
    pub skip_reason: Option<String>,
    pub dependencies: Vec<String>,
    pub selectable_index: bool,
    pub selectable_files: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryCleanupScanResult {
    pub scan_token: String,
    pub generated_at_ms: i64,
    pub range_start_ms: Option<i64>,
    pub range_end_ms: Option<i64>,
    pub timezone_offset_minutes: i32,
    pub checked_providers: Vec<String>,
    pub failed_providers: Vec<String>,
    pub candidates: Vec<HistoryCleanupCandidate>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryCleanupItemResult {
    pub id: String,
    pub provider_id: String,
    pub session_id: String,
    pub title: Option<String>,
    pub status: String,
    pub db_deleted: bool,
    pub messages_deleted: i64,
    pub files_deleted: i64,
    pub file_bytes_deleted: i64,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryCleanupExecuteResult {
    pub completed_items: i64,
    pub failed_items: i64,
    pub skipped_items: i64,
    pub deleted_db_sessions: i64,
    pub deleted_messages: i64,
    pub deleted_files: i64,
    pub deleted_file_bytes: i64,
    pub excluded_sessions: i64,
    pub db_size_before: i64,
    pub db_size_after: i64,
    pub items: Vec<HistoryCleanupItemResult>,
}

#[derive(Debug, Clone)]
struct PreviewFile {
    path: PathBuf,
    size_bytes: i64,
    mtime_ms: Option<i64>,
}

#[derive(Debug, Clone)]
struct StoredCandidate {
    candidate: HistoryCleanupCandidate,
    source_path: Option<String>,
    index_source_path: Option<String>,
    index_meta_key: Option<String>,
    files: Vec<PreviewFile>,
}

#[derive(Debug, Clone, Default)]
struct StoredPreview {
    candidates: HashMap<String, StoredCandidate>,
}

static PREVIEWS: LazyLock<Mutex<HashMap<String, StoredPreview>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));
static PREVIEW_COUNTER: AtomicU64 = AtomicU64::new(1);

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()
        .and_then(|d| i64::try_from(d.as_millis()).ok())
        .unwrap_or(0)
}

fn parse_date(value: &str) -> Result<NaiveDate, String> {
    NaiveDate::parse_from_str(value.trim(), "%Y-%m-%d")
        .map_err(|_| format!("无效日期: {value}"))
}

fn local_boundary(date: NaiveDate) -> Result<i64, String> {
    let base = date
        .and_hms_opt(0, 0, 0)
        .ok_or_else(|| "无效日期".to_string())?;
    for minute in 0..180 {
        let naive = base + Duration::minutes(minute);
        match Local.from_local_datetime(&naive) {
            chrono::LocalResult::Single(dt) => return Ok(dt.timestamp_millis()),
            chrono::LocalResult::Ambiguous(a, b) => return Ok(a.min(b).timestamp_millis()),
            chrono::LocalResult::None => {}
        }
    }
    Err("无法解析本地时间".to_string())
}

fn resolve_range(
    request: &HistoryCleanupScanRequest,
) -> Result<(Option<i64>, Option<i64>), String> {
    let preset = request.preset.as_deref().unwrap_or("1y");
    if preset == "custom" {
        let end_text = request.end_date.as_deref().unwrap_or("").trim();
        if end_text.is_empty() {
            return Err("请选择结束日期".to_string());
        }
        let today = Local::now().date_naive();
        let end = parse_date(end_text)?;
        if end > today {
            return Err("结束日期不能晚于今天".to_string());
        }
        let start_date = request
            .start_date
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(parse_date)
            .transpose()?;
        if let Some(start) = start_date {
            if start > end {
                return Err("开始日期不能晚于结束日期".to_string());
            }
        }
        let start_ms = start_date.map(local_boundary).transpose()?;
        let end_exclusive = local_boundary(end + Duration::days(1))?;
        return Ok((start_ms, Some(end_exclusive)));
    }

    let months = match preset {
        "3m" => Months::new(3),
        "6m" => Months::new(6),
        "1y" => Months::new(12),
        _ => return Err("不支持的扫描时间范围".to_string()),
    };
    let cutoff = Local::now()
        .checked_sub_months(months)
        .ok_or_else(|| "无法计算截止时间".to_string())?;
    Ok((None, Some(cutoff.timestamp_millis())))
}

fn trusted_last_active(last_active: Option<i64>, verified: bool) -> Option<i64> {
    verified.then_some(last_active).flatten()
}

fn in_range(last_active: i64, start: Option<i64>, end: Option<i64>) -> bool {
    if let Some(start) = start {
        if last_active < start {
            return false;
        }
    }
    if let Some(end) = end {
        if last_active >= end {
            return false;
        }
    }
    true
}

fn is_shared_virtual_source(provider: &str, source_path: &str) -> bool {
    provider == "hermes" || source_path.contains('#')
}

fn is_allowed_history_file(provider: &str, source_path: &str) -> bool {
    let name = Path::new(source_path)
        .file_name()
        .and_then(|v| v.to_str())
        .unwrap_or_default();
    match provider {
        "claude" => name.ends_with(".jsonl") && !name.starts_with("history."),
        "codex" => {
            (name.ends_with(".jsonl") || name.ends_with(".jsonl.zst"))
                && !name.starts_with("session_index")
        }
        "gemini" => name.ends_with(".json") || name.ends_with(".jsonl"),
        "pi" => name.ends_with(".jsonl"),
        "omp" => name.ends_with(".jsonl") && crate::session_manager::providers::utils::is_omp_session_candidate(
            &crate::paths::get_provider_base_dir(provider).unwrap_or_default(),
            Path::new(source_path),
        ),
        "dsh" => name.starts_with("session."),
        "opencode" | "openclaw" => !is_shared_virtual_source(provider, source_path),
        "hermes" | "zcode" => false,
        _ => false,
    }
}

fn push_file(path: &Path, files: &mut Vec<PathBuf>, seen: &mut HashSet<PathBuf>) -> Result<(), String> {
    let meta = fs::symlink_metadata(path)
        .map_err(|e| format!("无法读取文件 {}: {e}", path.display()))?;
    if meta.file_type().is_symlink() {
        return Err(format!("包含符号链接，拒绝批量删除: {}", path.display()));
    }
    let path = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    if seen.insert(path.clone()) {
        files.push(path);
    }
    Ok(())
}

fn push_tree(path: &Path, files: &mut Vec<PathBuf>, seen: &mut HashSet<PathBuf>) -> Result<(), String> {
    let meta = fs::symlink_metadata(path)
        .map_err(|e| format!("无法读取 {}: {e}", path.display()))?;
    if meta.file_type().is_symlink() {
        return Err(format!("包含符号链接，拒绝批量删除: {}", path.display()));
    }
    if meta.is_file() {
        push_file(path, files, seen)?;
        return Ok(());
    }
    if !meta.is_dir() {
        return Err(format!("不是普通文件或目录: {}", path.display()));
    }
    let mut entries = fs::read_dir(path)
        .map_err(|e| format!("无法读取目录 {}: {e}", path.display()))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| format!("无法读取目录项 {}: {e}", path.display()))?;
    entries.sort_by_key(|entry| entry.file_name());
    for entry in entries {
        push_tree(&entry.path(), files, seen)?;
    }
    Ok(())
}

#[cfg(unix)]
fn same_device(a: &fs::Metadata, b: &fs::Metadata) -> bool {
    use std::os::unix::fs::MetadataExt;
    a.dev() == b.dev()
}

#[cfg(not(unix))]
fn same_device(_a: &fs::Metadata, _b: &fs::Metadata) -> bool {
    true
}

fn collect_local_files(
    provider: &str,
    session_id: &str,
    source_path: &Path,
) -> Result<Vec<PathBuf>, String> {
    let source_text = source_path.to_string_lossy();
    if is_shared_virtual_source(provider, &source_text) {
        return Err("共享数据库只支持清理 ACLIV 内的副本".to_string());
    }
    let mut files = Vec::new();
    let mut seen = HashSet::new();
    push_tree(source_path, &mut files, &mut seen)?;

    match provider {
        "claude" | "omp" => {
            if let (Some(parent), Some(stem)) = (source_path.parent(), source_path.file_stem()) {
                let sidecar = parent.join(stem);
                if let Ok(meta) = fs::symlink_metadata(&sidecar) {
                    if meta.is_dir() {
                        validate_session_artifacts_dir(provider, &sidecar)?;
                    }
                    push_tree(&sidecar, &mut files, &mut seen)?;
                }
            }
        }
        "codex" => {
            let text = source_path.to_string_lossy();
            let base_source = PathBuf::from(text.strip_suffix(".zst").unwrap_or(&text));
            let base_text = base_source.to_string_lossy();
            for counterpart in [
                base_source.clone(),
                PathBuf::from(format!("{base_text}.zst")),
            ] {
                if counterpart != source_path && fs::symlink_metadata(&counterpart).is_ok() {
                    push_tree(&counterpart, &mut files, &mut seen)?;
                }
            }
            if let Ok(root) = crate::paths::get_provider_base_dir(provider) {
                let root_canon = root.canonicalize().unwrap_or(root);
                if let Some(home) = root_canon.parent() {
                    let archived = home.join("archived_sessions");
                    let archived_canon = archived.canonicalize().unwrap_or(archived);
                    let source_canon = source_path.canonicalize().unwrap_or_else(|_| source_path.to_path_buf());
                    let (current_root, alt_root) = if source_canon.starts_with(&root_canon) {
                        (root_canon, archived_canon)
                    } else if source_canon.starts_with(&archived_canon) {
                        (archived_canon, root_canon)
                    } else {
                        (PathBuf::new(), PathBuf::new())
                    };
                    if !current_root.as_os_str().is_empty() {
                        if let Ok(relative) = source_canon.strip_prefix(&current_root) {
                            let relative_text = relative.to_string_lossy();
                            let base = relative_text.strip_suffix(".zst").unwrap_or(&relative_text);
                            for relative_candidate in [
                                relative_text.to_string(),
                                base.to_string(),
                                format!("{base}.zst"),
                            ] {
                                let candidate = alt_root.join(relative_candidate);
                                if candidate != source_path && fs::symlink_metadata(&candidate).is_ok() {
                                    push_tree(&candidate, &mut files, &mut seen)?;
                                }
                            }
                        }
                    }
                }
            }
        }
        "dsh" => {
            if let Some(dir) = source_path.parent() {
                validate_session_artifacts_dir(provider, dir)?;
                push_tree(dir, &mut files, &mut seen)?;
            }
        }
        "opencode" => {
            let message_dir = source_path
                .file_name()
                .and_then(|v| v.to_str())
                .ok_or_else(|| "OpenCode 会话路径缺少会话 ID".to_string())?;
            let storage = source_path
                .parent()
                .and_then(|p| p.parent())
                .ok_or_else(|| "OpenCode 会话路径缺少 storage 目录".to_string())?;
            for id in crate::session_manager::providers::opencode::collect_message_ids_for_delete(
                source_path,
            )? {
                let part_dir = storage.join("part").join(id);
                if fs::symlink_metadata(&part_dir).is_ok() {
                    push_tree(&part_dir, &mut files, &mut seen)?;
                }
            }
            let diff = storage.join("session_diff").join(format!("{message_dir}.json"));
            if fs::symlink_metadata(&diff).is_ok() {
                push_tree(&diff, &mut files, &mut seen)?;
            }
            for session_file in
                crate::session_manager::providers::opencode::find_session_files(storage, session_id)?
            {
                push_tree(&session_file, &mut files, &mut seen)?;
            }
        }
        "gemini" => {
            if let Some(dir) =
                crate::session_manager::providers::gemini::session_artifact_dir(source_path, session_id)
            {
                match fs::symlink_metadata(&dir) {
                    Ok(meta) => {
                        if meta.file_type().is_symlink() || !meta.is_dir() {
                            return Err(format!(
                                "Gemini 会话产物路径不是安全目录: {}",
                                dir.display()
                            ));
                        }
                        crate::session_manager::providers::gemini::validate_session_artifacts_dir(
                            &dir,
                        )?;
                        push_tree(&dir, &mut files, &mut seen)?;
                    }
                    Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
                    Err(err) => {
                        return Err(format!("无法读取 {}: {err}", dir.display()));
                    }
                }
            }
        }
        "pi" | "openclaw" | "zcode" => {}
        _ => {}
    }

    if let Ok(root) = crate::paths::get_provider_base_dir(provider) {
        if let Ok(root_canon) = root.canonicalize() {
            let mut allowed_roots = vec![root_canon.clone()];
            if provider == "codex" {
                if let Some(home) = root_canon.parent() {
                    let archived = home.join("archived_sessions");
                    if let Ok(archived_canon) = archived.canonicalize() {
                        allowed_roots.push(archived_canon);
                    }
                }
            }
            for path in &files {
                let canon = path.canonicalize().unwrap_or_else(|_| path.clone());
                if !allowed_roots.iter().any(|allowed| canon.starts_with(allowed)) {
                    return Err(format!("文件位于来源目录之外: {}", path.display()));
                }
                if let (Ok(a), Ok(b)) = (fs::metadata(&root_canon), fs::metadata(&canon)) {
                    if !same_device(&a, &b) {
                        return Err("来源位于不同挂载点，无法确认归属".to_string());
                    }
                }
            }
        } else {
            return Err("来源根目录当前不可用".to_string());
        }
    }
    Ok(files)
}

fn preview_files(files: &[PathBuf]) -> Result<Vec<PreviewFile>, String> {
    files
        .iter()
        .map(|path| {
            let meta = fs::symlink_metadata(path)
                .map_err(|e| format!("无法读取 {}: {e}", path.display()))?;
            if meta.file_type().is_symlink() || !meta.is_file() {
                return Err(format!("包含非普通文件或符号链接: {}", path.display()));
            }
            Ok(PreviewFile {
                path: path.clone(),
                size_bytes: i64::try_from(meta.len()).unwrap_or(i64::MAX),
                mtime_ms: meta
                    .modified()
                    .ok()
                    .and_then(|v| v.duration_since(UNIX_EPOCH).ok())
                    .map(|v| v.as_millis() as i64),
            })
        })
        .collect()
}

#[derive(Debug, Clone)]
struct IndexEntry {
    provider_id: String,
    session_id: String,
    source_paths: Vec<String>,
    title: Option<String>,
    project: String,
    project_name: String,
    last_active_at: Option<i64>,
    last_active_verified: bool,
    message_count: i64,
    archived: bool,
    meta_key: String,
}

#[derive(Debug, Clone)]
struct LocalEntry {
    title: Option<String>,
    project: String,
    last_active_at: Option<i64>,
    archived: bool,
    source_path: String,
    files: Result<Vec<PathBuf>, String>,
    load_error: Option<String>,
}

fn index_row_meta_key(
    row_id: i64,
    source_path: &str,
    last_active_at: Option<i64>,
    last_active_verified: bool,
    message_count: i64,
    archived: bool,
    raw_mtime: Option<i64>,
    raw_size: Option<i64>,
    source_revision: Option<&str>,
) -> String {
    format!(
        "{row_id}|{source_path}|{last_active_at:?}|{last_active_verified}|{message_count}|{archived}|{raw_mtime:?}|{raw_size:?}|{source_revision:?}"
    )
}

fn current_index_meta_key(
    connection: &Connection,
    provider_id: &str,
    session_id: &str,
) -> Result<String, String> {
    let mut stmt = connection
        .prepare(
            "SELECT s.id, s.source_path, s.last_active_at, s.last_active_verified,
                    s.message_count, s.archived, s.raw_mtime, s.raw_size, s.source_revision
             FROM sessions s
             JOIN sources src ON src.id = s.source_id
             WHERE src.name = ? AND s.provider_session_id = ?
             ORDER BY s.id",
        )
        .map_err(|e| format!("Failed to prepare cleanup index validation query: {e}"))?;
    let rows = stmt
        .query_map(params![provider_id, session_id], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, Option<i64>>(2)?,
                row.get::<_, Option<bool>>(3)?.unwrap_or(false),
                row.get::<_, i64>(4)?,
                row.get::<_, Option<bool>>(5)?.unwrap_or(false),
                row.get::<_, Option<i64>>(6)?,
                row.get::<_, Option<i64>>(7)?,
                row.get::<_, Option<String>>(8)?,
            ))
        })
        .map_err(|e| format!("Failed to query cleanup index validation: {e}"))?;
    let mut keys = Vec::new();
    for row in rows {
        let (id, path, last, verified, count, archived, raw_mtime, raw_size, revision) =
            row.map_err(|e| format!("Failed to read cleanup index validation row: {e}"))?;
        keys.push(index_row_meta_key(
                id,
                &path,
                last,
                verified,
                count,
                archived,
                raw_mtime,
                raw_size,
                revision.as_deref(),
            ));
    }
    Ok(keys.join("\n"))
}

fn load_index_entries(
    connection: &Connection,
    selected: &HashSet<String>,
) -> Result<Vec<IndexEntry>, String> {
    let mut stmt = connection
        .prepare(
            r#"
            SELECT s.id, src.name, s.provider_session_id, s.source_path, s.title,
                   p.display_path, p.display_name, s.last_active_at, s.last_active_verified,
                   s.message_count, s.archived, s.raw_mtime, s.raw_size, s.source_revision,
                   (SELECT MAX(m.ts) FROM messages m WHERE m.session_id = s.id AND m.ts IS NOT NULL)
            FROM sessions s
            JOIN sources src ON src.id = s.source_id
            JOIN projects p ON p.id = s.project_id
            ORDER BY s.last_active_at DESC, s.id DESC
            "#,
        )
        .map_err(|e| format!("Failed to prepare cleanup index query: {e}"))?;
    let rows = stmt
        .query_map([], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, String>(3)?,
                row.get::<_, Option<String>>(4)?,
                row.get::<_, String>(5)?,
                row.get::<_, String>(6)?,
                row.get::<_, Option<i64>>(7)?,
                row.get::<_, Option<bool>>(8)?.unwrap_or(false),
                row.get::<_, i64>(9)?,
                row.get::<_, Option<bool>>(10)?,
                row.get::<_, Option<i64>>(11)?,
                row.get::<_, Option<i64>>(12)?,
                row.get::<_, Option<String>>(13)?,
                row.get::<_, Option<i64>>(14)?,
            ))
        })
        .map_err(|e| format!("Failed to query cleanup index rows: {e}"))?;
    let mut entries: HashMap<(String, String), IndexEntry> = HashMap::new();
    for row in rows {
        let (
            row_id,
            provider,
            session_id,
            source_path,
            title,
            project,
            project_name,
            last_active_at,
            last_active_verified,
            message_count,
            archived,
            raw_mtime,
            raw_size,
            source_revision,
            message_last_ts,
        ) = row.map_err(|e| format!("Failed to read cleanup index row: {e}"))?;
        if !selected.contains(&provider) {
            continue;
        }
        let archived = archived.unwrap_or(false);
        if provider == "omp"
            && crate::session_manager::providers::utils::is_omp_ignored_jsonl_path(
                &crate::paths::get_omp_sessions_dir(),
                Path::new(&source_path),
            )
        {
            continue;
        }
        let row_key = index_row_meta_key(
            row_id,
            &source_path,
            last_active_at,
            last_active_verified,
            message_count,
            archived,
            raw_mtime,
            raw_size,
            source_revision.as_deref(),
        );
        let derived_verified = last_active_verified || message_last_ts.is_some();
        let derived_last_active = match (last_active_verified, last_active_at, message_last_ts) {
            (true, Some(provider_time), Some(message_time)) => {
                Some(provider_time.max(message_time))
            }
            (true, provider_time, message_time) => provider_time.or(message_time),
            (false, _, Some(message_time)) => Some(message_time),
            (false, provider_time, None) => provider_time,
        };
        let key = (provider.clone(), session_id.clone());
        if let Some(entry) = entries.get_mut(&key) {
            if !entry.source_paths.contains(&source_path) {
                entry.source_paths.push(source_path);
            }
            if derived_verified {
                entry.last_active_verified = true;
                entry.last_active_at = match (entry.last_active_at, derived_last_active) {
                    (Some(current), Some(candidate)) => Some(current.max(candidate)),
                    (current, candidate) => current.or(candidate),
                };
            } else if entry.last_active_at.is_none() {
                entry.last_active_at = derived_last_active;
            }
            entry.meta_key.push('\n');
            entry.meta_key.push_str(&row_key);
            continue;
        }
        entries.insert(
            key,
            IndexEntry {
                provider_id: provider,
                session_id,
                source_paths: vec![source_path],
                title,
                project,
                project_name,
                last_active_at: derived_last_active,
                last_active_verified: derived_verified,
                message_count,
                archived,
                meta_key: row_key,
            },
        );
    }
    Ok(entries.into_values().collect())
}

fn fingerprint_db_messages(messages: &[(String, String, String, Option<i64>)]) -> String {
    let mut hash: u64 = 0xcbf29ce484222325;
    let mix = |bytes: &[u8], hash: &mut u64| {
        for byte in bytes {
            *hash ^= u64::from(*byte);
            *hash = hash.wrapping_mul(0x100000001b3);
        }
    };
    mix(&(messages.len() as u64).to_le_bytes(), &mut hash);
    let mut total_len = 0_u64;
    let mut max_ts = 0_i64;
    for (role, kind, content, ts) in messages {
        total_len = total_len.saturating_add(content.len() as u64);
        if let Some(ts) = ts {
            max_ts = max_ts.max(*ts);
        }
        mix(role.as_bytes(), &mut hash);
        mix(kind.as_bytes(), &mut hash);
        mix(&(content.len() as u64).to_le_bytes(), &mut hash);
        mix(&content.as_bytes()[..content.len().min(256)], &mut hash);
    }
    mix(&total_len.to_le_bytes(), &mut hash);
    mix(&max_ts.to_le_bytes(), &mut hash);
    format!("v1:{:016x}:{}:{}:{}", hash, messages.len(), total_len, max_ts)
}

/// Cleanup also covers local-only and retained sessions outside the active list.
#[cfg(feature = "desktop")]
pub fn history_cleanup_projects() -> Result<HashMap<String, HashSet<String>>, String> {
    let mut projects = HashMap::<String, HashSet<String>>::new();
    if super::search_db_exists() {
        let db = super::db::open_readonly_connection()?;
        let mut statement = db.prepare(
            "SELECT DISTINCT src.name, p.display_path FROM projects p
             JOIN sources src ON src.id = p.source_id
             WHERE EXISTS (SELECT 1 FROM sessions s WHERE s.project_id = p.id)
               AND trim(p.display_path) <> ''",
        ).map_err(|e| format!("Failed to prepare cleanup projects: {e}"))?;
        let rows = statement.query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        }).map_err(|e| format!("Failed to query cleanup projects: {e}"))?;
        for row in rows {
            let (provider, project) = row.map_err(|e| format!("Failed to read cleanup project: {e}"))?;
            projects.entry(provider).or_default().insert(project);
        }
    }
    for meta in session_manager::scan_sessions() {
        let project = local_project(&meta);
        if !project.trim().is_empty() {
            projects.entry(meta.provider_id).or_default().insert(project);
        }
    }
    Ok(projects)
}

fn local_project(meta: &crate::session_manager::SessionMeta) -> String {
    meta.cwd
        .clone()
        .or_else(|| meta.project_dir.clone())
        .or_else(|| {
            meta.source_path.as_ref().and_then(|p| {
                Path::new(p.split('#').next().unwrap_or(p))
                    .parent()
                    .map(|v| v.to_string_lossy().to_string())
            })
        })
        .unwrap_or_default()
}

fn project_name_for(project: &str) -> String {
    let trimmed = project.trim_end_matches(['/', '\\']);
    let name = trimmed
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(trimmed)
        .trim();
    if name.is_empty() {
        "Unknown".to_string()
    } else {
        name.to_string()
    }
}

fn check_tree_readable(root: &Path) -> Result<(), String> {
    let mut stack = vec![root.to_path_buf()];
    while let Some(path) = stack.pop() {
        let meta = match fs::symlink_metadata(&path) {
            Ok(meta) => meta,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => continue,
            Err(err) => return Err(format!("无法读取 {}: {err}", path.display())),
        };
        if meta.file_type().is_symlink() {
            continue;
        }
        if meta.is_file() {
            fs::File::open(&path)
                .map_err(|err| format!("无法读取 {}: {err}", path.display()))?;
            continue;
        }
        if !meta.is_dir() {
            return Err(format!("来源包含非普通文件: {}", path.display()));
        }
        let entries = fs::read_dir(&path)
            .map_err(|err| format!("无法读取目录 {}: {err}", path.display()))?;
        for entry in entries {
            let entry = entry.map_err(|err| format!("无法读取目录项 {}: {err}", path.display()))?;
            stack.push(entry.path());
        }
    }
    Ok(())
}

fn check_provider_scan_coverage(provider: &str, root: &Path) -> Result<(), String> {
    if provider == "zcode" {
        for path in [
            root.join("cli/db"),
            root.join("cli/db/db.sqlite"),
            root.join("cli/db/db.sqlite-wal"),
            root.join("cli/db/db.sqlite-shm"),
            root.join("v2/tasks-index.sqlite"),
            root.join("v2/tasks-index.sqlite-wal"),
            root.join("v2/tasks-index.sqlite-shm"),
        ] {
            match fs::symlink_metadata(&path) {
                Ok(meta) if meta.is_file() => {
                    fs::File::open(&path)
                        .map_err(|err| format!("无法读取 {}: {err}", path.display()))?;
                }
                Ok(meta) if meta.is_dir() => check_tree_readable(&path)?,
                Ok(_) => return Err(format!("来源包含非普通文件: {}", path.display())),
                Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
                Err(err) => return Err(format!("无法读取 {}: {err}", path.display())),
            }
        }
        return Ok(());
    }
    if provider == "opencode" {
        fs::read_dir(root)
            .map_err(|err| format!("无法读取来源目录 {}: {err}", root.display()))?;
        let storage = root.join("storage");
        if storage.is_dir() {
            check_tree_readable(&storage)?;
        }
        return Ok(());
    }
    check_tree_readable(root)?;
    if provider == "codex" {
        if let Some(home) = root.parent() {
            let archived = home.join("archived_sessions");
            if archived.exists() {
                check_tree_readable(&archived)?;
            }
        }
    }
    Ok(())
}

fn validate_session_artifacts_dir(provider: &str, dir: &Path) -> Result<(), String> {
    let mut stack = vec![(dir.to_path_buf(), PathBuf::new())];
    while let Some((current, relative)) = stack.pop() {
        let entries = fs::read_dir(&current)
            .map_err(|err| format!("无法读取目录 {}: {err}", current.display()))?;
        for entry in entries {
            let entry = entry.map_err(|err| format!("无法读取目录项 {}: {err}", current.display()))?;
            let path = entry.path();
            let meta = fs::symlink_metadata(&path)
                .map_err(|err| format!("无法读取 {}: {err}", path.display()))?;
            if meta.file_type().is_symlink() {
                return Err(format!("包含符号链接，拒绝删除: {}", path.display()));
            }
            let child_relative = relative.join(entry.file_name());
            if meta.is_dir() {
                if provider == "dsh" {
                    return Err(format!("会话目录包含未知子目录: {}", path.display()));
                }
                stack.push((path, child_relative));
                continue;
            }
            if !meta.is_file() {
                return Err(format!("包含非普通文件: {}", path.display()));
            }
            let components: Vec<String> = child_relative
                .components()
                .filter_map(|component| component.as_os_str().to_str().map(str::to_string))
                .collect();
            let first = components.first().map(String::as_str).unwrap_or_default();
            let name = path.file_name().and_then(|value| value.to_str()).unwrap_or_default();
            let extension = path.extension().and_then(|value| value.to_str()).unwrap_or_default();
            let allowed = match provider {
                "claude" => {
                    if first == "tool-results" && components.len() >= 2 {
                        true
                    } else if first == "subagents" && components.len() >= 2 {
                        matches!(extension, "json" | "jsonl" | "md" | "txt")
                    } else if components.len() == 1 {
                        matches!(extension, "json" | "jsonl" | "md" | "txt")
                    } else {
                        false
                    }
                }
                "omp" => {
                    if components.len() > 1 {
                        matches!(
                            first,
                            "blobs" | "local" | "url-search" | "btw-history"
                        )
                    } else {
                        matches!(extension, "log" | "jsonl" | "json" | "md" | "txt" | "lock")
                            || name.ends_with(".lock.os")
                            || name == "draft-only-session"
                    }
                }
                "dsh" => components.len() == 1 && name.starts_with("session."),
                "gemini" => {
                    components.len() >= 2
                        && matches!(first, "plans" | "tracker" | "tasks")
                }
                _ => false,
            };
            if !allowed {
                return Err(format!("目录包含无法确认归属的文件: {}", path.display()));
            }
        }
    }
    Ok(())
}

fn source_path_outside_provider_root(provider: &str, source_path: &str) -> bool {
    let backing = source_path.split('#').next().unwrap_or(source_path);
    let Ok(root) = crate::paths::get_provider_base_dir(provider) else {
        return true;
    };
    let path = Path::new(backing);
    if path.starts_with(&root) {
        return false;
    }
    if provider == "codex" {
        if let Some(home) = root.parent() {
            return !path.starts_with(home.join("archived_sessions"));
        }
    }
    true
}

pub fn scan_history_cleanup(request: HistoryCleanupScanRequest) -> Result<HistoryCleanupScanResult, String> {
    let (range_start_ms, range_end_ms) = resolve_range(&request)?;
    let all_providers: Vec<String> = crate::paths::provider_ids().map(str::to_string).collect();
    let selected: HashSet<String> = if request.provider_ids.is_empty() {
        all_providers.iter().cloned().collect()
    } else {
        for id in &request.provider_ids {
            if !all_providers.contains(id) {
                return Err(format!("不支持的来源: {id}"));
            }
        }
        request.provider_ids.iter().cloned().collect()
    };
    let project_filter: HashSet<String> = request
        .project_paths
        .iter()
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
        .collect();

    let mut failed_providers: HashSet<String> = HashSet::new();
    for provider in &selected {
        match crate::paths::get_provider_base_dir(provider) {
            Ok(root) if root.exists() => {
                if let Err(err) = check_provider_scan_coverage(provider, &root) {
                    eprintln!(
                        "[WARN] history cleanup provider={provider} coverage failed: {err}"
                    );
                    failed_providers.insert(provider.clone());
                }
            }
            Ok(_) => {
                failed_providers.insert(provider.clone());
            }
            Err(err) => {
                eprintln!("[WARN] history cleanup provider={provider} root failed: {err}");
                failed_providers.insert(provider.clone());
            }
        }
    }

    let scan = session_manager::scan_sessions_with_scope(Some(&selected), &Default::default());
    for provider in scan.failed_providers {
        failed_providers.insert(provider);
    }

    let mut local_entries: HashMap<(String, String), LocalEntry> = HashMap::new();
    let mut children_by_parent: HashMap<(String, String), Vec<String>> = HashMap::new();
    let mut local_metas: Vec<&crate::session_manager::SessionMeta> = Vec::new();
    for meta in &scan.sessions {
        if !selected.contains(&meta.provider_id) {
            continue;
        }
        if let Some(parent) = meta.parent_session_id.as_deref() {
            if !parent.trim().is_empty() {
                children_by_parent
                    .entry((meta.provider_id.clone(), parent.to_string()))
                    .or_default()
                    .push(meta.session_id.clone());
            }
        }
        if let Some(source_path) = meta.source_path.as_deref() {
            if !source_path.trim().is_empty() {
                local_metas.push(meta);
            }
        }
    }

    for meta in local_metas {
        let source_path = meta.source_path.clone().unwrap_or_default();
        let project = local_project(meta);
        let provider_failed = failed_providers.contains(&meta.provider_id);
        let mut last_active_at = if provider_failed {
            None
        } else {
            trusted_last_active(meta.last_active_at, meta.last_active_verified)
        };
        let mut load_error = if provider_failed {
            Some("来源不可用，无法检查".to_string())
        } else {
            None
        };
        if !provider_failed && meta.provider_id == "omp" && last_active_at.is_some() {
            match crate::session_manager::providers::pi::omp_subagent_activity(Path::new(
                &source_path,
            )) {
                Ok(Some(child_last)) => {
                    last_active_at = last_active_at.map(|value| value.max(child_last));
                }
                Ok(None) => {}
                Err(err) => {
                    load_error = Some(err);
                    last_active_at = None;
                }
            }
        }
        let files = if provider_failed {
            Err("来源不可用，无法检查".to_string())
        } else if !is_allowed_history_file(&meta.provider_id, &source_path) {
            Err("文件路径不在允许的清理边界内".to_string())
        } else {
            collect_local_files(&meta.provider_id, &meta.session_id, Path::new(&source_path))
        };
        local_entries.insert(
            (meta.provider_id.clone(), meta.session_id.clone()),
            LocalEntry {
                title: meta.title.clone(),
                project,
                last_active_at,
                archived: meta.archived,
                source_path,
                files,
                load_error,
            },
        );
    }

    let index_entries = if super::db::db_path().exists() {
        let connection = super::db::open_readonly_connection()?;
        load_index_entries(&connection, &selected)?
    } else {
        Vec::new()
    };
    let mut index_map: HashMap<(String, String), IndexEntry> = HashMap::new();
    for entry in index_entries {
        index_map.insert((entry.provider_id.clone(), entry.session_id.clone()), entry);
    }

    let mut keys: HashSet<(String, String)> = HashSet::new();
    keys.extend(local_entries.keys().cloned());
    keys.extend(index_map.keys().cloned());
    let mut keys_sorted: Vec<_> = keys.into_iter().collect();
    keys_sorted.sort();

    let mut merged: HashMap<(String, String), HistoryCleanupCandidate> = HashMap::new();
    let mut stored_parts: HashMap<(String, String), StoredCandidate> = HashMap::new();
    for key in keys_sorted {
        let local = local_entries.get(&key);
        let index = index_map.get(&key);
        let provider_id = key.0.clone();
        let session_id = key.1.clone();
        let project = index
            .map(|entry| entry.project.clone())
            .filter(|value| !value.trim().is_empty())
            .or_else(|| local.map(|entry| entry.project.clone()))
            .unwrap_or_default();
        if !project_filter.is_empty() && !project_filter.contains(&project) {
            continue;
        }
        let project_name = index
            .map(|entry| entry.project_name.clone())
            .unwrap_or_else(|| project_name_for(&project));
        let title = index
            .map(|entry| entry.title.clone())
            .unwrap_or_else(|| local.and_then(|entry| entry.title.clone()));
        let archived = index.map(|entry| entry.archived).unwrap_or(false)
            || local.map(|entry| entry.archived).unwrap_or(false);
        let provider_failed = failed_providers.contains(&provider_id);
        let mut skip_reason: Option<String> = None;
        let mut category = String::new();
        if provider_failed {
            category = "unconfirmed".to_string();
            skip_reason = Some("该来源当前无法完整检查".to_string());
        } else if let Some(entry) = local {
            if let Some(err) = &entry.load_error {
                category = "unconfirmed".to_string();
                skip_reason = Some(format!("无法读取会话内容: {err}"));
            } else if entry.last_active_at.is_none() {
                category = "unconfirmed".to_string();
                skip_reason = Some("缺少可信的最后活动时间".to_string());
            }
        }
        if local.is_none() && category.is_empty() {
            if let Some(entry) = index {
                for source_path in &entry.source_paths {
                    if source_path_outside_provider_root(&provider_id, source_path) {
                        category = "unconfirmed".to_string();
                        skip_reason = Some("来源路径已变更或不在当前来源范围内".to_string());
                        break;
                    }
                    if source_path.contains('#') {
                        continue;
                    }
                    match fs::symlink_metadata(Path::new(source_path)) {
                        Ok(_) => {
                            category = "unconfirmed".to_string();
                            skip_reason = Some("本地来源仍存在但未能完整扫描确认".to_string());
                            break;
                        }
                        Err(err) if err.kind() != std::io::ErrorKind::NotFound => {
                            category = "unconfirmed".to_string();
                            skip_reason = Some(format!("无法检查本地来源: {err}"));
                            break;
                        }
                        Err(_) => {}
                    }
                }
            }
        }
        let local_time = local.and_then(|entry| entry.last_active_at);
        let mut index_time = index.and_then(|entry| {
            trusted_last_active(entry.last_active_at, entry.last_active_verified)
        });
        if local.is_none() && category.is_empty() && provider_id == "omp" {
            if let Some(source_path) = index.and_then(|entry| entry.source_paths.first()) {
                match crate::session_manager::providers::pi::omp_subagent_activity(Path::new(
                    source_path,
                )) {
                    Ok(Some(child_last)) => {
                        index_time = Some(index_time.map_or(child_last, |value| value.max(child_last)));
                    }
                    Ok(None) => {}
                    Err(err) => {
                        category = "unconfirmed".to_string();
                        skip_reason = Some(format!("无法读取 OMP 子代理记录: {err}"));
                    }
                }
            }
        }
        let last_active_at = match (local_time, index_time) {
            (Some(a), Some(b)) => Some(a.max(b)),
            (Some(a), None) => Some(a),
            (None, Some(b)) => Some(b),
            (None, None) => None,
        };
        let reliable_time = last_active_at.is_some();
        if !reliable_time && skip_reason.is_none() {
            category = "unconfirmed".to_string();
            skip_reason = Some("仅能确认创建时间或文件时间，无法判断最后活动".to_string());
        }
        if category.is_empty() {
            if let Some(ts) = last_active_at {
                if !in_range(ts, range_start_ms, range_end_ms) {
                    continue;
                }
            } else {
                category = "unconfirmed".to_string();
                skip_reason = Some("缺少可信的最后活动时间".to_string());
            }
        }
        if category.is_empty() {
            category = match (local.is_some(), index.is_some()) {
                (true, true) => "both".to_string(),
                (false, true) => "index_only".to_string(),
                (true, false) => "local_only".to_string(),
                (false, false) => continue,
            };
        }
        let child_owned_files: HashSet<PathBuf> = children_by_parent
            .get(&key)
            .into_iter()
            .flatten()
            .filter_map(|child| local_entries.get(&(provider_id.clone(), child.clone())))
            .filter_map(|entry| entry.files.as_ref().ok())
            .flatten()
            .cloned()
            .collect();
        let (files, file_delete_supported, file_delete_reason) = if let Some(local) = local {
            match &local.files {
                Ok(paths) => {
                    let owned_paths: Vec<PathBuf> = paths
                        .iter()
                        .filter(|path| !child_owned_files.contains(*path))
                        .cloned()
                        .collect();
                    match preview_files(&owned_paths) {
                        Ok(preview) => (preview, true, None),
                        Err(err) => (Vec::new(), false, Some(err)),
                    }
                }
                Err(err) => (Vec::new(), false, Some(err.clone())),
            }
        } else {
            (Vec::new(), true, None)
        };
        let file_count = files.len() as i64;
        let file_size_bytes: i64 = files.iter().map(|f| f.size_bytes).sum();
        let dependencies: Vec<String> = children_by_parent
            .get(&key)
            .map(|children| {
                children
                    .iter()
                    .map(|child| format!("{provider_id}:{child}"))
                    .collect()
            })
            .unwrap_or_default();
        if category == "local_only" && !file_delete_supported && skip_reason.is_none() {
            category = "unconfirmed".to_string();
            skip_reason = Some(file_delete_reason.clone().unwrap_or_else(|| "不支持删除本地文件".to_string()));
        }
        let has_index = index.is_some();
        let has_local = local.is_some();
        let selectable_index = has_index && category != "unconfirmed" && skip_reason.is_none();
        let selectable_files = has_local
            && file_delete_supported
            && category != "unconfirmed"
            && skip_reason.is_none();
        let candidate = HistoryCleanupCandidate {
            id: format!("{provider_id}:{session_id}"),
            provider_id: provider_id.clone(),
            session_id: session_id.clone(),
            title,
            project,
            project_name,
            last_active_at,
            archived,
            message_count: index.map(|entry| entry.message_count).unwrap_or(0),
            category: category.clone(),
            has_index,
            has_local,
            files: files
                .iter()
                .map(|file| HistoryCleanupFile {
                    path: file.path.to_string_lossy().to_string(),
                    size_bytes: file.size_bytes,
                })
                .collect(),
            file_count,
            file_size_bytes,
            file_delete_supported,
            file_delete_reason: if file_delete_supported {
                None
            } else {
                file_delete_reason
            },
            skip_reason,
            dependencies,
            selectable_index,
            selectable_files,
        };
        let stored = StoredCandidate {
            candidate: candidate.clone(),
            source_path: local.map(|entry| entry.source_path.clone()),
            index_source_path: index
                .and_then(|entry| entry.source_paths.first())
                .cloned(),
            index_meta_key: index.map(|entry| entry.meta_key.clone()),
            files,
        };
        stored_parts.insert(key.clone(), stored);
        merged.insert(key, candidate);
    }

    // Recompute dependencies against the filtered candidate set.
    let candidate_ids: HashSet<String> = merged.values().map(|c| c.id.clone()).collect();
    for candidate in merged.values_mut() {
        if !candidate.dependencies.is_empty()
            && candidate
                .dependencies
                .iter()
                .any(|dep| !candidate_ids.contains(dep))
        {
            candidate.category = "unconfirmed".to_string();
            candidate.skip_reason = Some("包含未纳入本次筛选的关联对话".to_string());
            candidate.selectable_index = false;
            candidate.selectable_files = false;
        }
    }
    for (key, part) in stored_parts.iter_mut() {
        if let Some(c) = merged.get(key) {
            part.candidate = c.clone();
        }
    }

    let token = format!("{}-{}", now_ms(), PREVIEW_COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed));
    if let Ok(mut previews) = PREVIEWS.lock() {
        if previews.len() >= 8 {
            previews.clear();
        }
        previews.insert(
            token.clone(),
            StoredPreview {
                candidates: stored_parts
                    .into_iter()
                    .map(|(key, part)| (format!("{}:{}", key.0, key.1), part))
                    .collect(),
            },
        );
    }

    let mut candidates: Vec<HistoryCleanupCandidate> = merged.into_values().collect();
    candidates.sort_by(|a, b| {
        b.last_active_at
            .unwrap_or(0)
            .cmp(&a.last_active_at.unwrap_or(0))
            .then_with(|| a.provider_id.cmp(&b.provider_id))
            .then_with(|| a.session_id.cmp(&b.session_id))
    });
    let mut checked_providers = all_providers;
    checked_providers.retain(|p| selected.contains(p));
    let mut failed: Vec<String> = failed_providers
        .into_iter()
        .filter(|provider| selected.contains(provider))
        .collect();
    failed.sort();
    Ok(HistoryCleanupScanResult {
        scan_token: token,
        generated_at_ms: now_ms(),
        range_start_ms,
        range_end_ms,
        timezone_offset_minutes: Local::now().offset().local_minus_utc() / 60,
        checked_providers,
        failed_providers: failed,
        candidates,
    })
}

fn verify_files_unchanged(files: &[PreviewFile]) -> Result<(), String> {
    for file in files {
        let meta = fs::symlink_metadata(&file.path)
            .map_err(|_| format!("文件已不存在: {}", file.path.display()))?;
        if meta.file_type().is_symlink() || !meta.is_file() {
            return Err(format!("文件已变为非普通文件: {}", file.path.display()));
        }
        let size = i64::try_from(meta.len()).unwrap_or(i64::MAX);
        let mtime_ms = meta
            .modified()
            .ok()
            .and_then(|v| v.duration_since(UNIX_EPOCH).ok())
            .map(|v| v.as_millis() as i64);
        if size != file.size_bytes || mtime_ms != file.mtime_ms {
            return Err(format!("文件在预览后发生变化: {}", file.path.display()));
        }
    }
    Ok(())
}

fn delete_db_session(
    connection: &Connection,
    provider_id: &str,
    session_id: &str,
    source_path: &str,
    persist_exclusion: bool,
) -> Result<(bool, i64, usize), String> {
    let tx = connection
        .unchecked_transaction()
        .map_err(|e| format!("Failed to start cleanup DB transaction: {e}"))?;
    let rows: Vec<(i64, i64, String)> = {
        let mut stmt = tx
            .prepare(
                "SELECT s.id, src.id, s.source_path FROM sessions s JOIN sources src ON src.id = s.source_id WHERE src.name = ? AND s.provider_session_id = ?",
            )
            .map_err(|e| format!("Failed to prepare cleanup session query: {e}"))?;
        let mapped = stmt
            .query_map(params![provider_id, session_id], |row| {
                Ok((row.get::<_, i64>(0)?, row.get::<_, i64>(1)?, row.get::<_, String>(2)?))
            })
            .map_err(|e| format!("Failed to query cleanup session: {e}"))?;
        mapped
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| format!("Failed to read cleanup session: {e}"))?
    };
    if rows.is_empty() {
        tx.execute(
            "DELETE FROM cleaned_sessions WHERE provider_id = ? AND provider_session_id = ?",
            params![provider_id, session_id],
        )
        .map_err(|e| format!("Failed to clear stale cleanup exclusion: {e}"))?;
        tx.commit().map_err(|e| format!("Failed to commit cleanup transaction: {e}"))?;
        return Ok((false, 0, 0));
    }
    let exclusion_fingerprint = if persist_exclusion {
        let mut messages = Vec::new();
        for (row_id, _, _) in &rows {
            let mut stmt = tx
                .prepare("SELECT role, kind, content_text, ts FROM messages WHERE session_id = ? ORDER BY seq")
                .map_err(|e| format!("Failed to prepare cleanup fingerprint query: {e}"))?;
            let mapped = stmt
                .query_map([*row_id], |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, String>(2)?,
                        row.get::<_, Option<i64>>(3)?,
                    ))
                })
                .map_err(|e| format!("Failed to query cleanup messages: {e}"))?;
            for row in mapped {
                messages.push(row.map_err(|e| format!("Failed to read cleanup message: {e}"))?);
            }
        }
        let base_fingerprint = fingerprint_db_messages(&messages);
        Some(crate::session_manager::history_cleanup_fingerprint(
            provider_id,
            source_path,
            &base_fingerprint,
        )?)
    } else {
        None
    };
    let mut deleted_messages = 0_i64;
    let mut deleted_sessions = 0_usize;
    for (row_id, source_id, source_path) in &rows {
        let count: i64 = tx
            .query_row(
                "SELECT COUNT(*) FROM messages WHERE session_id = ?",
                [*row_id],
                |row| row.get(0),
            )
            .map_err(|e| format!("Failed to count cleanup messages: {e}"))?;
        tx.execute("DELETE FROM messages WHERE session_id = ?", [*row_id])
            .map_err(|e| format!("Failed to delete cleanup messages: {e}"))?;
        tx.execute("DELETE FROM sessions WHERE id = ?", [*row_id])
            .map_err(|e| format!("Failed to delete cleanup session: {e}"))?;
        tx.execute(
            "DELETE FROM sync_log WHERE source_id = ? AND source_path = ?",
            params![source_id, source_path],
        )
        .map_err(|e| format!("Failed to delete cleanup sync log: {e}"))?;
        deleted_messages = deleted_messages.saturating_add(count);
        deleted_sessions += 1;
    }
    tx.execute(
        "DELETE FROM projects WHERE id NOT IN (SELECT DISTINCT project_id FROM sessions)",
        [],
    )
    .map_err(|e| format!("Failed to cleanup empty projects: {e}"))?;
    if let Some(exclusion_fingerprint) = exclusion_fingerprint {
        tx.execute(
            r#"
            INSERT INTO cleaned_sessions (provider_id, provider_session_id, source_path, content_fingerprint)
            VALUES (?, ?, ?, ?)
            ON CONFLICT(provider_id, provider_session_id) DO UPDATE SET
              source_path = excluded.source_path,
              content_fingerprint = excluded.content_fingerprint,
              excluded_at = datetime('now')
            "#,
            params![provider_id, session_id, source_path, exclusion_fingerprint],
        )
        .map_err(|e| format!("Failed to persist cleanup exclusion: {e}"))?;
    } else {
        tx.execute(
            "DELETE FROM cleaned_sessions WHERE provider_id = ? AND provider_session_id = ?",
            params![provider_id, session_id],
        )
        .map_err(|e| format!("Failed to clear cleanup exclusion: {e}"))?;
    }
    tx.commit()
        .map_err(|e| format!("Failed to commit cleanup transaction: {e}"))?;
    Ok((deleted_sessions > 0, deleted_messages, deleted_sessions))
}

fn cleanup_dependency_depth(
    candidates: &HashMap<String, StoredCandidate>,
    id: &str,
    visiting: &mut HashSet<String>,
) -> usize {
    let Some(stored) = candidates.get(id) else {
        return 0;
    };
    if !visiting.insert(id.to_string()) {
        return 0;
    }
    let depth = stored
        .candidate
        .dependencies
        .iter()
        .map(|dependency| cleanup_dependency_depth(candidates, dependency, visiting))
        .max()
        .unwrap_or(0);
    visiting.remove(id);
    depth + usize::from(!stored.candidate.dependencies.is_empty())
}

pub fn execute_history_cleanup(
    request: HistoryCleanupExecuteRequest,
) -> Result<HistoryCleanupExecuteResult, String> {
    if request.selected_ids.is_empty() {
        return Err("请选择要清理的对话".to_string());
    }
    let preview = {
        let previews = PREVIEWS
            .lock()
            .map_err(|_| "History cleanup preview lock is poisoned".to_string())?;
        previews
            .get(&request.scan_token)
            .cloned()
            .ok_or_else(|| "预览已失效，请重新扫描".to_string())?
    };
    let mut selected: HashSet<String> = HashSet::new();
    for id in &request.selected_ids {
        if !preview.candidates.contains_key(id) {
            return Err("选择了不在本次预览中的对话，请重新扫描".to_string());
        }
        selected.insert(id.clone());
    }
    let mut selected_stored = Vec::new();
    let mut seen_selected_ids = HashSet::new();
    for id in &request.selected_ids {
        if !seen_selected_ids.insert(id.clone()) {
            continue;
        }
        let candidate = preview.candidates.get(id).unwrap();
        if !selected.contains(id) {
            continue;
        }
        if candidate.candidate.skip_reason.is_some() || candidate.candidate.category == "unconfirmed" {
            return Err(candidate
                .candidate
                .skip_reason
                .clone()
                .unwrap_or_else(|| "该对话当前不可清理，请重新扫描".to_string()));
        }
        if request.delete_files && candidate.candidate.has_local && !candidate.candidate.file_delete_supported {
            return Err(candidate
                .candidate
                .file_delete_reason
                .clone()
                .unwrap_or_else(|| "无法删除该对话的本地文件，请改选仅清理 ACLIV".to_string()));
        }
        if !request.delete_files && candidate.candidate.category == "local_only" {
            return Err("仅本地对话必须同时删除本地会话文件".to_string());
        }
        if candidate
            .candidate
            .dependencies
            .iter()
            .any(|dep| !selected.contains(dep))
        {
            return Err("关联对话未全部选中，无法执行该组清理".to_string());
        }
        selected_stored.push(candidate.clone());
    }
    selected_stored.sort_by(|a, b| {
        let mut visited_a = HashSet::new();
        let mut visited_b = HashSet::new();
        let depth_a = cleanup_dependency_depth(&preview.candidates, &a.candidate.id, &mut visited_a);
        let depth_b = cleanup_dependency_depth(&preview.candidates, &b.candidate.id, &mut visited_b);
        depth_a
            .cmp(&depth_b)
            .then_with(|| a.candidate.id.cmp(&b.candidate.id))
    });

    let _guard = super::INDEX_WRITE_LOCK
        .lock()
        .map_err(|_| "Search index write lock is poisoned".to_string())?;
    let db_path = super::db::db_path();
    let db_size_before = fs::metadata(&db_path).map(|m| m.len() as i64).unwrap_or(0);
    let connection = super::db::open_connection()?;
    super::schema::run_migrations(&connection)?;

    let mut items = Vec::new();
    let mut completed = 0_i64;
    let mut failed = 0_i64;
    let mut skipped = 0_i64;
    let mut deleted_db_sessions = 0_i64;
    let mut deleted_messages = 0_i64;
    let mut deleted_files = 0_i64;
    let mut deleted_file_bytes = 0_i64;
    let mut excluded_sessions = 0_i64;
    let mut completed_ids: HashSet<String> = HashSet::new();

    for stored in selected_stored {
        let candidate = &stored.candidate;
        let mut item = HistoryCleanupItemResult {
            id: candidate.id.clone(),
            provider_id: candidate.provider_id.clone(),
            session_id: candidate.session_id.clone(),
            title: candidate.title.clone(),
            status: "failed".to_string(),
            db_deleted: false,
            messages_deleted: 0,
            files_deleted: 0,
            file_bytes_deleted: 0,
            error: None,
        };
        if let Err(err) = verify_files_unchanged(&stored.files) {
            item.status = "skipped".to_string();
            item.error = Some(format!("{err}；请重新扫描"));
            skipped += 1;
            items.push(item);
            continue;
        }
        let expected_meta = stored.index_meta_key.as_deref().unwrap_or("");
        if candidate
            .dependencies
            .iter()
            .any(|dependency| !completed_ids.contains(dependency))
        {
            item.status = "skipped".to_string();
            item.error = Some("关联对话未完成清理，已跳过该组".to_string());
            skipped += 1;
            items.push(item);
            continue;
        }
        let current_meta = current_index_meta_key(
            &connection,
            &candidate.provider_id,
            &candidate.session_id,
        )?;
        if current_meta != expected_meta {
            item.status = "skipped".to_string();
            item.error = Some("索引状态在预览后发生变化；请重新扫描".to_string());
            skipped += 1;
            items.push(item);
            continue;
        }

        let mut files_deleted_now = 0_i64;
        let mut bytes_deleted_now = 0_i64;
        if request.delete_files && candidate.has_local {
            let Some(source_path) = stored.source_path.as_deref() else {
                item.status = "failed".to_string();
                item.error = Some("缺少本地会话源路径".to_string());
                failed += 1;
                items.push(item);
                continue;
            };
            match session_manager::delete_cleanup_session(
                &candidate.provider_id,
                &candidate.session_id,
                source_path,
            ) {
                Ok(true) => {
                    let mut remaining = Vec::new();
                    for file in &stored.files {
                        if fs::symlink_metadata(&file.path).is_err() {
                            files_deleted_now += 1;
                            bytes_deleted_now += file.size_bytes;
                        } else {
                            remaining.push(file.path.display().to_string());
                        }
                    }
                    if !remaining.is_empty() {
                        item.status = "failed".to_string();
                        item.error = Some(format!("部分文件未能删除: {}", remaining.join(", ")));
                        item.files_deleted = files_deleted_now;
                        item.file_bytes_deleted = bytes_deleted_now;
                        failed += 1;
                        deleted_files += files_deleted_now;
                        deleted_file_bytes += bytes_deleted_now;
                        items.push(item);
                        continue;
                    }
                }
                Ok(false) => {
                    item.status = "skipped".to_string();
                    item.error = Some("本地会话已不存在".to_string());
                    skipped += 1;
                    items.push(item);
                    continue;
                }
                Err(err) => {
                    item.status = "failed".to_string();
                    item.error = Some(format!("删除本地文件失败: {err}"));
                    failed += 1;
                    items.push(item);
                    continue;
                }
            }
        }
        let persist_exclusion = files_deleted_now == 0;
        let mut db_deleted_now = false;
        if candidate.has_index {
            match delete_db_session(
                &connection,
                &candidate.provider_id,
                &candidate.session_id,
                stored
                    .source_path
                    .as_deref()
                    .or(stored.index_source_path.as_deref())
                    .unwrap_or(""),
                persist_exclusion,
            ) {
                Ok((deleted, messages, _)) => {
                    if !deleted {
                        if files_deleted_now > 0 {
                            item.status = "pending_db".to_string();
                            item.error = Some("原文件已删除，数据库待清理；请重新扫描".to_string());
                            item.files_deleted = files_deleted_now;
                            item.file_bytes_deleted = bytes_deleted_now;
                            failed += 1;
                            deleted_files += files_deleted_now;
                            deleted_file_bytes += bytes_deleted_now;
                            items.push(item);
                            continue;
                        }
                        item.status = "skipped".to_string();
                        item.error = Some("索引内容已变化，请重新扫描".to_string());
                        skipped += 1;
                        items.push(item);
                        continue;
                    }
                    db_deleted_now = true;
                    deleted_db_sessions += 1;
                    deleted_messages = deleted_messages.saturating_add(messages);
                    if persist_exclusion {
                        excluded_sessions += 1;
                    }
                    item.messages_deleted = messages;
                }
                Err(err) => {
                    item.status = if files_deleted_now > 0 { "pending_db" } else { "failed" }.to_string();
                    item.error = Some(if files_deleted_now > 0 {
                        format!("原文件已删除，数据库待清理: {err}")
                    } else {
                        format!("删除索引记录失败: {err}")
                    });
                    failed += 1;
                    if files_deleted_now > 0 {
                        item.files_deleted = files_deleted_now;
                        item.file_bytes_deleted = bytes_deleted_now;
                        deleted_files += files_deleted_now;
                        deleted_file_bytes += bytes_deleted_now;
                    }
                    items.push(item);
                    continue;
                }
            }
        } else if request.delete_files && candidate.has_local {
            if let Err(err) = delete_db_session(
                &connection,
                &candidate.provider_id,
                &candidate.session_id,
                "",
                false,
            ) {
                if files_deleted_now > 0 {
                    item.status = "pending_db".to_string();
                    item.error = Some(format!("原文件已删除，清理记录更新失败: {err}"));
                    failed += 1;
                    item.files_deleted = files_deleted_now;
                    item.file_bytes_deleted = bytes_deleted_now;
                    deleted_files += files_deleted_now;
                    deleted_file_bytes += bytes_deleted_now;
                    items.push(item);
                    continue;
                }
            }
        }
        item.db_deleted = db_deleted_now;
        item.files_deleted = files_deleted_now;
        item.file_bytes_deleted = bytes_deleted_now;
        deleted_files += files_deleted_now;
        deleted_file_bytes += bytes_deleted_now;
        if files_deleted_now == 0 && !db_deleted_now {
            item.status = "skipped".to_string();
            item.error = Some("没有可删除的数据库记录或文件".to_string());
            skipped += 1;
        } else {
            item.status = "completed".to_string();
            completed += 1;
            completed_ids.insert(candidate.id.clone());
        }
        items.push(item);
    }

    if let Ok(mut previews) = PREVIEWS.lock() {
        previews.remove(&request.scan_token);
    }
    let db_size_after = fs::metadata(&db_path).map(|m| m.len() as i64).unwrap_or(db_size_before);
    Ok(HistoryCleanupExecuteResult {
        completed_items: completed,
        failed_items: failed,
        skipped_items: skipped,
        deleted_db_sessions,
        deleted_messages,
        deleted_files,
        deleted_file_bytes,
        excluded_sessions,
        db_size_before,
        db_size_after,
        items,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preset_cutoff_is_strictly_earlier_than_now_minus_months() {
        let request = HistoryCleanupScanRequest {
            preset: Some("3m".to_string()),
            ..Default::default()
        };
        let (start, end) = resolve_range(&request).expect("preset range");
        assert!(start.is_none());
        let expected = Local::now()
            .checked_sub_months(Months::new(3))
            .expect("cutoff")
            .timestamp_millis();
        let end_ms = end.expect("cutoff end");
        assert!((end_ms - expected).abs() <= 100);
        assert!(in_range(end_ms - 1, start, end));
        assert!(!in_range(end_ms, start, end));
        assert!(!in_range(end_ms + 1, start, end));
    }

    #[test]
    fn fallback_timestamps_are_not_treated_as_last_activity() {
        let created_or_file_time = Some(1_800_000_000_000);
        assert_eq!(trusted_last_active(created_or_file_time, false), None);
        assert_eq!(
            trusted_last_active(created_or_file_time, true),
            created_or_file_time
        );
    }

    #[test]
    fn custom_range_includes_whole_local_end_day_and_rejects_invalid() {
        let mut request = HistoryCleanupScanRequest {
            preset: Some("custom".to_string()),
            start_date: Some("2020-04-01".to_string()),
            end_date: Some("2020-04-30".to_string()),
            ..Default::default()
        };
        let (start, end) = resolve_range(&request).expect("custom range");
        let start_ms = local_boundary(NaiveDate::from_ymd_opt(2020, 4, 1).unwrap()).unwrap();
        let end_ms = local_boundary(NaiveDate::from_ymd_opt(2020, 5, 1).unwrap()).unwrap();
        assert_eq!(start, Some(start_ms));
        assert_eq!(end, Some(end_ms));
        assert!(!in_range(start_ms - 1, start, end));
        assert!(in_range(start_ms, start, end));
        assert!(in_range(end_ms - 1, start, end));
        assert!(!in_range(end_ms, start, end));

        request.end_date = None;
        assert!(resolve_range(&request).is_err());
        request.end_date = Some("2020-03-01".to_string());
        assert!(resolve_range(&request).is_err());
        request.start_date = None;
        request.end_date = Some(
            (Local::now().date_naive() + Duration::days(2))
                .format("%Y-%m-%d")
                .to_string(),
        );
        assert!(resolve_range(&request).is_err());
    }

    #[test]
    fn session_artifact_layout_rejects_unknown_files() {
        let dir = tempfile::tempdir().expect("tempdir");
        let claude = dir.path().join("claude-sidecar");
        fs::create_dir_all(claude.join("subagents")).expect("subagents dir");
        fs::create_dir_all(claude.join("tool-results")).expect("tool-results dir");
        fs::write(claude.join("subagents/agent-a.jsonl"), "{}\n").expect("agent transcript");
        fs::write(claude.join("tool-results/result.txt"), "ok").expect("tool result");
        assert!(validate_session_artifacts_dir("claude", &claude).is_ok());
        fs::write(claude.join("unknown.sh"), "echo danger").expect("unknown file");
        assert!(validate_session_artifacts_dir("claude", &claude).is_err());

        let dsh = dir.path().join("dsh-session");
        fs::create_dir_all(&dsh).expect("dsh dir");
        fs::write(dsh.join("session.v4.jsonl.zstd"), "x").expect("session log");
        assert!(validate_session_artifacts_dir("dsh", &dsh).is_ok());
        fs::write(dsh.join("unexpected.txt"), "x").expect("unknown dsh file");
        assert!(validate_session_artifacts_dir("dsh", &dsh).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn unreadable_directory_fails_coverage_check() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().expect("tempdir");
        let locked = dir.path().join("locked");
        fs::create_dir_all(&locked).expect("locked dir");
        fs::set_permissions(&locked, fs::Permissions::from_mode(0o000)).expect("chmod");
        let result = check_tree_readable(dir.path());
        fs::set_permissions(&locked, fs::Permissions::from_mode(0o700)).expect("restore chmod");
        assert!(result.is_err());
    }
}

