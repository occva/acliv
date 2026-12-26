use std::borrow::Cow;
use std::collections::HashSet;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use rusqlite::{Connection, ErrorCode, OpenFlags};
use serde_json::Value;

use super::utils::{extract_text, normalize_title_candidate, sqlite_source_state};
use crate::paths::get_provider_base_dir;
use crate::session_manager::{SessionMessage, SessionMeta};

const PROVIDER_ID: &str = "hermes";

pub(crate) fn scan_sessions_partial() -> Result<(Vec<SessionMeta>, bool), String> {
    let (sessions, failed) = scan_root_partial(&get_provider_base_dir(PROVIDER_ID)?)?;
    Ok((sessions, !failed.is_empty()))
}

#[cfg(test)]
fn scan_root(root: &Path) -> Result<Vec<SessionMeta>, String> {
    let (sessions, failed) = scan_root_partial(root)?;
    if failed.is_empty() {
        Ok(sessions)
    } else {
        Err(format!(
            "Failed to scan {} Hermes databases: {}",
            failed.len(),
            failed.join(", ")
        ))
    }
}

fn scan_root_partial(root: &Path) -> Result<(Vec<SessionMeta>, Vec<String>), String> {
    let mut sessions = Vec::new();
    let mut failed = Vec::new();
    for database in database_paths(root)? {
        let result = open_database(&database).and_then(|reader| {
            scan_database(&reader.connection, &database, &mut sessions)
                .map_err(|e| format!("Failed to scan Hermes database {}: {e}", database.display()))
        });
        if let Err(error) = result {
            eprintln!("[WARN] {error}; keeping previously indexed rows for this database");
            failed.push(database.to_string_lossy().to_string());
        }
    }
    Ok((sessions, failed))
}

pub fn load_messages(path: &Path) -> Result<Vec<SessionMessage>, String> {
    load_from_root(&get_provider_base_dir(PROVIDER_ID)?, path)
}

fn load_from_root(root: &Path, path: &Path) -> Result<Vec<SessionMessage>, String> {
    let (database, id) = path
        .to_str()
        .and_then(|s| s.rsplit_once('#'))
        .filter(|(_, id)| !id.is_empty())
        .ok_or("Invalid Hermes session source")?;
    let database = Path::new(database);
    let root = root.canonicalize().map_err(|e| e.to_string())?;
    if !is_configured_database(&root, database).map_err(|e| e.to_string())? {
        return Err("Session source is outside the configured Hermes databases".into());
    }
    let reader = open_database(database)?;
    read_messages(&reader.connection, &decode_id(id))
        .map_err(|e| format!("Failed to read Hermes messages: {e}"))
}

pub(crate) fn database_paths(root: &Path) -> Result<Vec<PathBuf>, String> {
    discover(root).map_err(|e| format!("Failed to inspect Hermes root {}: {e}", root.display()))
}

fn discover(root: &Path) -> io::Result<Vec<PathBuf>> {
    if !root.try_exists()? {
        return Ok(Vec::new());
    }
    let root = root.canonicalize()?;
    let mut paths = Vec::new();
    if root.is_file() {
        if is_configured_database(&root, &root)? {
            paths.push(root);
        }
        return Ok(paths);
    }
    let main = root.join("state.db");
    if is_configured_database(&root, &main)? {
        paths.push(main);
    }
    let profiles = root.join("profiles");
    if profiles.try_exists()? && profiles.canonicalize()? == profiles && profiles.is_dir() {
        let first_profile = paths.len();
        for entry in fs::read_dir(profiles)? {
            let entry = entry?;
            if entry.file_type()?.is_dir() {
                let database = entry.path().join("state.db");
                if is_configured_database(&root, &database)? {
                    paths.push(database);
                }
            }
        }
        paths[first_profile..].sort_unstable();
    }
    Ok(paths)
}

