use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use rusqlite::Connection;
use serde_json::Value;

use crate::paths::get_zcode_home_dir;
use crate::session_manager::{SessionContent, SessionMessage, SessionMeta, SessionStats};

use super::opencode::{
    opencode_timestamp_ms, push_opencode_part, table_columns, table_exists,
};
use super::utils::{
    normalize_title_candidate, open_readonly_sqlite, path_basename, register_transcript_hash,
    sqlite_source_state,
};

const PROVIDER_ID: &str = "zcode";
const DB_REL: &str = "cli/db/db.sqlite";
const TASKS_REL: &str = "v2/tasks-index.sqlite";
const TASK_LIST_TYPES: [&str; 3] = ["interactive", "fork", "workflow_parent"];
const CHILD_TYPES: [&str; 4] = [
    "selection_side_chat",
    "subagent_child",
    "workflow_child",
    "nested_workflow_child",
];

pub fn scan_sessions() -> Result<Vec<SessionMeta>, String> {
    let home = get_zcode_home_dir();
    let database_path = home.join(DB_REL);
    if !database_path.is_file() {
        return Ok(Vec::new());
    }
    let database = open_readonly_sqlite(&database_path, "ZCode")?;
    scan_database(&home, &database_path, &database.connection)
}

pub fn load_messages(path: &Path) -> Result<Vec<SessionMessage>, String> {
    Ok(load_content(path)?.messages)
}

pub fn load_content(path: &Path) -> Result<SessionContent, String> {
    let (database, session_id) = split_virtual_source(path)
        .ok_or_else(|| format!("Invalid ZCode session source: {}", path.display()))?;
    let database = open_readonly_sqlite(&database, "ZCode")?;
    let schema = ZcSchema::probe(&database.connection)?;
    let parsed = parse_messages(&database.connection, &session_id, &schema)?;
    Ok(SessionContent {
        messages: parsed.messages,
        stats: Some(SessionStats {
            tokens_used: (parsed.tokens > 0).then_some(parsed.tokens),
            unknown_records: parsed.unknown,
            model: parsed.model,
        }),
    })
}

#[derive(Clone, Copy)]
struct ZcSchema {
    title_source: bool,
    task_type: bool,
    part_sequence: bool,
    message_sequence: bool,
}

impl ZcSchema {
    fn probe(connection: &Connection) -> Result<Self, String> {
        let session = table_columns(connection, "session")?;
        let part_sequence = table_exists(connection, "part")?
            && table_columns(connection, "part")?.contains("sequence");
        let message_sequence = table_exists(connection, "message")?
            && table_columns(connection, "message")?.contains("sequence");
        Ok(Self {
            title_source: session.contains("title_source"),
            task_type: session.contains("task_type"),
            part_sequence,
            message_sequence,
        })
    }

    fn part_order(&self) -> &'static str {
        if self.part_sequence {
            "message_id, sequence, id"
        } else {
            "message_id, id"
        }
    }

    fn message_order(&self) -> &'static str {
        if self.message_sequence {
            "sequence, time_created, id"
        } else {
            "time_created, id"
        }
    }
}

#[derive(Debug)]
struct ZcRow {
    id: String,
    directory: String,
    title: String,
    placeholder_title: bool,
    created_ms: i64,
    updated_ms: i64,
    archived: bool,
    content_len: i64,
    parent: Option<String>,
}

