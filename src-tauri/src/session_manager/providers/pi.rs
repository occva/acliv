use std::collections::HashMap;
use std::fs::File;
use std::io::{Read, Seek};
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex};

use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::paths::{get_omp_sessions_dir, get_pi_sessions_dir};
use crate::session_manager::{SessionMessage, SessionMeta};

use super::utils::{
    extract_text, file_signature, log_scan_error, normalize_title_candidate, parse_timestamp_to_ms,
    path_basename, read_head_tail_lines, truncate_summary, FileSignature,
};

const PROVIDER_ID: &str = "pi";
const OMP_PROVIDER_ID: &str = "omp";

pub fn scan_sessions() -> Vec<SessionMeta> {
    scan_sessions_for(PROVIDER_ID, get_pi_sessions_dir())
}

pub fn scan_omp_sessions() -> Vec<SessionMeta> {
    scan_sessions_for(OMP_PROVIDER_ID, get_omp_sessions_dir())
}

fn scan_sessions_for(provider_id: &str, root: PathBuf) -> Vec<SessionMeta> {
    let mut files = Vec::new();
    collect_jsonl_files(provider_id, &root, &root, &mut files);
    files
        .into_iter()
        .filter_map(|path| {
            let signature = file_signature(&path)?;
            super::utils::cached_metadata(provider_id, &path, signature, 0, || {
                let mut meta = parse_session(&path, provider_id)?;
                meta.source_revision = Some(signature.revision.to_string());
                Some(meta)
            })
        })
        .collect()
}

pub fn load_messages(path: &Path) -> Result<Vec<SessionMessage>, String> {
    load_messages_with_stats(path).map(|(messages, _)| messages)
}

const APPEND_CACHE_LIMIT: usize = 64;

#[derive(Default)]
struct PiAppendState {
    signature: Option<FileSignature>,
    offset: u64,
    prefix: Sha256,
    messages: Vec<SessionMessage>,
    tool_names: HashMap<String, String>,
    stats: PiStats,
}

static PI_APPEND_CACHE: LazyLock<Mutex<HashMap<PathBuf, PiAppendState>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

pub(crate) fn load_messages_with_stats(
    path: &Path,
) -> Result<(Vec<SessionMessage>, PiStats), String> {
    let mut file = File::open(path).map_err(|e| format!("Failed to open Pi session file: {e}"))?;
    let metadata = file.metadata().map_err(|e| e.to_string())?;
    let signature = FileSignature::from_metadata(&metadata);
    let mut state = PI_APPEND_CACHE
        .lock()
        .ok()
        .and_then(|mut cache| cache.remove(path))
        .unwrap_or_default();
    if state.signature != Some(signature) {
        parse_pi_append(&mut file, &mut state, signature)?;
    }
    let result = (state.messages.clone(), state.stats.clone());
    if let Ok(mut cache) = PI_APPEND_CACHE.lock() {
        if cache.len() >= APPEND_CACHE_LIMIT {
            if let Some(key) = cache.keys().next().cloned() {
                cache.remove(&key);
            }
        }
        cache.insert(path.to_path_buf(), state);
    }
    Ok(result)
}