fn sidecar(database: &Path, suffix: &str) -> PathBuf {
    let mut name = database.as_os_str().to_owned();
    name.push(suffix);
    PathBuf::from(name)
}

const SIDECARS: [&str; 3] = ["-wal", "-shm", "-journal"];

// The root is canonical. Validate just the requested source on detail reads, even
// when the indexer is loading thousands of sessions under a multi-profile home.
fn is_configured_database(root: &Path, database: &Path) -> io::Result<bool> {
    if root != database {
        let Some(parent) = database.parent() else {
            return Ok(false);
        };
        if database.file_name() != Some("state.db".as_ref())
            || !(parent == root || parent.parent() == Some(root.join("profiles").as_path()))
        {
            return Ok(false);
        }
    }
    if !database.try_exists()? || database.canonicalize()? != database || !database.is_file() {
        return Ok(false);
    }
    // SQLite itself opens these paths, and the index also stats the WAL.
    Ok(!SIDECARS
        .iter()
        .any(|suffix| sidecar(database, suffix).is_symlink()))
}

fn profile_name(database: &Path) -> Option<&str> {
    let dir = database.parent()?;
    if dir.parent()?.file_name()? == "profiles" {
        dir.file_name()?.to_str()
    } else {
        None
    }
}

struct Database {
    connection: Connection,
    // Keep the snapshot until SQLite has closed its handles.
    _snapshot: Option<tempfile::TempDir>,
}

fn open_database(path: &Path) -> Result<Database, String> {
    let flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    let opened = Connection::open_with_flags(path, flags).and_then(|connection| {
        connection.pragma_update(None, "busy_timeout", 250)?;
        // Accessing the schema forces SQLite to initialize a WAL reader.
        connection.query_row("SELECT count(*) FROM sqlite_schema", [], |_| Ok(()))?;
        Ok(connection)
    });
    match opened {
        Ok(connection) => Ok(Database {
            connection,
            _snapshot: None,
        }),
        Err(e)
            if matches!(
                e.sqlite_error_code(),
                Some(ErrorCode::ReadOnly | ErrorCode::CannotOpen)
            ) =>
        {
            open_snapshot(path).map_err(|err| {
                format!(
                    "Failed to read Hermes database {} ({e}), snapshot failed: {err}",
                    path.display()
                )
            })
        }
        Err(e) => Err(format!(
            "Failed to open Hermes database {}: {e}",
            path.display()
        )),
    }
}

fn copy_private(source: &Path, target: &Path) -> io::Result<()> {
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    io::copy(&mut fs::File::open(source)?, &mut options.open(target)?)?;
    Ok(())
}

// A read-only mount may prevent SQLite from creating the WAL index. Let it
// rebuild that index privately, including all committed frames in the WAL.
fn open_snapshot(path: &Path) -> Result<Database, Box<dyn std::error::Error>> {
    let snapshot = tempfile::tempdir()?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(snapshot.path(), fs::Permissions::from_mode(0o700))?;
    }
    let copy = snapshot.path().join("state.db");
    let before = sqlite_source_state(path);
    copy_private(path, &copy)?;
    for suffix in ["-wal", "-journal"] {
        let source = sidecar(path, suffix);
        if source.try_exists()? {
            copy_private(&source, &sidecar(&copy, suffix))?;
        }
    }
    if sqlite_source_state(path) != before {
        return Err("Hermes database changed during snapshot".into());
    }
    let connection = Connection::open_with_flags(
        copy,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )?;
    Ok(Database {
        connection,
        _snapshot: Some(snapshot),
    })
}

fn columns(connection: &Connection, table: &str) -> rusqlite::Result<HashSet<String>> {
    let mut stmt = connection.prepare("SELECT name FROM pragma_table_info(?1)")?;
    let rows = stmt.query_map([table], |row| row.get(0))?;
    rows.collect()
}

fn optional_column(fields: &HashSet<String>, table: &str, name: &str) -> String {
    if fields.contains(name) {
        format!("{table}.{name}")
    } else {
        "NULL".to_string()
    }
}