fn scan_database(
    home: &Path,
    database_path: &Path,
    connection: &Connection,
) -> Result<Vec<SessionMeta>, String> {
    let schema = ZcSchema::probe(connection)?;
    let rows = query_sessions(connection, &schema, None)?;
    let hidden = with_children(&rows, read_hidden(&home.join(TASKS_REL)));
    let stats = session_stats(connection, &schema)?;
    let revisions = database_message_revisions(connection)?;
    let (source_mtime, source_size) = sqlite_source_state(database_path);

    let mut sessions = Vec::new();
    for row in rows
        .into_iter()
        .filter(|row| row.content_len > 0 && !hidden.contains(&row.id))
    {
        let (model, tokens) = stats.get(&row.id).cloned().unwrap_or((None, 0));
        let mut title = if row.placeholder_title {
            first_user_title(connection, &schema, &row.id)
        } else {
            normalize_title_candidate(&row.title, 160)
        };
        if title.is_none() {
            title = normalize_title_candidate(&row.title, 160);
        }
        title = title.or_else(|| path_basename(&row.directory));
        let revision = format!(
            "{}:{}",
            row.updated_ms,
            revisions.get(&row.id).map(String::as_str).unwrap_or("0:0")
        );
        let directory = (!row.directory.is_empty()).then(|| row.directory.clone());
        sessions.push(SessionMeta {
            provider_id: PROVIDER_ID.to_string(),
            session_id: row.id.clone(),
            title: title.clone(),
            summary: title,
            project_dir: directory.clone(),
            cwd: directory,
            model,
            created_at: (row.created_ms > 0).then_some(row.created_ms).or(source_mtime),
            last_active_at: (row.updated_ms > 0)
                .then_some(row.updated_ms)
                .or_else(|| (row.created_ms > 0).then_some(row.created_ms))
                .or(source_mtime),
            last_active_verified: row.updated_ms > 0,
            source_path: Some(virtual_source(database_path, &row.id)),
            resume_command: None,
            archived: row.archived,
            tokens_used: (tokens > 0).then_some(tokens),
            parent_session_id: row.parent,
            unknown_records: 0,
            source_mtime,
            source_size,
            source_rank: 1,
            scan_stats: true,
            source_revision: Some(revision),
        });
    }
    Ok(sessions)
}

fn query_sessions(
    connection: &Connection,
    schema: &ZcSchema,
    id: Option<&str>,
) -> Result<Vec<ZcRow>, String> {
    let title_source = if schema.title_source {
        "s.title_source"
    } else {
        "'first_input'"
    };
    let (task_type, listed) = if schema.task_type {
        let known: Vec<String> = TASK_LIST_TYPES
            .iter()
            .chain(&CHILD_TYPES)
            .map(|kind| format!("'{kind}'"))
            .collect();
        (
            "s.task_type",
            format!("s.task_type IN ({})", known.join(", ")),
        )
    } else {
        ("NULL", "1".to_string())
    };
    let content_len = if id.is_some() {
        "0"
    } else {
        "(SELECT COALESCE(SUM(LENGTH(p.data)), 0) FROM part p WHERE p.session_id = s.id)"
    };
    let sql = format!(
        "SELECT s.id, s.directory, s.title, {title_source}, s.time_created, s.time_updated,
                s.time_archived, {content_len}, s.parent_id, {task_type}
         FROM session s WHERE {listed} AND (?1 IS NULL OR s.id = ?1)"
    );
    let mut statement = connection
        .prepare(&sql)
        .map_err(|e| format!("Failed to query ZCode sessions: {e}"))?;
    let rows = statement
        .query_map([id], |row| {
            let task_type = row.get::<_, Option<String>>(9)?;
            let side_chat = task_type.as_deref() == Some("selection_side_chat");
            let parent = row
                .get::<_, Option<String>>(8)?
                .filter(|parent| !parent.is_empty())
                .filter(|_| {
                    task_type
                        .as_deref()
                        .is_none_or(|kind| CHILD_TYPES.contains(&kind))
                });
            Ok(ZcRow {
                id: row.get(0)?,
                directory: row.get::<_, Option<String>>(1)?.unwrap_or_default(),
                title: row.get::<_, Option<String>>(2)?.unwrap_or_default(),
                placeholder_title: match row.get::<_, Option<String>>(3)?.as_deref() {
                    Some("default") => true,
                    Some("generated") => side_chat,
                    _ => false,
                },
                created_ms: row.get::<_, Option<i64>>(4)?.unwrap_or(0),
                updated_ms: row.get::<_, Option<i64>>(5)?.unwrap_or(0),
                archived: row.get::<_, Option<i64>>(6)?.is_some(),
                content_len: row.get::<_, Option<i64>>(7)?.unwrap_or(0),
                parent,
            })
        })
        .map_err(|e| format!("Failed to query ZCode sessions: {e}"))?;
    rows.collect::<rusqlite::Result<Vec<_>>>()
        .map_err(|e| format!("Failed to read ZCode sessions: {e}"))
}