fn parse_pi_append(
    file: &mut File,
    state: &mut PiAppendState,
    signature: FileSignature,
) -> Result<(), String> {
    if let Some(previous) = state.signature {
        // A rewrite can leave the old tail intact. Verify all consumed bytes
        // on the same handle used to read the appended records.
        let mut prefix = Sha256::new();
        let appended = signature.size > previous.size
            && std::io::copy(&mut file.by_ref().take(state.offset), &mut prefix)
                .map_err(|e| e.to_string())?
                == state.offset
            && prefix.finalize() == state.prefix.clone().finalize();
        if !appended {
            *state = PiAppendState::default();
            file.rewind().map_err(|e| e.to_string())?;
        }
    }
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes)
        .map_err(|e| format!("Failed to read Pi session file: {e}"))?;

    let mut position = 0_usize;
    while position < bytes.len() {
        let newline = bytes[position..]
            .iter()
            .position(|byte| *byte == b'\n')
            .map(|offset| position + offset);
        let (end, consume_end, has_newline) = match newline {
            Some(index) => (index, index + 1, true),
            None => (bytes.len(), bytes.len(), false),
        };
        let raw_line = &bytes[position..end];
        let Ok(line) = std::str::from_utf8(raw_line) else {
            if has_newline {
                state.stats.unknown_records = state.stats.unknown_records.saturating_add(1);
                position = consume_end;
                continue;
            }
            break;
        };
        if line.trim().is_empty() {
            if has_newline {
                position = consume_end;
                continue;
            }
            break;
        }
        let value: Value = match serde_json::from_str(line) {
            Ok(value) => value,
            Err(_) => {
                if has_newline {
                    state.stats.unknown_records = state.stats.unknown_records.saturating_add(1);
                    position = consume_end;
                    continue;
                }
                // 末尾不完整行留给下一批，不推进读取进度。
                break;
            }
        };
        accumulate_pi_stats(&mut state.stats, &value);
        let event_type = value.get("type").and_then(Value::as_str);
        let has_legacy_message = value.get("role").is_some() || value.get("content").is_some();
        if event_type.is_none() || event_type == Some("message") {
            if event_type.is_some() || has_legacy_message {
                append_pi_message(&mut state.messages, &mut state.tool_names, &value);
            }
        }
        position = consume_end;
    }

    if position > 0 {
        state.offset = state
            .offset
            .saturating_add(u64::try_from(position).unwrap_or(u64::MAX));
        state.prefix.update(&bytes[..position]);
    }
    state.signature = Some(signature);
    Ok(())
}