fn millis(seconds: Option<f64>) -> Option<i64> {
    seconds
        .filter(|s| *s > 0.0)
        .map(|s| (s * 1000.0).round() as i64)
}

fn resume_command(profile: &str, id: &str) -> Option<String> {
    // The command is pasted into different shells. Only emit plain arguments.
    let safe = |arg: &str| {
        !arg.is_empty()
            && !arg.starts_with('-')
            && arg
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"_-.".contains(&c))
    };
    (safe(profile) && safe(id)).then(|| format!("hermes --profile {profile} --resume {id}"))
}

pub fn decode_id(id: &str) -> Cow<'_, str> {
    if id.contains('%') {
        Cow::Owned(id.replace("%23", "#").replace("%25", "%"))
    } else {
        Cow::Borrowed(id)
    }
}

// Only the suffix is encoded. Paths themselves may contain '#'.
fn encode_id(id: &str) -> Cow<'_, str> {
    if id.contains(['%', '#']) {
        Cow::Owned(id.replace('%', "%25").replace('#', "%23"))
    } else {
        Cow::Borrowed(id)
    }
}

fn scan_database(
    connection: &Connection,
    database: &Path,
    sessions: &mut Vec<SessionMeta>,
) -> rusqlite::Result<()> {
    let fields = columns(connection, "sessions")?;
    let message_fields = columns(connection, "messages")?;
    if fields.is_empty() || message_fields.is_empty() {
        return Ok(());
    }
    super::utils::register_transcript_hash(connection)?;
    let message = |name: &str| optional_column(&message_fields, "m", name);
    let optional = |name: &str| optional_column(&fields, "s", name);
    let title = format!("NULLIF(TRIM({}), '')", optional("title"));
    let tokens = [
        "input_tokens",
        "output_tokens",
        "cache_read_tokens",
        "cache_write_tokens",
        "reasoning_tokens",
    ]
    .into_iter()
    .filter(|name| fields.contains(*name))
    .fold(String::from("0"), |mut sql, name| {
        sql.push_str(&format!(" + COALESCE(s.{name}, 0)"));
        sql
    });
    // Activity is based on the actual transcript, since message_count can lag.
    let sql = format!(
        "WITH active AS (
             SELECT m.session_id, MAX(m.timestamp) AS last_at,
                    COUNT(*) AS message_count,
                    transcript_hash(m.id, m.timestamp, m.role, m.content,
                                    {reasoning}, {calls}, {call_id}, {tool}) AS content_hash
             FROM messages m JOIN sessions s ON s.id = m.session_id
             WHERE s.source IS NOT 'tool' AND s.id <> '' GROUP BY m.session_id
         )
         SELECT CAST(s.id AS TEXT), s.source, {model}, {title},
                CASE WHEN {title} IS NULL THEN (
                    SELECT content FROM messages WHERE session_id = s.id AND role = 'user'
                        AND TRIM(content) <> '' ORDER BY timestamp, id LIMIT 1
                ) END,
                s.started_at, {ended}, a.last_at, a.message_count, a.content_hash,
                {tokens}, CAST(p.session_id AS TEXT)
         FROM active a JOIN sessions s ON s.id = a.session_id
         LEFT JOIN active p ON p.session_id = {parent} AND p.session_id <> s.id",
        reasoning = message("reasoning"),
        calls = message("tool_calls"),
        call_id = message("tool_call_id"),
        tool = message("tool_name"),
        model = optional("model"),
        ended = optional("ended_at"),
        parent = optional("parent_session_id"),
    );
    let (source_mtime, source_size) = sqlite_source_state(database);
    let profile = profile_name(database);
    let key = |id: &str| match profile {
        Some(name) => format!("{name}#{}", encode_id(id)),
        None => encode_id(id).into_owned(),
    };
    let profile = profile.unwrap_or("default");
    let mut stmt = connection.prepare(&sql)?;
    let mut rows = stmt.query([])?;
    while let Some(row) = rows.next()? {
        let id: String = row.get(0)?;
        let channel = row
            .get::<_, Option<String>>(1)?
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "cli".into());
        let title = row
            .get::<_, Option<String>>(3)?
            .or(row
                .get::<_, Option<String>>(4)?
                .map(|s| content_text(s, false)))
            .and_then(|s| normalize_title_candidate(&s, 160));
        let started = millis(row.get(5)?);
        let ended = millis(row.get(6)?);
        let transcript_last = millis(row.get(7)?);
        let last = started.max(ended).max(transcript_last);
        let last_active_verified = ended.is_some() || transcript_last.is_some();
        let message_count: i64 = row.get(8)?;
        let content_hash: i64 = row.get(9)?;
        let revision = format!(
            "{}:{}:{}:{}:{}",
            started.unwrap_or(0),
            ended.unwrap_or(0),
            last.unwrap_or(0),
            message_count,
            content_hash
        );
        sessions.push(SessionMeta {
            provider_id: PROVIDER_ID.into(),
            session_id: key(&id),
            title,
            summary: Some(format!("{profile} · {channel}")),
            project_dir: None,
            cwd: None,
            model: row.get::<_, Option<String>>(2)?.filter(|s| !s.is_empty()),
            created_at: started.or(source_mtime),
            last_active_at: last.or(source_mtime),
            last_active_verified,
            source_path: Some(format!("{}#{}", database.display(), encode_id(&id))),
            resume_command: resume_command(profile, &id),
            archived: false,
            tokens_used: row.get::<_, Option<i64>>(10)?.filter(|n| *n > 0),
            parent_session_id: row.get::<_, Option<String>>(11)?.as_deref().map(key),
            unknown_records: 0,
            source_mtime,
            source_size,
            source_rank: 1,
            scan_stats: true,
            source_revision: Some(revision),
        });
    }
    Ok(())
}