fn first_user_title(connection: &Connection, schema: &ZcSchema, session_id: &str) -> Option<String> {
    parse_messages(connection, session_id, schema)
        .ok()?
        .messages
        .iter()
        .find(|message| message.role == "user" && message.kind == "message")
        .and_then(|message| normalize_title_candidate(&message.content, 160))
}

fn read_hidden(tasks_db: &Path) -> HashSet<String> {
    if !tasks_db.is_file() {
        return HashSet::new();
    }
    let Ok(database) = open_readonly_sqlite(tasks_db, "ZCode tasks") else {
        return HashSet::new();
    };
    let Ok(columns) = table_columns(&database.connection, "tasks") else {
        return HashSet::new();
    };
    if !columns.contains("task_id") {
        return HashSet::new();
    }
    let mut predicates = Vec::new();
    if columns.contains("deleted") {
        predicates.push("deleted = 1");
    }
    if columns.contains("migration_source") {
        predicates.push("(migration_source IS NOT NULL AND migration_source != '')");
    }
    if predicates.is_empty() {
        return HashSet::new();
    }
    let sql = format!(
        "SELECT task_id FROM tasks WHERE {}",
        predicates.join(" OR ")
    );
    let Ok(mut statement) = database.connection.prepare(&sql) else {
        return HashSet::new();
    };
    let Ok(rows) = statement.query_map([], |row| row.get::<_, String>(0)) else {
        return HashSet::new();
    };
    rows.collect::<rusqlite::Result<HashSet<_>>>()
        .unwrap_or_default()
}

fn with_children(rows: &[ZcRow], mut hidden: HashSet<String>) -> HashSet<String> {
    loop {
        let before = hidden.len();
        for row in rows {
            if row
                .parent
                .as_ref()
                .is_some_and(|parent| hidden.contains(parent))
            {
                hidden.insert(row.id.clone());
            }
        }
        if hidden.len() == before {
            return hidden;
        }
    }
}

fn virtual_source(database: &Path, session_id: &str) -> String {
    format!("{}#{session_id}", database.to_string_lossy())
}

fn split_virtual_source(path: &Path) -> Option<(PathBuf, String)> {
    let value = path.to_string_lossy();
    let (database, session_id) = value.rsplit_once('#')?;
    let database = PathBuf::from(database);
    (database.is_file() && !session_id.is_empty()).then(|| (database, session_id.to_string()))
}