fn append_pi_message(
    messages: &mut Vec<SessionMessage>,
    tool_names: &mut HashMap<String, String>,
    value: &Value,
) {
    let role = extract_pi_role(value);
    let msg_uuid = value.get("id").and_then(Value::as_str).map(str::to_string);
    let parent_uuid = value
        .get("parentId")
        .or_else(|| value.get("parent_id"))
        .and_then(Value::as_str)
        .map(str::to_string);
    let ts = extract_pi_timestamp(value);
    let model = value
        .pointer("/message/model")
        .and_then(Value::as_str)
        .map(str::to_string);

    let Some(content) = value
        .get("message")
        .and_then(|message| message.get("content"))
    else {
        let content = extract_pi_content(value);
        if !content.trim().is_empty() {
            messages.push(pi_message(
                msg_uuid,
                parent_uuid,
                role,
                "message",
                None,
                None,
                content,
                ts,
                Vec::new(),
                model.clone(),
                false,
            ));
        }
        return;
    };

    let Some(items) = content.as_array() else {
        let content = extract_text(content);
        if !content.trim().is_empty() {
            messages.push(pi_message(
                msg_uuid,
                parent_uuid,
                role,
                "message",
                None,
                None,
                content,
                ts,
                Vec::new(),
                model.clone(),
                false,
            ));
        }
        return;
    };

    if role == "tool" {
        let call_id = value
            .get("message")
            .and_then(|message| message.get("toolCallId"))
            .and_then(Value::as_str)
            .map(str::to_string);
        let name = value
            .get("message")
            .and_then(|message| message.get("toolName"))
            .and_then(Value::as_str)
            .map(str::to_string)
            .or_else(|| call_id.as_ref().and_then(|id| tool_names.get(id)).cloned());
        let content = extract_pi_content(value);
        if !content.trim().is_empty() {
            messages.push(pi_message(
                msg_uuid,
                parent_uuid,
                "tool".to_string(),
                "tool_result",
                name.clone(),
                call_id,
                content,
                ts,
                name.into_iter().collect(),
                model.clone(),
                value.pointer("/message/isError").and_then(Value::as_bool) == Some(true),
            ));
        }
        return;
    }

    for item in items {
        let item_type = item.get("type").and_then(Value::as_str).unwrap_or("text");
        match item_type {
            "text" => {
                let content = item
                    .get("text")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .trim()
                    .to_string();
                if content.is_empty() {
                    continue;
                }
                messages.push(pi_message(
                    msg_uuid.clone(),
                    parent_uuid.clone(),
                    role.clone(),
                    "message",
                    None,
                    None,
                    content,
                    ts,
                    Vec::new(),
                    model.clone(),
                    false,
                ));
            }
            "thinking" => {
                let content = item
                    .get("thinking")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .trim()
                    .to_string();
                if content.is_empty() {
                    continue;
                }
                messages.push(pi_message(
                    msg_uuid.clone(),
                    parent_uuid.clone(),
                    "assistant".to_string(),
                    "thinking",
                    None,
                    None,
                    content,
                    ts,
                    Vec::new(),
                    model.clone(),
                    false,
                ));
            }
            "toolCall" => {
                let name = item.get("name").and_then(Value::as_str).map(str::to_string);
                let call_id = item.get("id").and_then(Value::as_str).map(str::to_string);
                if let (Some(call_id), Some(name)) = (call_id.clone(), name.clone()) {
                    tool_names.insert(call_id, name);
                }

                let content = format_pi_arguments(item.get("arguments"));
                messages.push(pi_message(
                    msg_uuid.clone(),
                    parent_uuid.clone(),
                    "assistant".to_string(),
                    "tool_use",
                    name.clone(),
                    call_id,
                    content,
                    ts,
                    name.into_iter().collect(),
                    model.clone(),
                    false,
                ));
            }
            "image" | "image_url" => {
                messages.push(pi_message(
                    msg_uuid.clone(),
                    parent_uuid.clone(),
                    role.clone(),
                    "message",
                    None,
                    None,
                    "[Image]".to_string(),
                    ts,
                    Vec::new(),
                    model.clone(),
                    false,
                ));
            }
            _ => {}
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn pi_message(
    msg_uuid: Option<String>,
    parent_uuid: Option<String>,
    role: String,
    kind: impl Into<String>,
    name: Option<String>,
    call_id: Option<String>,
    content: String,
    ts: Option<i64>,
    tool_names: Vec<String>,
    model: Option<String>,
    is_error: bool,
) -> SessionMessage {
    SessionMessage {
        msg_uuid,
        parent_uuid,
        role,
        kind: kind.into(),
        name,
        call_id,
        content,
        ts,
        is_sidechain: false,
        tool_names,
        model,
        is_error,
        truncated: false,
    }
}

fn format_pi_arguments(arguments: Option<&Value>) -> String {
    let Some(arguments) = arguments else {
        return String::new();
    };

    if let Some(text) = arguments.as_str() {
        if let Ok(parsed) = serde_json::from_str::<Value>(text) {
            return serde_json::to_string_pretty(&parsed).unwrap_or_else(|_| text.to_string());
        }
        return text.to_string();
    }

    serde_json::to_string_pretty(arguments).unwrap_or_default()
}

pub fn delete_session(root: &Path, path: &Path, session_id: &str) -> Result<bool, String> {
    delete_session_for(PROVIDER_ID, root, path, session_id)
}

pub fn delete_omp_session(root: &Path, path: &Path, session_id: &str) -> Result<bool, String> {
    delete_session_for(OMP_PROVIDER_ID, root, path, session_id)
}

fn delete_session_for(
    provider_id: &str,
    _root: &Path,
    path: &Path,
    session_id: &str,
) -> Result<bool, String> {
    let meta = parse_session(path, provider_id).ok_or_else(|| {
        format!(
            "Failed to parse {provider_id} session metadata: {}",
            path.display()
        )
    })?;

    if meta.session_id != session_id {
        return Err(format!(
            "{provider_id} session ID mismatch: expected {session_id}, found {}",
            meta.session_id
        ));
    }

    std::fs::remove_file(path).map_err(|e| {
        format!(
            "Failed to delete {provider_id} session file {}: {e}",
            path.display()
        )
    })?;

    Ok(true)
}

#[derive(Default, Clone)]
pub(crate) struct PiStats {
    pub(crate) model: Option<String>,
    pub(crate) tokens_used: Option<i64>,
    pub(crate) unknown_records: u32,
}

fn accumulate_pi_stats(stats: &mut PiStats, value: &Value) {
    match value.get("type").and_then(Value::as_str) {
        Some("session" | "model_change" | "thinking_level_change") => {}
        Some("message") => {
            let Some(message) = value.get("message") else {
                stats.unknown_records = stats.unknown_records.saturating_add(1);
                return;
            };
            if let Some(model) = message.get("model").and_then(Value::as_str) {
                stats.model = Some(model.to_string());
            }
            if message.get("role").and_then(Value::as_str) == Some("assistant") {
                if let Some(tokens) = message
                    .pointer("/usage/totalTokens")
                    .and_then(Value::as_i64)
                    .filter(|value| *value >= 0)
                {
                    stats.tokens_used = Some(stats.tokens_used.unwrap_or(0).saturating_add(tokens));
                }
            }
        }
        None if value.get("role").is_some() || value.get("content").is_some() => {}
        _ => stats.unknown_records = stats.unknown_records.saturating_add(1),
    }
}

fn parse_session(path: &Path, provider_id: &str) -> Option<SessionMeta> {
    let (head, tail) = read_head_tail_lines(path, 40, 30).ok()?;

    let mut session_id = None;
    let mut cwd = None;
    let mut model = None;
    let mut created_at = None;
    let mut title = None;

    for line in &head {
        let value: Value = match serde_json::from_str(line) {
            Ok(parsed) => parsed,
            Err(_) => continue,
        };

        session_id = session_id.or_else(|| extract_pi_session_id(&value));
        cwd = cwd.or_else(|| extract_pi_cwd(&value));
        model = model.or_else(|| extract_pi_model(&value));
        created_at = created_at.or_else(|| extract_pi_timestamp(&value));

        if title.is_none() && extract_pi_role(&value) == "user" {
            title = normalize_title_candidate(&extract_pi_content(&value), 160);
        }
    }

    let mut last_active_at = None;
    let mut summary = None;
    let mut tail_model = None;
    for line in tail.iter().rev() {
        let value: Value = match serde_json::from_str(line) {
            Ok(parsed) => parsed,
            Err(_) => continue,
        };

        tail_model = tail_model
            .or_else(|| {
                value
                    .pointer("/message/model")
                    .and_then(Value::as_str)
                    .map(str::to_string)
            })
            .or_else(|| extract_pi_model(&value));
        last_active_at = last_active_at.or_else(|| extract_pi_timestamp(&value));
        if summary.is_none() {
            let content = extract_pi_content(&value);
            if !content.trim().is_empty() {
                summary = Some(content);
            }
        }

        if last_active_at.is_some() && summary.is_some() {
            break;
        }
    }
    model = tail_model.or(model);

    let session_id = session_id
        .or_else(|| path.file_stem()?.to_str().map(str::to_string))
        .filter(|value| !value.trim().is_empty())?;
    let project_dir = cwd.or_else(|| {
        path.parent()
            .and_then(|parent| parent.to_str())
            .map(str::to_string)
    });
    let title = title.or_else(|| project_dir.as_deref().and_then(path_basename));
    let summary = summary.map(|text| truncate_summary(&text, 160));

    let resume_command =
        (provider_id == OMP_PROVIDER_ID).then(|| format!("omp --resume {session_id}"));

    Some(SessionMeta {
        provider_id: provider_id.to_string(),
        session_id,
        title,
        summary,
        project_dir: project_dir.clone(),
        cwd: project_dir,
        model,
        created_at,
        last_active_at,
        source_path: Some(path.to_string_lossy().to_string()),
        resume_command,
        archived: false,
        tokens_used: None,
        parent_session_id: None,
        unknown_records: 0,
        source_mtime: None,
        source_size: None,
        source_rank: 1,
        scan_stats: false,
        source_revision: None,
    })
}

fn extract_pi_session_id(value: &Value) -> Option<String> {
    if value.get("type").and_then(Value::as_str) == Some("session") {
        return value.get("id").and_then(Value::as_str).map(str::to_string);
    }

    value
        .get("sessionId")
        .or_else(|| value.get("session_id"))
        .or_else(|| value.get("conversationId"))
        .or_else(|| value.get("threadId"))
        .and_then(Value::as_str)
        .map(str::to_string)
}

fn extract_pi_cwd(value: &Value) -> Option<String> {
    value
        .get("cwd")
        .or_else(|| value.get("projectDir"))
        .or_else(|| value.get("project_dir"))
        .or_else(|| value.get("workspace"))
        .and_then(Value::as_str)
        .map(str::to_string)
}

fn extract_pi_model(value: &Value) -> Option<String> {
    value
        .get("model")
        .or_else(|| value.get("modelId"))
        .or_else(|| value.get("model_slug"))
        .and_then(Value::as_str)
        .map(str::to_string)
}

fn extract_pi_role(value: &Value) -> String {
    value
        .get("role")
        .or_else(|| value.get("message").and_then(|message| message.get("role")))
        .and_then(Value::as_str)
        .map(normalize_pi_role)
        .unwrap_or_else(|| "unknown".to_string())
}

fn normalize_pi_role(role: &str) -> String {
    match role {
        "human" => "user".to_string(),
        "ai" | "model" => "assistant".to_string(),
        "toolResult" | "tool_result" => "tool".to_string(),
        other => other.to_string(),
    }
}

fn extract_pi_content(value: &Value) -> String {
    if let Some(content) = value.get("content") {
        return extract_text(content);
    }

    if let Some(text) = value.get("text").and_then(Value::as_str) {
        return text.to_string();
    }

    if let Some(message) = value.get("message") {
        if let Some(content) = message.get("content") {
            return extract_text(content);
        }
        if let Some(text) = message.get("text").and_then(Value::as_str) {
            return text.to_string();
        }
    }

    String::new()
}

fn extract_pi_timestamp(value: &Value) -> Option<i64> {
    value
        .get("timestamp")
        .or_else(|| value.get("createdAt"))
        .or_else(|| value.get("created_at"))
        .or_else(|| value.get("time"))
        .and_then(parse_pi_timestamp_value)
}

fn parse_pi_timestamp_value(value: &Value) -> Option<i64> {
    if let Some(ms) = parse_timestamp_to_ms(value) {
        return Some(ms);
    }

    let raw = value.as_i64()?;
    if raw > 10_000_000_000 {
        Some(raw)
    } else {
        raw.checked_mul(1000)
    }
}

fn collect_jsonl_files(provider_id: &str, root: &Path, current: &Path, files: &mut Vec<PathBuf>) {
    if !current.exists() {
        return;
    }

    let entries = match std::fs::read_dir(current) {
        Ok(entries) => entries,
        Err(err) => {
            log_scan_error(provider_id, current, &err);
            return;
        }
    };

    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_jsonl_files(provider_id, root, &path, files);
        } else if path.extension().and_then(|ext| ext.to_str()) == Some("jsonl") {
            if provider_id == OMP_PROVIDER_ID
                && !super::utils::is_omp_session_candidate(root, &path)
            {
                continue;
            }
            files.push(path);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use tempfile::tempdir;

    use super::*;

    #[test]
    fn omp_sidecar_trace_files_are_not_scanned_as_sessions() {
        let dir = tempdir().expect("tempdir");
        let project = dir.path().join("D--work");
        let session_dir = project.join("2026-06-01T00-00-00-000Z_session-a");
        fs::create_dir_all(&session_dir).expect("create sidecar dir");
        let session = project.join("2026-06-01T00-00-00-000Z_session-a.jsonl");
        fs::write(
            &session,
            r#"{"type":"session","id":"session-a","timestamp":"2026-06-01T00:00:00Z","cwd":"D:\\work"}"#,
        )
        .expect("write session meta");
        fs::write(session_dir.join("changes.jsonl"), "{}\n").expect("write sidecar trace");

        let sessions = scan_sessions_for(OMP_PROVIDER_ID, dir.path().to_path_buf());
        assert_eq!(sessions.len(), 1);
        assert_eq!(sessions[0].session_id, "session-a");
    }

    #[test]
    fn load_messages_reads_appended_records_incrementally() {
        let dir = tempdir().expect("tempdir");
        let path = dir.path().join("append.jsonl");
        let first =
            r#"{"id":"u1","role":"user","content":"first","timestamp":"2026-06-01T00:00:00Z"}"#;
        let second = r#"{"type":"message","message":{"role":"assistant","content":[{"type":"text","text":"second"}],"usage":{"totalTokens":7}}}"#;
        fs::write(&path, format!("{first}\n")).expect("write first record");

        let (messages, stats) = load_messages_with_stats(&path).expect("load first record");
        assert_eq!(messages.len(), 1);
        assert_eq!(messages[0].content, "first");
        assert_eq!(stats.tokens_used, None);

        let half = second.len() / 2;
        fs::OpenOptions::new()
            .append(true)
            .open(&path)
            .and_then(|mut file| std::io::Write::write_all(&mut file, second[..half].as_bytes()))
            .expect("append partial record");
        let (messages, _) = load_messages_with_stats(&path).expect("load with partial record");
        assert_eq!(messages.len(), 1, "incomplete trailing line must wait");

        fs::OpenOptions::new()
            .append(true)
            .open(&path)
            .and_then(|mut file| {
                std::io::Write::write_all(&mut file, second[half..].as_bytes())?;
                std::io::Write::write_all(&mut file, b"\n")
            })
            .expect("complete appended record");
        let (messages, stats) = load_messages_with_stats(&path).expect("load completed append");
        assert_eq!(messages.len(), 2);
        assert_eq!(messages[1].content, "second");
        assert_eq!(stats.tokens_used, Some(7));

        fs::write(&path, format!("{first}\n")).expect("truncate file");
        let (messages, stats) = load_messages_with_stats(&path).expect("reload truncated file");
        assert_eq!(messages.len(), 1);
        assert_eq!(stats.tokens_used, None);

        let dir2 = tempdir().expect("tempdir");
        let path2 = dir2.path().join("replace.jsonl");
        fs::write(&path2, format!("{first}\n")).expect("write replace fixture");
        load_messages_with_stats(&path2).expect("prime replace cache");
        let other = r#"{"id":"u9","role":"user","content":"replacement","timestamp":"2026-06-01T00:00:09Z"}"#;
        fs::write(&path2, format!("{other}\n")).expect("replace file");
        let (messages, _) = load_messages_with_stats(&path2).expect("load replacement");
        assert_eq!(messages.len(), 1);
        assert_eq!(messages[0].content, "replacement");
    }

    #[test]
    fn replacement_and_append_with_identical_tail_invalidates_old_messages() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("session.jsonl");
        let replacement = dir.path().join("new.jsonl");
        let row = |text: &str| format!("{{\"role\":\"user\",\"content\":\"{text}\"}}\n");
        let tail = row(&"x".repeat(2048));
        fs::write(&path, row("old") + &tail).unwrap();
        assert_eq!(load_messages(&path).unwrap()[0].content, "old");
        fs::write(&replacement, row("new") + &tail + &row("next")).unwrap();
        fs::rename(replacement, &path).unwrap();
        let messages = load_messages(&path).unwrap();
        assert_eq!(messages[0].content, "new");
        assert_eq!(messages[2].content, "next");
        fs::write(&path, row("mod") + &tail + &row("next") + &row("last")).unwrap();
        assert_eq!(load_messages(&path).unwrap()[0].content, "mod");
    }

    #[test]
    fn load_messages_preserves_tree_links() {
        let dir = tempdir().expect("tempdir");
        let path = dir.path().join("session.jsonl");
        let content = [
            r#"{"id":"root","sessionId":"session-1","parentId":null,"role":"user","content":"start","timestamp":"2026-06-01T00:00:00Z"}"#,
            r#"{"id":"branch-a","parentId":"root","role":"assistant","content":"answer a","timestamp":"2026-06-01T00:00:01Z"}"#,
            r#"{"id":"branch-b","parentId":"root","role":"assistant","content":"answer b","timestamp":"2026-06-01T00:00:02Z"}"#,
        ]
        .join("\n");
        fs::write(&path, format!("{content}\n")).expect("write pi fixture");

        let messages = load_messages(&path).expect("load messages");

        assert_eq!(messages.len(), 3);
        assert_eq!(messages[1].msg_uuid.as_deref(), Some("branch-a"));
        assert_eq!(messages[1].parent_uuid.as_deref(), Some("root"));
        assert_eq!(messages[2].parent_uuid.as_deref(), Some("root"));
    }

    #[test]
    fn parse_session_uses_session_id_and_cwd() {
        let dir = tempdir().expect("tempdir");
        let project = dir.path().join("D--code");
        fs::create_dir_all(&project).expect("create project");
        let path = project.join("session.jsonl");
        let content = [
            r#"{"type":"session","version":3,"id":"session-1","timestamp":"2026-06-01T00:00:00Z","cwd":"D:\\code"}"#,
            r#"{"type":"model_change","id":"model-1","parentId":null,"timestamp":"2026-06-01T00:00:00Z","provider":"deepseek","modelId":"pi-model"}"#,
            r#"{"id":"msg-1","sessionId":"session-1","cwd":"D:\\code","model":"pi-model","role":"user","content":"build provider","timestamp":1780272000}"#,
            r#"{"id":"msg-2","parentId":"msg-1","role":"assistant","content":"done","timestamp":1780272001000}"#,
        ]
        .join("\n");
        fs::write(&path, format!("{content}\n")).expect("write pi fixture");

        let meta = parse_session(&path, PROVIDER_ID).expect("parse session");

        assert_eq!(meta.provider_id, "pi");
        assert_eq!(meta.session_id, "session-1");
        assert_eq!(meta.cwd.as_deref(), Some("D:\\code"));
        assert_eq!(meta.model.as_deref(), Some("pi-model"));
        assert_eq!(meta.created_at, Some(1_780_272_000_000));
        assert_eq!(meta.last_active_at, Some(1_780_272_001_000));
        assert_eq!(meta.title.as_deref(), Some("build provider"));

        let omp_meta = parse_session(&path, OMP_PROVIDER_ID).expect("parse omp session");
        assert_eq!(omp_meta.provider_id, "omp");
        assert_eq!(
            omp_meta.resume_command.as_deref(),
            Some("omp --resume session-1")
        );
    }

    #[test]
    fn load_messages_expands_tool_calls_and_results() {
        let dir = tempdir().expect("tempdir");
        let path = dir.path().join("session.jsonl");
        let content = [
            r#"{"type":"message","id":"user-1","parentId":null,"timestamp":"2026-06-01T00:00:00Z","message":{"role":"user","content":[{"type":"text","text":"read file"}]}}"#,
            r#"{"type":"message","id":"assistant-1","parentId":"user-1","timestamp":"2026-06-01T00:00:01Z","message":{"role":"assistant","content":[{"type":"thinking","thinking":"Need to read."},{"type":"toolCall","id":"call_1","name":"read","arguments":{"path":"README.md"}}]}}"#,
            r#"{"type":"message","id":"tool-1","parentId":"assistant-1","timestamp":"2026-06-01T00:00:02Z","message":{"role":"toolResult","toolCallId":"call_1","toolName":"read","content":[{"type":"text","text":"hello"}]}}"#,
        ]
        .join("\n");
        fs::write(&path, format!("{content}\n")).expect("write pi fixture");

        let messages = load_messages(&path).expect("load messages");

        assert_eq!(messages.len(), 4);
        assert_eq!(messages[1].kind, "thinking");
        assert_eq!(messages[2].kind, "tool_use");
        assert_eq!(messages[2].name.as_deref(), Some("read"));
        assert_eq!(messages[2].call_id.as_deref(), Some("call_1"));
        assert!(messages[2].content.contains("README.md"));
        assert_eq!(messages[3].role, "tool");
        assert_eq!(messages[3].kind, "tool_result");
        assert_eq!(messages[3].call_id.as_deref(), Some("call_1"));
    }
    #[test]
    fn captures_model_usage_images_and_tool_errors() {
        let dir = tempdir().expect("tempdir");
        let path = dir.path().join("session.jsonl");
        let content = [
            r#"{"type":"session","id":"pi-current","timestamp":"2026-11-01T00:00:00Z","cwd":"/work"}"#,
            r#"{"type":"message","timestamp":"2026-11-01T00:00:01Z","message":{"role":"assistant","model":"pi-model","usage":{"totalTokens":42},"content":[{"type":"image","mediaType":"image/png"},{"type":"toolCall","id":"call-e","name":"read","arguments":{}}]}}"#,
            r#"{"type":"message","timestamp":"2026-11-01T00:00:02Z","message":{"role":"toolResult","toolCallId":"call-e","isError":true,"content":[{"type":"text","text":"failed"}]}}"#,
        ]
        .join("\n");
        fs::write(&path, content).expect("write Pi fixture");

        let (messages, stats) = load_messages_with_stats(&path).expect("load Pi fixture");
        assert!(messages.iter().any(|message| message.content == "[Image]"));
        assert!(messages
            .iter()
            .any(|message| message.model.as_deref() == Some("pi-model")));
        assert!(messages
            .iter()
            .any(|message| message.kind == "tool_result" && message.is_error));
        assert_eq!(stats.model.as_deref(), Some("pi-model"));
        assert_eq!(stats.tokens_used, Some(42));
        let meta = parse_session(&path, PROVIDER_ID).expect("parse Pi metadata");
        assert!(!meta.scan_stats);
    }
}
