pub mod providers;

use serde::Serialize;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use providers::{claude, codex, dsh, gemini, hermes, openclaw, opencode, pi, zcode};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionMeta {
    pub provider_id: String,
    pub session_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub project_dir: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cwd: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub created_at: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_active_at: Option<i64>,
    #[serde(skip)]
    pub last_active_verified: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source_path: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub resume_command: Option<String>,
    #[serde(skip_serializing_if = "is_false")]
    pub archived: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tokens_used: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parent_session_id: Option<String>,
    #[serde(skip_serializing_if = "is_zero_u32")]
    pub unknown_records: u32,
    #[serde(skip)]
    pub source_mtime: Option<i64>,
    #[serde(skip)]
    pub source_size: Option<i64>,
    #[serde(skip)]
    pub source_rank: u8,
    #[serde(skip)]
    pub scan_stats: bool,
    #[serde(skip)]
    pub source_revision: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionMessage {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub msg_uuid: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parent_uuid: Option<String>,
    pub role: String,
    #[serde(skip_serializing_if = "is_message_kind")]
    pub kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub call_id: Option<String>,
    pub content: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ts: Option<i64>,
    #[serde(skip_serializing_if = "is_false")]
    pub is_sidechain: bool,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub tool_names: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(skip_serializing_if = "is_false")]
    pub is_error: bool,
    #[serde(skip_serializing_if = "is_false")]
    pub truncated: bool,
}

impl SessionMessage {
    pub fn plain(role: String, content: String, ts: Option<i64>) -> Self {
        Self {
            msg_uuid: None,
            parent_uuid: None,
            role,
            kind: "message".to_string(),
            name: None,
            call_id: None,
            content,
            ts,
            is_sidechain: false,
            tool_names: Vec::new(),
            model: None,
            is_error: false,
            truncated: false,
        }
    }

    pub fn structured(
        role: String,
        kind: impl Into<String>,
        name: Option<String>,
        call_id: Option<String>,
        content: String,
        ts: Option<i64>,
    ) -> Self {
        Self {
            msg_uuid: None,
            parent_uuid: None,
            role,
            kind: kind.into(),
            name,
            call_id,
            content,
            ts,
            is_sidechain: false,
            tool_names: Vec::new(),
            model: None,
            is_error: false,
            truncated: false,
        }
    }

    pub fn searchable_text(&self) -> &str {
        if self.kind == "message" {
            self.content.as_str()
        } else {
            ""
        }
    }
}

#[derive(Debug)]
pub struct SessionStats {
    pub tokens_used: Option<i64>,
    pub unknown_records: u32,
    pub model: Option<String>,
}

#[derive(Debug)]
pub struct SessionContent {
    pub messages: Vec<SessionMessage>,
    pub stats: Option<SessionStats>,
}

fn is_false(value: &bool) -> bool {
    !*value
}
fn is_zero_u32(value: &u32) -> bool {
    *value == 0
}

fn is_message_kind(value: &String) -> bool {
    value == "message"
}

#[derive(Debug)]
pub(crate) struct SessionScan {
    pub sessions: Vec<SessionMeta>,
    pub failed_providers: Vec<String>,
}

pub fn scan_sessions() -> Vec<SessionMeta> {
    scan_sessions_with_status().sessions
}

/// Scan metadata for one provider only. Used for first-screen fallback when
/// the index has no usable snapshot yet; message parsing stays in the indexer.
pub fn scan_sessions_for_provider(provider_id: &str) -> Vec<SessionMeta> {
    let providers = HashSet::from([provider_id.to_string()]);
    scan_sessions_with_scope(Some(&providers), &DeferredPaths::new()).sessions
}

pub(crate) type DeferredPaths = HashMap<String, HashSet<PathBuf>>;