fn database_message_revisions(connection: &Connection) -> Result<HashMap<String, String>, String> {
    register_transcript_hash(connection).map_err(|e| format!("Failed to hash ZCode transcript: {e}"))?;
    let mut messages = HashMap::new();
    if table_exists(connection, "message")? {
        let mut statement = connection
            .prepare(
                "SELECT session_id, COUNT(*), transcript_hash(id, time_created, data)
                 FROM message GROUP BY session_id",
            )
            .map_err(|e| format!("Failed to prepare ZCode message revision query: {e}"))?;
        let rows = statement
            .query_map([], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    (row.get::<_, i64>(1)?, row.get::<_, i64>(2)?),
                ))
            })
            .map_err(|e| format!("Failed to query ZCode message revisions: {e}"))?;
        for row in rows {
            let (session_id, counts) =
                row.map_err(|e| format!("Failed to read ZCode message revision: {e}"))?;
            messages.insert(session_id, counts);
        }
    }
    let mut parts = HashMap::new();
    if table_exists(connection, "part")? {
        let mut statement = connection
            .prepare(
                "SELECT session_id, COUNT(*), transcript_hash(id, message_id, data)
                 FROM part GROUP BY session_id",
            )
            .map_err(|e| format!("Failed to prepare ZCode part revision query: {e}"))?;
        let rows = statement
            .query_map([], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    (row.get::<_, i64>(1)?, row.get::<_, i64>(2)?),
                ))
            })
            .map_err(|e| format!("Failed to query ZCode part revisions: {e}"))?;
        for row in rows {
            let (session_id, counts) =
                row.map_err(|e| format!("Failed to read ZCode part revision: {e}"))?;
            parts.insert(session_id, counts);
        }
    }
    let mut revisions = HashMap::new();
    for (session_id, (message_count, message_hash)) in messages {
        let (part_count, part_hash) = parts.get(&session_id).copied().unwrap_or((0, 0));
        revisions.insert(
            session_id,
            format!("v1:{message_count}:{message_hash}:{part_count}:{part_hash}"),
        );
    }
    Ok(revisions)
}

fn session_stats(
    connection: &Connection,
    schema: &ZcSchema,
) -> Result<HashMap<String, (Option<String>, i64)>, String> {
    let mut stats: HashMap<String, (Option<String>, i64)> = HashMap::new();
    if !table_exists(connection, "message")? {
        return Ok(stats);
    }
    let sql = format!(
        "SELECT session_id, data FROM message ORDER BY session_id, {}",
        schema.message_order()
    );
    let mut statement = connection
        .prepare(&sql)
        .map_err(|e| format!("Failed to query ZCode message stats: {e}"))?;
    let rows = statement
        .query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })
        .map_err(|e| format!("Failed to query ZCode message stats: {e}"))?;
    for row in rows {
        let (session_id, data) = row.map_err(|e| format!("Failed to read ZCode message stats: {e}"))?;
        let Ok(message) = serde_json::from_str::<Value>(&data) else {
            continue;
        };
        let entry = stats.entry(session_id).or_insert((None, 0));
        if is_boundary(&message) {
            entry.0 = None;
            entry.1 = 0;
            continue;
        }
        if message.get("role").and_then(Value::as_str) != Some("assistant") {
            continue;
        }
        if let Some(total) = message.pointer("/tokens/total").and_then(Value::as_i64) {
            entry.1 = entry.1.saturating_add(total);
        }
        if let Some(model) = message
            .get("modelId")
            .and_then(Value::as_str)
            .filter(|model| !model.trim().is_empty())
        {
            entry.0 = Some(model.to_string());
        }
    }
    Ok(stats)
}

struct ParsedSessionData {
    messages: Vec<SessionMessage>,
    tokens: i64,
    model: Option<String>,
    unknown: u32,
}