fn content_text(raw: String, include_images: bool) -> String {
    if !raw.trim_start().starts_with(['[', '{']) {
        return raw;
    }
    let Ok(mut value) = serde_json::from_str::<Value>(&raw) else {
        return raw;
    };
    let mut image = false;
    let blocks = match &mut value {
        Value::Array(items) => items.as_mut_slice(),
        block => std::slice::from_mut(block),
    };
    for block in blocks {
        if matches!(
            block["type"].as_str(),
            Some("image" | "image_url" | "input_image")
        ) {
            image = true;
            if include_images {
                *block = serde_json::json!({"text": "[Image]"});
            }
        }
    }
    let text = extract_text(&value);
    if !text.is_empty() {
        text
    } else if image {
        "[Image]".into()
    } else {
        raw
    }
}

fn read_messages(connection: &Connection, id: &str) -> rusqlite::Result<Vec<SessionMessage>> {
    let fields = columns(connection, "messages")?;
    let optional = |name: &str| optional_column(&fields, "m", name);
    let mut stmt = connection.prepare(&format!(
        "SELECT m.role, m.content, m.timestamp, {}, {}, CAST({} AS TEXT), {}
         FROM messages m JOIN sessions s ON s.id = m.session_id
         WHERE m.session_id = ?1 AND s.source IS NOT 'tool' ORDER BY m.timestamp, m.id",
        optional("reasoning"),
        optional("tool_calls"),
        optional("tool_call_id"),
        optional("tool_name"),
    ))?;
    let mut rows = stmt.query([id])?;
    let mut messages = Vec::new();
    let mut pending = Vec::new();
    while let Some(row) = rows.next()? {
        let role: String = row.get(0)?;
        let content = content_text(row.get::<_, Option<String>>(1)?.unwrap_or_default(), true);
        let ts = millis(row.get(2)?);
        if role == "tool" {
            let call_id = row.get::<_, Option<String>>(5)?.filter(|s| !s.is_empty());
            let name = row.get::<_, Option<String>>(6)?.filter(|s| !s.is_empty());
            let mut result =
                SessionMessage::structured(role, "tool_result", name, call_id, content, ts);
            match_result(&mut messages, &mut pending, &mut result);
            messages.push(result);
            continue;
        }
        if role == "assistant" {
            if let Some(reasoning) = row
                .get::<_, Option<String>>(3)?
                .filter(|s| !s.trim().is_empty())
            {
                messages.push(SessionMessage::structured(
                    role.clone(),
                    "thinking",
                    None,
                    None,
                    reasoning,
                    ts,
                ));
            }
        }
        if !content.trim().is_empty() {
            match role.as_str() {
                "assistant" | "user" => {
                    messages.push(SessionMessage::plain(role.clone(), content, ts))
                }
                "system" => messages.push(SessionMessage::structured(
                    role.clone(),
                    "meta",
                    None,
                    None,
                    content,
                    ts,
                )),
                _ => {}
            }
        }
        if role == "assistant" {
            if let Some(raw) = row.get::<_, Option<String>>(4)? {
                add_calls(&mut messages, &mut pending, &raw, ts);
            }
        }
    }
    Ok(messages)
}