fn scan_provider_sessions(
    provider: &str,
    deferred: &HashSet<PathBuf>,
) -> Result<(Vec<SessionMeta>, bool), String> {
    let result = match provider {
        "codex" => Ok(codex::scan_sessions(deferred)),
        "claude" => Ok(claude::scan_sessions()),
        "opencode" => opencode::scan_sessions(),
        "openclaw" => openclaw::scan_sessions(),
        "gemini" => return Ok(gemini::scan_sessions(deferred)),
        "pi" => Ok(pi::scan_sessions()),
        "omp" => return Ok(pi::scan_omp_sessions_partial()),
        "dsh" => Ok(dsh::scan_sessions(deferred)),
        "hermes" => return hermes::scan_sessions_partial(),
        "zcode" => zcode::scan_sessions(),
        other => Err(format!("Unsupported provider: {other}")),
    };
    result.map(|sessions| (sessions, false))
}

pub(crate) fn scan_sessions_with_status() -> SessionScan {
    scan_sessions_with_scope(None, &DeferredPaths::new())
}

pub(crate) fn scan_sessions_with_scope(
    providers: Option<&HashSet<String>>,
    deferred: &DeferredPaths,
) -> SessionScan {
    let empty = HashSet::new();
    let scan = |id: &str| scan_provider_sessions(id, deferred.get(id).unwrap_or(&empty));
    let mut failed_providers = Vec::new();
    let mut groups = Vec::new();
    let mut collect = |id: &str, result| match result {
        Ok((sessions, partial_failure)) => {
            groups.push(sessions);
            if partial_failure {
                failed_providers.push(id.to_string());
            }
        }
        Err(error) => {
            eprintln!("[WARN] provider={id} scan failed: {error}");
            failed_providers.push(id.to_string());
        }
    };
    if let Some(providers) = providers {
        for id in crate::paths::provider_ids().filter(|id| providers.contains(*id)) {
            collect(id, scan(id));
        }
    } else {
        std::thread::scope(|scope| {
            let jobs: Vec<_> = crate::paths::provider_ids()
                .map(|id| (id, scope.spawn(move || scan(id))))
                .collect();
            for (id, job) in jobs {
                collect(
                    id,
                    job.join().unwrap_or_else(|_| Err("scan panicked".into())),
                );
            }
        });
    }
    merge_scanned_sessions(groups, failed_providers)
}

fn merge_scanned_sessions(
    groups: Vec<Vec<SessionMeta>>,
    failed_providers: Vec<String>,
) -> SessionScan {
    let mut by_native_id = HashMap::<(String, String), SessionMeta>::new();
    for mut session in groups.into_iter().flatten() {
        hydrate_source_fingerprint(&mut session);
        let key = (session.provider_id.clone(), session.session_id.clone());
        match by_native_id.get_mut(&key) {
            Some(current) if should_replace_copy(current, &session) => *current = session,
            Some(_) => {}
            None => {
                by_native_id.insert(key, session);
            }
        }
    }

    let mut sessions: Vec<_> = by_native_id.into_values().collect();
    sessions.sort_by(|a, b| {
        let a_ts = a.last_active_at.or(a.created_at).unwrap_or(0);
        let b_ts = b.last_active_at.or(b.created_at).unwrap_or(0);
        b_ts.cmp(&a_ts)
    });
    SessionScan {
        sessions,
        failed_providers,
    }
}

fn hydrate_source_fingerprint(session: &mut SessionMeta) {
    if session.source_mtime.is_some() && session.source_size.is_some() {
        return;
    }
    let Some(source_path) = session.source_path.as_deref() else {
        return;
    };
    let backing_path = source_path
        .rsplit_once('#')
        .map_or(source_path, |(path, _)| path);
    let Ok(metadata) = std::fs::metadata(backing_path) else {
        return;
    };
    session.source_mtime.get_or_insert_with(|| {
        metadata
            .modified()
            .ok()
            .and_then(|value| value.duration_since(std::time::UNIX_EPOCH).ok())
            .and_then(|value| i64::try_from(value.as_millis()).ok())
            .unwrap_or(0)
    });
    session
        .source_size
        .get_or_insert_with(|| i64::try_from(metadata.len()).unwrap_or(i64::MAX));
}