fn parse_messages(
    connection: &Connection,
    session_id: &str,
    schema: &ZcSchema,
) -> Result<ParsedSessionData, String> {
    let mut parts_by_message = HashMap::<String, Vec<Value>>::new();
    if table_exists(connection, "part")? {
        let sql = format!(
            "SELECT message_id, data FROM part WHERE session_id = ?1 ORDER BY {}",
            schema.part_order()
        );
        let mut statement = connection
            .prepare(&sql)
            .map_err(|e| format!("Failed to prepare ZCode part query: {e}"))?;
        let rows = statement
            .query_map([session_id], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
            })
            .map_err(|e| format!("Failed to query ZCode parts: {e}"))?;
        for row in rows {
            let (message_id, data) = row.map_err(|e| format!("Failed to read ZCode parts: {e}"))?;
            if let Ok(value) = serde_json::from_str::<Value>(&data) {
                parts_by_message.entry(message_id).or_default().push(value);
            }
        }
    }

    let mut messages = Vec::new();
    let mut tokens = 0i64;
    let mut model = None;
    let mut unknown = 0u32;
    let mut inherited = 0usize;
    if table_exists(connection, "message")? {
        let sql = format!(
            "SELECT id, data FROM message WHERE session_id = ?1 ORDER BY {}",
            schema.message_order()
        );
        let mut statement = connection
            .prepare(&sql)
            .map_err(|e| format!("Failed to prepare ZCode message query: {e}"))?;
        let rows = statement
            .query_map([session_id], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
            })
            .map_err(|e| format!("Failed to query ZCode messages: {e}"))?;
        for row in rows {
            let (message_id, data) =
                row.map_err(|e| format!("Failed to read ZCode messages: {e}"))?;
            let Ok(message_data) = serde_json::from_str::<Value>(&data) else {
                unknown = unknown.saturating_add(1);
                continue;
            };
            let role = match message_data.get("role").and_then(Value::as_str) {
                Some("user") => "user",
                Some("assistant") => "assistant",
                _ => "system",
            };
            let ts = message_data
                .pointer("/time/created")
                .and_then(opencode_timestamp_ms);
            let row_model = (role == "assistant")
                .then(|| {
                    message_data
                        .get("modelId")
                        .and_then(Value::as_str)
                        .filter(|value| !value.trim().is_empty())
                        .map(str::to_string)
                })
                .flatten();
            let semantics = message_data.get("semantics");
            let semantic = |key: &str| semantics.and_then(|value| value.get(key)).and_then(Value::as_str);
            if role == "assistant" {
                if let Some(total) = message_data.pointer("/tokens/total").and_then(Value::as_i64) {
                    tokens = tokens.saturating_add(total);
                }
                if let Some(value) = row_model.clone() {
                    model = Some(value);
                }
            }
            let mut row_messages = Vec::new();
            for part in parts_by_message.remove(&message_id).unwrap_or_default() {
                push_opencode_part(
                    &mut row_messages,
                    role,
                    ts,
                    row_model.clone(),
                    &part,
                );
            }
            let hidden = semantic("transcriptVisibility") == Some("hidden");
            let injected = role == "user"
                && semantic("origin").is_some_and(|origin| origin != "real_user");
            let kind_override = if semantic("kind") == Some("compact_summary") {
                Some("compact_summary")
            } else if hidden || injected {
                Some("meta")
            } else {
                None
            };
            if let Some(kind) = kind_override {
                for message in &mut row_messages {
                    message.kind = kind.to_string();
                }
            }
            if role == "assistant" {
                for message in &mut row_messages {
                    if message.model.is_none() {
                        message.model = row_model.clone();
                    }
                }
            }
            messages.extend(row_messages);
            if is_boundary(&message_data) {
                inherited = messages.len();
                tokens = 0;
                model = None;
            }
        }
    }
    if inherited > 0 {
        let ts = messages.iter().find_map(|message| message.ts);
        messages.drain(..inherited);
        messages.insert(
            0,
            SessionMessage::structured(
                "system".to_string(),
                "meta",
                None,
                None,
                "Inherited conversation history omitted".to_string(),
                ts,
            ),
        );
    }
    Ok(ParsedSessionData {
        messages,
        tokens,
        model,
        unknown,
    })
}