fn add_calls(
    messages: &mut Vec<SessionMessage>,
    pending: &mut Vec<usize>,
    raw: &str,
    ts: Option<i64>,
) {
    let Ok(calls) = serde_json::from_str::<Vec<Value>>(raw) else {
        return;
    };
    for item in calls {
        let function = item.get("function").unwrap_or(&item);
        let Some(name) = function["name"].as_str() else {
            continue;
        };
        let id = match &item["id"] {
            Value::String(id) if !id.is_empty() => Some(id.clone()),
            Value::Number(id) => Some(id.to_string()),
            _ => None,
        };
        let input = match &function["arguments"] {
            Value::String(raw) => raw.to_owned(),
            value => value.to_string(),
        };
        let mut call = SessionMessage::structured(
            "assistant".into(),
            "tool_use",
            Some(name.into()),
            id,
            input,
            ts,
        );
        call.tool_names.push(name.into());
        pending.push(messages.len());
        messages.push(call);
    }
}

fn match_result(
    messages: &mut [SessionMessage],
    pending: &mut Vec<usize>,
    result: &mut SessionMessage,
) {
    // OpenAI calls have ids. Compact Hermes calls are matched in order within a
    // tool name, and acquire a shared id when the result arrives.
    let exact = result.call_id.as_ref().and_then(|id| {
        pending
            .iter()
            .position(|&i| messages[i].call_id.as_ref() == Some(id))
    });
    let position = exact.or_else(|| {
        pending.iter().position(|&i| {
            let call = &messages[i];
            (result.call_id.is_none() || call.call_id.is_none())
                && (result.name.is_none() || result.name == call.name)
        })
    });
    if let Some(position) = position {
        let index = pending.remove(position);
        let call = &mut messages[index];
        if call.call_id.is_none() {
            call.call_id = Some(
                result
                    .call_id
                    .take()
                    .unwrap_or_else(|| format!("hermes-{index}")),
            );
        }
        result.call_id.clone_from(&call.call_id);
        result.name.clone_from(&call.name);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    fn source(session: &SessionMeta) -> &Path {
        Path::new(session.source_path.as_deref().unwrap())
    }

    #[test]
    fn isolates_profile_keys_parents_and_resume_targets() {
        let home = tempdir().unwrap();
        let root = home.path();
        let work = root.join("profiles/work");
        fs::create_dir_all(&work).unwrap();
        for dir in [root, work.as_path()] {
            let db = Connection::open(dir.join("state.db")).unwrap();
            db.execute_batch(
                "CREATE TABLE sessions(id INTEGER PRIMARY KEY, source TEXT, started_at REAL,
                     parent_session_id INTEGER, input_tokens INTEGER, output_tokens INTEGER);
                 CREATE TABLE messages(id INTEGER PRIMARY KEY, session_id INTEGER, role TEXT,
                     content TEXT, timestamp REAL);
                 INSERT INTO sessions VALUES (7, 'cli', 10.25, 8, 5, 2), (9, 'tool', 11, NULL, 0, 0),
                     (10, 'cli', 12, NULL, 0, 0);
                 INSERT INTO messages VALUES (1, 7, 'user', 'legacy title', 11.75),
                     (2, 9, 'user', 'hidden', 13);",
            ).unwrap();
            if dir == work {
                db.execute_batch(
                    "INSERT INTO sessions VALUES (8, 'telegram', 9, NULL, 0, 0);
                     INSERT INTO messages VALUES (3, 8, 'assistant', 'parent', 10);",
                )
                .unwrap();
            }
        }
        let sessions = scan_root(root).unwrap();
        assert_eq!(sessions.len(), 3);
        let find = |summary| {
            sessions
                .iter()
                .find(|s| s.summary.as_deref() == Some(summary))
                .unwrap()
        };
        let main = find("default · cli");
        let branch = find("work · cli");
        let parent = find("work · telegram");
        assert_ne!(main.session_id, branch.session_id);
        assert_eq!(main.parent_session_id, None);
        assert_eq!(branch.parent_session_id.as_ref(), Some(&parent.session_id));
        assert_eq!(main.title.as_deref(), Some("legacy title"));
        assert_eq!(main.tokens_used, Some(7));
        assert_eq!(
            (main.created_at, main.last_active_at),
            (Some(10250), Some(11750))
        );
        assert_eq!(
            main.resume_command.as_deref(),
            Some("hermes --profile default --resume 7")
        );
        assert_eq!(
            branch.resume_command.as_deref(),
            Some("hermes --profile work --resume 7")
        );
        assert_eq!(
            load_from_root(&work, source(branch)).unwrap()[0].content,
            "legacy title"
        );
        assert!(load_from_root(&work, source(main)).is_err());
        assert!(load_from_root(&root.join("state.db"), source(branch)).is_err());
        assert_eq!(scan_root(&work).unwrap().len(), 2);
        assert_eq!(scan_root(&root.join("state.db")).unwrap().len(), 1);
    }

    #[test]
    fn one_unreadable_profile_does_not_hide_other_profiles() {
        let home = tempdir().unwrap();
        let root = home.path();
        let db = Connection::open(root.join("state.db")).unwrap();
        db.execute_batch(
            "CREATE TABLE sessions(id INTEGER PRIMARY KEY, source TEXT, started_at REAL,
                 parent_session_id INTEGER, input_tokens INTEGER, output_tokens INTEGER);
             CREATE TABLE messages(id INTEGER PRIMARY KEY, session_id INTEGER, role TEXT,
                 content TEXT, timestamp REAL);
             INSERT INTO sessions VALUES (7, 'cli', 10, NULL, 1, 1);
             INSERT INTO messages VALUES (1, 7, 'user', 'readable profile', 11);",
        )
        .unwrap();
        let broken = root.join("profiles/broken");
        fs::create_dir_all(&broken).unwrap();
        fs::write(broken.join("state.db"), b"not a sqlite database").unwrap();

        let (sessions, failed) = scan_root_partial(root).unwrap();
        assert_eq!(sessions.len(), 1);
        assert_eq!(failed.len(), 1);
        assert!(failed[0].contains("broken"));
    }

    #[test]
    fn preserves_live_wal_and_pairs_mixed_tool_calls() {
        let home = tempdir().unwrap();
        let path = home.path().join("saved#copy.db");
        let writer = Connection::open(&path).unwrap();
        writer.execute_batch(r#"
            PRAGMA journal_mode=WAL;
            CREATE TABLE sessions(id TEXT PRIMARY KEY, source TEXT, model TEXT, title TEXT,
                started_at REAL, ended_at REAL, input_tokens INTEGER, output_tokens INTEGER,
                cache_read_tokens INTEGER, cache_write_tokens INTEGER, reasoning_tokens INTEGER);
            CREATE TABLE messages(id INTEGER PRIMARY KEY, session_id TEXT, role TEXT, timestamp REAL,
                content TEXT, reasoning TEXT, tool_calls TEXT, tool_call_id TEXT, tool_name TEXT);
            INSERT INTO sessions VALUES ('a#%23', 'cli', 'test-model', NULL, 10, 20, 1, 2, 3, 4, 5);
            INSERT INTO messages VALUES
                (1, 'a#%23', 'user', 11.125, '[{"type":"text","text":"First line"},{"type":"image_url","image_url":{"url":"file:///private"}}]', NULL, NULL, NULL, NULL),
                (2, 'a#%23', 'assistant', 12, NULL, 'plan',
                    '[{"name":"ls","arguments":{}},{"id":"r","function":{"name":"read","arguments":"{\"path\":\"file\"}"}},{"name":"ls","arguments":{"all":true}}]', NULL, NULL),
                (3, 'a#%23', 'tool', 13, 'file contents', NULL, NULL, 'r', NULL),
                (4, 'a#%23', 'tool', 13, 'one', NULL, NULL, NULL, 'ls'),
                (5, 'a#%23', 'tool', 13, 'two', NULL, NULL, NULL, 'ls'),
                (6, 'a#%23', 'assistant', 14, 'done', NULL, NULL, NULL, NULL);
        "#).unwrap();
        let sessions = scan_root(&path).unwrap();
        let session = &sessions[0];
        assert_eq!(session.title.as_deref(), Some("First line"));
        assert_eq!(session.tokens_used, Some(15));
        assert_eq!(session.last_active_at, Some(20000));
        assert!(session.resume_command.is_none());
        assert!(session.source_size.unwrap() > path.metadata().unwrap().len() as i64);
        let messages = load_from_root(&path, source(session)).unwrap();
        assert_eq!(messages[0].content, "First line\n[Image]");
        assert_eq!(messages[0].ts, Some(11125));
        assert_eq!(messages[1].kind, "thinking");
        assert_eq!(messages[3].content, r#"{"path":"file"}"#);
        assert_eq!(messages[3].call_id.as_deref(), Some("r"));
        assert_eq!(messages[5].name.as_deref(), Some("read"));
        assert_ne!(messages[2].call_id, messages[4].call_id);
        for (call, result) in [(2, 6), (3, 5), (4, 7)] {
            assert_eq!(messages[call].kind, "tool_use");
            assert_eq!(messages[result].kind, "tool_result");
            assert_eq!(messages[call].call_id, messages[result].call_id);
        }
        let snapshot = open_snapshot(&path).unwrap();
        let copied = read_messages(&snapshot.connection, "a#%23").unwrap();
        assert_eq!(copied.last().unwrap().content, "done");
        assert!(resume_command("a;exit", "safe").is_none());
        assert!(resume_command("work", "--help").is_none());
    }

    #[cfg(unix)]
    #[test]
    fn excludes_symlink_escapes_and_unrelated_databases() {
        use std::os::unix::fs::symlink;
        let home = tempdir().unwrap();
        let outside = tempdir().unwrap();
        let root = home.path().canonicalize().unwrap();
        let external = outside.path().join("state.db");
        fs::write(&external, b"").unwrap();
        fs::create_dir(root.join("profiles")).unwrap();
        symlink(outside.path(), root.join("profiles/escape")).unwrap();
        symlink(&external, root.join("state.db")).unwrap();
        fs::write(root.join("other.db"), b"").unwrap();
        assert!(database_paths(&root).unwrap().is_empty());
        for path in ["profiles/escape/state.db#x", "state.db#x", "other.db#x"] {
            let err = load_from_root(&root, &root.join(path)).unwrap_err();
            assert!(err.contains("outside"));
        }
    }
}