fn should_replace_copy(current: &SessionMeta, candidate: &SessionMeta) -> bool {
    (
        candidate.source_rank,
        candidate.source_mtime.unwrap_or(0),
        candidate.source_size.unwrap_or(0),
    ) > (
        current.source_rank,
        current.source_mtime.unwrap_or(0),
        current.source_size.unwrap_or(0),
    )
}

pub(crate) fn history_content_fingerprint(messages: &[SessionMessage]) -> String {
    let mut hash: u64 = 0xcbf29ce484222325;
    let mut mix = |bytes: &[u8]| {
        for byte in bytes {
            hash ^= u64::from(*byte);
            hash = hash.wrapping_mul(0x100000001b3);
        }
    };
    mix(&(messages.len() as u64).to_le_bytes());
    let mut total_len = 0_u64;
    let mut max_ts = 0_i64;
    for message in messages {
        total_len = total_len.saturating_add(message.content.len() as u64);
        if let Some(ts) = message.ts {
            max_ts = max_ts.max(ts);
        }
        mix(message.role.as_bytes());
        mix(message.kind.as_bytes());
        mix(&(message.content.len() as u64).to_le_bytes());
        mix(&message.content.as_bytes()[..message.content.len().min(256)]);
    }
    mix(&total_len.to_le_bytes());
    mix(&max_ts.to_le_bytes());
    format!("v1:{:016x}:{}:{}:{}", hash, messages.len(), total_len, max_ts)
}

pub(crate) fn history_cleanup_fingerprint(
    provider_id: &str,
    source_path: &str,
    base_fingerprint: &str,
) -> Result<String, String> {
    if provider_id == "omp" {
        let subagent = crate::session_manager::providers::pi::omp_subagent_fingerprint(
            Path::new(source_path),
        )?;
        return Ok(format!("{base_fingerprint}|{subagent}"));
    }
    Ok(base_fingerprint.to_string())
}

pub fn load_session_content(
    provider_id: &str,
    source_path: &str,
) -> Result<SessionContent, String> {
    let path = Path::new(source_path);
    if provider_id == "zcode" {
        return zcode::load_content(path);
    }
    if matches!(provider_id, "pi" | "omp") {
        let (messages, stats) = pi::load_messages_with_stats(path)?;
        return Ok(SessionContent {
            messages,
            stats: Some(SessionStats {
                tokens_used: stats.tokens_used,
                unknown_records: stats.unknown_records,
                model: stats.model,
            }),
        });
    }
    Ok(SessionContent {
        messages: load_messages(provider_id, source_path)?,
        stats: None,
    })
}

pub fn load_messages(provider_id: &str, source_path: &str) -> Result<Vec<SessionMessage>, String> {
    let path = Path::new(source_path);
    match provider_id {
        "codex" => codex::load_messages(path),
        "claude" => claude::load_messages(path),
        "opencode" => opencode::load_messages(path),
        "openclaw" => openclaw::load_messages(path),
        "gemini" => gemini::load_messages(path),
        "pi" => pi::load_messages(path),
        "omp" => pi::load_messages(path),
        "dsh" => dsh::load_messages(path),
        "hermes" => hermes::load_messages(path),
        "zcode" => zcode::load_messages(path),
        _ => Err(format!("Unsupported provider: {provider_id}")),
    }
}

pub fn delete_session(
    provider_id: &str,
    session_id: &str,
    source_path: &str,
) -> Result<bool, String> {
    delete_session_inner(provider_id, session_id, source_path, false)
}

/// Cleanup-initiated deletion that avoids mutating shared source-side index
/// files which cannot be coordinated safely with the owning tool/Gateway.
pub fn delete_cleanup_session(
    provider_id: &str,
    session_id: &str,
    source_path: &str,
) -> Result<bool, String> {
    delete_session_inner(provider_id, session_id, source_path, true)
}