fn is_boundary(message: &Value) -> bool {
    let semantics = message.get("semantics");
    let semantic = |key: &str| semantics.and_then(|value| value.get(key)).and_then(Value::as_str);
    match semantic("kind") {
        Some("fork_notice") => true,
        Some("system_reminder") => semantic("source") == Some("selection_side_chat"),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::tempdir;

    fn create_schema(connection: &Connection) {
        connection
            .execute_batch(
                r#"
                CREATE TABLE session (
                    id TEXT PRIMARY KEY,
                    project_id TEXT NOT NULL,
                    parent_id TEXT,
                    directory TEXT NOT NULL,
                    title TEXT NOT NULL,
                    time_created INTEGER NOT NULL,
                    time_updated INTEGER NOT NULL,
                    time_archived INTEGER,
                    task_type TEXT NOT NULL DEFAULT 'interactive',
                    title_source TEXT NOT NULL DEFAULT 'first_input'
                );
                CREATE TABLE message (
                    id TEXT PRIMARY KEY,
                    session_id TEXT NOT NULL,
                    time_created INTEGER NOT NULL,
                    time_updated INTEGER NOT NULL,
                    data TEXT NOT NULL,
                    sequence INTEGER
                );
                CREATE TABLE part (
                    id TEXT PRIMARY KEY,
                    message_id TEXT NOT NULL,
                    session_id TEXT NOT NULL,
                    time_created INTEGER NOT NULL,
                    time_updated INTEGER NOT NULL,
                    data TEXT NOT NULL,
                    sequence INTEGER
                );
                "#,
            )
            .expect("create zcode schema");
    }

    fn insert_message(connection: &Connection, id: &str, session_id: &str, seq: i64, data: Value) {
        connection
            .execute(
                "INSERT INTO message (id, session_id, time_created, time_updated, data, sequence) VALUES (?1, ?2, 1000, 1000, ?3, ?4)",
                rusqlite::params![id, session_id, data.to_string(), seq],
            )
            .expect("insert message");
    }

    fn insert_part(connection: &Connection, id: &str, message_id: &str, session_id: &str, seq: i64, data: Value) {
        connection
            .execute(
                "INSERT INTO part (id, message_id, session_id, time_created, time_updated, data, sequence) VALUES (?1, ?2, ?3, 1000, 1000, ?4, ?5)",
                rusqlite::params![id, message_id, session_id, data.to_string(), seq],
            )
            .expect("insert part");
    }

    #[test]
    fn scans_and_parses_sessions_with_hidden_children_and_semantics() {
        let dir = tempdir().expect("tempdir");
        let home = dir.path();
        let db_dir = home.join("cli/db");
        fs::create_dir_all(&db_dir).expect("create db dir");
        let database_path = db_dir.join("db.sqlite");
        let connection = Connection::open(&database_path).expect("open db");
        connection.execute_batch("PRAGMA journal_mode=WAL;").unwrap();
        create_schema(&connection);
        connection
            .execute_batch(
                r#"
                INSERT INTO session VALUES
                    ('sess_main', 'p', NULL, '/work/app', 'Main session', 1000, 5000, NULL, 'interactive', 'first_input'),
                    ('sess_child', 'p', 'sess_main', '/work/app', 'Child', 1000, 4000, NULL, 'subagent_child', 'first_input'),
                    ('sess_hidden', 'p', NULL, '/work/app', 'Deleted', 1000, 3000, NULL, 'interactive', 'first_input'),
                    ('sess_import', 'p', 'sess_hidden', '/work/app', 'Imported child', 1000, 2000, NULL, 'subagent_child', 'first_input'),
                    ('sess_hidden_child', 'p', 'sess_hidden', '/work/app', 'Hidden parent child', 1000, 2500, NULL, 'subagent_child', 'first_input'),
                    ('sess_default', 'p', NULL, '/work/app', 'Untitled', 1000, 6000, NULL, 'interactive', 'default');
                "#,
            )
            .expect("insert sessions");
        insert_message(
            &connection,
            "m1",
            "sess_main",
            0,
            serde_json::json!({"role":"user","time":{"created":1000},"semantics":{"kind":"user_prompt","origin":"real_user"}}),
        );
        insert_part(&connection, "p1", "m1", "sess_main", 0, serde_json::json!({"type":"text","text":"检查项目接口"}));
        insert_message(
            &connection,
            "m2",
            "sess_main",
            1,
            serde_json::json!({"role":"assistant","modelId":"glm-5.3","tokens":{"total":21},"time":{"created":2000},"semantics":{"kind":"assistant_response","transcriptVisibility":"visible"}}),
        );
        insert_part(&connection, "p2", "m2", "sess_main", 0, serde_json::json!({"type":"reasoning","text":"先看目录"}));
        insert_part(&connection, "p3", "m2", "sess_main", 1, serde_json::json!({"type":"tool","callID":"call-1","tool":"Bash","state":{"status":"completed","input":{"command":"ls"},"output":"README.md"}}));
        insert_part(&connection, "p4", "m2", "sess_main", 2, serde_json::json!({"type":"text","text":"完成"}));
        insert_message(
            &connection,
            "m3",
            "sess_main",
            2,
            serde_json::json!({"role":"user","time":{"created":3000},"semantics":{"kind":"system_reminder","transcriptVisibility":"hidden","source":"environment"}}),
        );
        insert_part(&connection, "p5", "m3", "sess_main", 0, serde_json::json!({"type":"text","text":"当前工作目录 /work/app"}));

        insert_message(
            &connection,
            "c1",
            "sess_child",
            0,
            serde_json::json!({"role":"user","time":{"created":1000},"semantics":{"kind":"user_prompt","origin":"real_user"}}),
        );
        insert_part(&connection, "pc1", "c1", "sess_child", 0, serde_json::json!({"type":"text","text":"子任务"}));

        insert_message(
            &connection,
            "h1",
            "sess_import",
            0,
            serde_json::json!({"role":"user","time":{"created":1000}}),
        );
        insert_part(&connection, "ph1", "h1", "sess_import", 0, serde_json::json!({"type":"text","text":"导入的会话"}));
        insert_message(
            &connection,
            "h2",
            "sess_hidden",
            0,
            serde_json::json!({"role":"user","time":{"created":1000}}),
        );
        insert_part(&connection, "ph2", "h2", "sess_hidden", 0, serde_json::json!({"type":"text","text":"已删除的会话"}));
        insert_message(
            &connection,
            "h3",
            "sess_hidden_child",
            0,
            serde_json::json!({"role":"user","time":{"created":1000}}),
        );
        insert_part(&connection, "ph3", "h3", "sess_hidden_child", 0, serde_json::json!({"type":"text","text":"被隐藏父会话的子会话"}));
        insert_message(
            &connection,
            "d1",
            "sess_default",
            0,
            serde_json::json!({"role":"user","time":{"created":1000},"semantics":{"kind":"user_prompt","origin":"real_user"}}),
        );
        insert_part(&connection, "pd1", "d1", "sess_default", 0, serde_json::json!({"type":"text","text":"默认标题会话的首条提问"}));

        let tasks_dir = home.join("v2");
        fs::create_dir_all(&tasks_dir).expect("create tasks dir");
        let tasks = Connection::open(tasks_dir.join("tasks-index.sqlite")).expect("open tasks");
        tasks
            .execute_batch(
                r#"
                CREATE TABLE tasks (task_id TEXT, deleted INTEGER, migration_source TEXT);
                INSERT INTO tasks VALUES ('sess_hidden', 1, NULL), ('sess_import', 0, 'claude');
                "#,
            )
            .expect("insert tasks");

        let sessions = scan_database(home, &database_path, &connection).expect("scan zcode");
        let ids: HashSet<&str> = sessions.iter().map(|s| s.session_id.as_str()).collect();
        assert!(ids.contains("sess_main"));
        assert!(ids.contains("sess_child"));
        assert!(ids.contains("sess_default"));
        assert!(!ids.contains("sess_hidden"));
        assert!(!ids.contains("sess_import"));
        assert!(!ids.contains("sess_hidden_child"));

        let main = sessions.iter().find(|s| s.session_id == "sess_main").unwrap();
        assert_eq!(main.title.as_deref(), Some("Main session"));
        assert_eq!(main.model.as_deref(), Some("glm-5.3"));
        assert_eq!(main.tokens_used, Some(21));
        assert_eq!(main.last_active_at, Some(5000));
        assert_eq!(main.parent_session_id, None);

        let child = sessions.iter().find(|s| s.session_id == "sess_child").unwrap();
        assert_eq!(child.parent_session_id.as_deref(), Some("sess_main"));

        let default = sessions.iter().find(|s| s.session_id == "sess_default").unwrap();
        assert_eq!(default.title.as_deref(), Some("默认标题会话的首条提问"));

        let messages = load_content(Path::new(main.source_path.as_deref().unwrap()))
            .expect("load messages")
            .messages;
        assert_eq!(messages[0].content, "检查项目接口");
        assert!(messages.iter().any(|m| m.kind == "thinking" && m.content == "先看目录"));
        assert!(messages.iter().any(|m| m.kind == "tool_use" && m.name.as_deref() == Some("Bash")));
        assert!(messages.iter().any(|m| m.kind == "tool_result" && m.content == "README.md"));
        let meta = messages.iter().find(|m| m.kind == "meta").expect("hidden meta");
        assert_eq!(meta.content, "当前工作目录 /work/app");
    }

    #[test]
    fn collapses_fork_inherited_history_and_tokens() {
        let dir = tempdir().expect("tempdir");
        let home = dir.path();
        let db_dir = home.join("cli/db");
        fs::create_dir_all(&db_dir).expect("create db dir");
        let database_path = db_dir.join("db.sqlite");
        let connection = Connection::open(&database_path).expect("open db");
        create_schema(&connection);
        connection
            .execute(
                "INSERT INTO session VALUES ('sess_fork', 'p', NULL, '/work/app', 'Fork', 1000, 5000, NULL, 'fork', 'first_input')",
                [],
            )
            .unwrap();
        insert_message(
            &connection,
            "f1",
            "sess_fork",
            0,
            serde_json::json!({"role":"user","time":{"created":1000}}),
        );
        insert_part(&connection, "fp1", "f1", "sess_fork", 0, serde_json::json!({"type":"text","text":"继承历史"}));
        insert_message(
            &connection,
            "f2",
            "sess_fork",
            1,
            serde_json::json!({"role":"assistant","modelId":"old-model","tokens":{"total":100},"time":{"created":1500}}),
        );
        insert_part(&connection, "fp2", "f2", "sess_fork", 0, serde_json::json!({"type":"text","text":"继承回答"}));
        insert_message(
            &connection,
            "f3",
            "sess_fork",
            2,
            serde_json::json!({"role":"user","time":{"created":2000},"semantics":{"kind":"fork_notice","transcriptVisibility":"hidden"}}),
        );
        insert_part(&connection, "fp3", "f3", "sess_fork", 0, serde_json::json!({"type":"text","text":"fork"}));
        insert_message(
            &connection,
            "f4",
            "sess_fork",
            3,
            serde_json::json!({"role":"user","time":{"created":3000},"semantics":{"kind":"user_prompt","origin":"real_user"}}),
        );
        insert_part(&connection, "fp4", "f4", "sess_fork", 0, serde_json::json!({"type":"text","text":"新问题"}));
        insert_message(
            &connection,
            "f5",
            "sess_fork",
            4,
            serde_json::json!({"role":"assistant","modelId":"new-model","tokens":{"total":7},"time":{"created":4000}}),
        );
        insert_part(&connection, "fp5", "f5", "sess_fork", 0, serde_json::json!({"type":"text","text":"新回答"}));

        let source = virtual_source(&database_path, "sess_fork");
        let content = load_content(Path::new(&source)).expect("load fork messages");
        assert_eq!(content.messages.len(), 3);
        assert_eq!(content.messages[0].kind, "meta");
        assert!(content.messages[0].content.contains("Inherited conversation history omitted"));
        assert_eq!(content.messages[1].content, "新问题");
        assert_eq!(content.messages[2].content, "新回答");
        let stats = content.stats.expect("stats");
        assert_eq!(stats.tokens_used, Some(7));
        assert_eq!(stats.model.as_deref(), Some("new-model"));
    }
}