fn delete_session_inner(
    provider_id: &str,
    session_id: &str,
    source_path: &str,
    cleanup_mode: bool,
) -> Result<bool, String> {
    if provider_id == "hermes" {
        return Err("Hermes Agent sessions are read-only".to_string());
    }
    if provider_id == "zcode" {
        return Err("ZCode sessions are read-only".to_string());
    }
    let root = crate::paths::get_provider_base_dir(provider_id)?;
    delete_session_with_root(
        provider_id,
        session_id,
        Path::new(source_path),
        &root,
        cleanup_mode,
    )
}

fn delete_session_with_root(
    provider_id: &str,
    session_id: &str,
    source_path: &Path,
    root: &Path,
    cleanup_mode: bool,
) -> Result<bool, String> {
    let validated_root = canonicalize_existing_path(root, "session root")?;
    let source_text = source_path.to_string_lossy();
    let virtual_backing = source_text
        .rsplit_once('#')
        .filter(|(path, id)| !path.is_empty() && !id.is_empty())
        .map(|(path, _)| PathBuf::from(path));
    let validated_source = canonicalize_existing_path(
        virtual_backing.as_deref().unwrap_or(source_path),
        "session source",
    )?;
    let inside_root = validated_source.starts_with(&validated_root);
    let inside_codex_archive = provider_id == "codex"
        && validated_root
            .parent()
            .map(|home| validated_source.starts_with(home.join("archived_sessions")))
            .unwrap_or(false);
    if !inside_root && !inside_codex_archive {
        return Err(format!(
            "Session source path is outside provider root: {}",
            source_path.display()
        ));
    }
    let dispatch_source = if virtual_backing.is_some() {
        source_path
    } else {
        validated_source.as_path()
    };

    match provider_id {
        "codex" => codex::delete_session(&validated_root, dispatch_source, session_id),
        "claude" => claude::delete_session(&validated_root, dispatch_source, session_id),
        "opencode" => {
            // Legacy OpenCode paths are `<storage>/message/<sessionID>`; the
            // provider delete implementation expects the storage root itself.
            let storage_root = dispatch_source
                .parent()
                .and_then(|message_root| message_root.parent())
                .filter(|storage| validated_source.starts_with(storage))
                .unwrap_or(&validated_root);
            opencode::delete_session(storage_root, dispatch_source, session_id)
        }
        "openclaw" => {
            if cleanup_mode {
                openclaw::delete_session_file_only(&validated_root, dispatch_source, session_id)
            } else {
                openclaw::delete_session(&validated_root, dispatch_source, session_id)
            }
        }
        "gemini" => gemini::delete_session(&validated_root, dispatch_source, session_id),
        "pi" => pi::delete_session(&validated_root, dispatch_source, session_id),
        "omp" => pi::delete_omp_session(&validated_root, dispatch_source, session_id),
        "dsh" => dsh::delete_session(&validated_root, dispatch_source, session_id),
        _ => Err(format!("Unsupported provider: {provider_id}")),
    }
}

fn canonicalize_existing_path(path: &Path, label: &str) -> Result<PathBuf, String> {
    if !path.exists() {
        return Err(format!("{label} not found: {}", path.display()));
    }

    path.canonicalize()
        .map_err(|e| format!("Failed to resolve {label} {}: {e}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn rejects_source_path_outside_provider_root() {
        let root = tempdir().expect("tempdir");
        let outside = tempdir().expect("tempdir");
        let source = outside.path().join("session.jsonl");
        std::fs::write(&source, "{}").expect("write source");

        let err = delete_session_with_root("codex", "session-1", &source, root.path(), false)
            .expect_err("expected outside-root path to be rejected");

        assert!(err.contains("outside provider root"));
    }

    #[test]
    fn rejects_missing_source_path() {
        let root = tempdir().expect("tempdir");
        let missing = root.path().join("missing.jsonl");

        let err = delete_session_with_root("codex", "session-1", &missing, root.path(), false)
            .expect_err("expected missing source path to fail");

        assert!(err.contains("session source not found"));
    }
}
