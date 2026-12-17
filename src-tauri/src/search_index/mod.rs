mod db;
mod error;
mod indexer;
mod query;
mod schema;
mod status;
mod tokenizer;
pub mod types;

use std::sync::{LazyLock, Mutex};

#[allow(dead_code)]
#[derive(Debug, Clone, Copy)]
pub(crate) enum SyncProgressPhase {
    Scanning,
    Syncing,
    Done,
}

#[allow(dead_code)]
#[derive(Debug, Clone, Copy)]
pub(crate) struct SyncProgress {
    pub phase: SyncProgressPhase,
    pub count: i64,
    pub total: i64,
}

pub use error::SearchIndexError;
pub use types::{
    IndexedMessage, IndexedProjectOption, IndexedSession, PagedIndexedSessionsResult,
    RebuildSearchIndexResult, RefreshSearchIndexResult, SearchContentResult,
    SearchIndexChangeStatus, SearchIndexStatus,
};

static INDEX_WRITE_LOCK: LazyLock<Mutex<()>> = LazyLock::new(|| Mutex::new(()));

fn empty_index_status() -> SearchIndexStatus {
    let db_path_buf = db::db_path();
    SearchIndexStatus {
        db_path: db_path_buf.to_string_lossy().to_string(),
        ready: false,
        sources_count: 0,
        projects_count: 0,
        sessions_count: 0,
        messages_count: 0,
        last_indexed_at: None,
        last_successful_sync_at: None,
        last_error_at: None,
        db_size_bytes: 0,
        error_count: 0,
        sources: Vec::new(),
    }
}

fn search_db_exists() -> bool {
    db::db_path().exists()
}

pub fn rebuild_index() -> Result<RebuildSearchIndexResult, String> {
    let _guard = INDEX_WRITE_LOCK
        .lock()
        .map_err(|_| "Search index write lock is poisoned".to_string())?;
    let mut connection = db::open_connection()?;
    schema::run_migrations(&connection)?;
    indexer::rebuild_index(&mut connection)
}

pub fn get_index_status() -> Result<SearchIndexStatus, String> {
    if !search_db_exists() {
        return Ok(empty_index_status());
    }

    let connection = db::open_readonly_connection()?;
    status::get_status(&connection)
}

pub fn refresh_index() -> Result<RefreshSearchIndexResult, String> {
    let _guard = INDEX_WRITE_LOCK
        .lock()
        .map_err(|_| "Search index write lock is poisoned".to_string())?;
    let mut connection = db::open_connection()?;
    schema::run_migrations(&connection)?;
    indexer::refresh_index(&mut connection)
}

pub fn has_index_changes() -> Result<SearchIndexChangeStatus, String> {
    if !search_db_exists() {
        return Ok(SearchIndexChangeStatus {
            changed: true,
            indexed_source_mtime: None,
            latest_source_mtime: None,
        });
    }

    let connection = db::open_readonly_connection()?;
    indexer::has_index_changes(&connection)
}

#[allow(dead_code)]
pub(crate) fn refresh_index_with_progress<F>(
    on_progress: F,
) -> Result<RefreshSearchIndexResult, String>
where
    F: FnMut(SyncProgress),
{
    let _guard = INDEX_WRITE_LOCK
        .lock()
        .map_err(|_| "Search index write lock is poisoned".to_string())?;
    let mut connection = db::open_connection()?;
    schema::run_migrations(&connection)?;
    indexer::refresh_index_with_progress(&mut connection, on_progress)
}

pub fn list_indexed_sessions(
    limit: usize,
    provider_id: Option<&str>,
) -> Result<Vec<IndexedSession>, String> {
    if !search_db_exists() {
        return Ok(Vec::new());
    }

    let connection = db::open_readonly_connection()?;
    query::list_sessions(&connection, limit, provider_id)
}

pub fn list_indexed_sessions_page(
    limit: usize,
    offset: usize,
    provider_id: Option<&str>,
    project_path: Option<&str>,
) -> Result<PagedIndexedSessionsResult, String> {
    if !search_db_exists() {
        return Ok(query::empty_sessions_page());
    }

    let connection = db::open_readonly_connection()?;
    query::list_sessions_page(&connection, limit, offset, provider_id, project_path)
}

pub fn list_indexed_projects(
    provider_id: Option<&str>,
) -> Result<Vec<IndexedProjectOption>, String> {
    if !search_db_exists() {
        return Ok(Vec::new());
    }

    let connection = db::open_readonly_connection()?;
    query::list_projects(&connection, provider_id)
}

pub fn list_indexed_sessions_by_source_paths(
    provider_id: &str,
    source_paths: &[String],
) -> Result<Vec<IndexedSession>, String> {
    if !search_db_exists() {
        return Ok(Vec::new());
    }

    let connection = db::open_readonly_connection()?;
    query::list_sessions_by_source_paths(&connection, provider_id, source_paths)
}

pub fn get_indexed_session_messages(
    provider_id: &str,
    source_path: &str,
) -> Result<Vec<IndexedMessage>, SearchIndexError> {
    let connection = db::open_readonly_connection()
        .map_err(|e| SearchIndexError::internal(format!("Failed to open search DB: {e}")))?;
    query::get_session_messages(&connection, provider_id, source_path)
}

pub fn search_content(
    query: &str,
    limit: usize,
    provider_id: Option<&str>,
    since_ts: Option<i64>,
    project_path: Option<&str>,
    sort_by: Option<&str>,
) -> Result<SearchContentResult, String> {
    if !search_db_exists() {
        return Ok(query::empty_search_result());
    }

    let connection = db::open_readonly_connection()?;
    query::search_content(
        &connection,
        query,
        limit,
        provider_id,
        since_ts,
        project_path,
        sort_by,
    )
}

pub fn delete_indexed_session(provider_id: &str, source_path: &str) -> Result<bool, String> {
    let _guard = INDEX_WRITE_LOCK
        .lock()
        .map_err(|_| "Search index write lock is poisoned".to_string())?;
    let mut connection = db::open_connection()?;
    schema::run_migrations(&connection)?;
    indexer::delete_indexed_session(&mut connection, provider_id, source_path)
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::PathBuf;
    use std::sync::{Mutex, OnceLock};

    use serde_json::json;
    use tempfile::tempdir;

    use super::*;

    #[test]
    fn uninitialized_index_returns_empty_read_models() {
        let _guard = env_lock()
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let tempdir = tempdir().expect("tempdir");
        let index_dir = tempdir.path().join("missing-index");
        let _env = EnvGuard::set_many(&[("ACLIV_INDEX_DIR", index_dir.to_string_lossy().as_ref())]);

        let status = get_index_status().expect("status");
        assert!(!status.ready);
        assert_eq!(status.sessions_count, 0);

        let sessions = list_indexed_sessions(10, Some("openclaw")).expect("sessions");
        assert!(sessions.is_empty());

        let paged =
            list_indexed_sessions_page(10, 0, Some("openclaw"), None).expect("paged sessions");
        assert_eq!(paged.total_count, 0);
        assert!(paged.items.is_empty());

        let projects = list_indexed_projects(Some("openclaw")).expect("projects");
        assert!(projects.is_empty());

        let by_paths =
            list_indexed_sessions_by_source_paths("openclaw", &["missing.json".to_string()])
                .expect("by source paths");
        assert!(by_paths.is_empty());

        let search = search_content(
            "needle",
            10,
            Some("openclaw"),
            None,
            None,
            Some("relevance"),
        )
        .expect("search");
        assert_eq!(search.total_count, 0);
        assert!(search.hits.is_empty());
    }

    #[test]
    fn rebuild_and_search_roundtrip() {
        let _guard = env_lock()
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let fixture = SearchFixture::new();

        let rebuild = rebuild_index().expect("rebuild search index");
        assert_eq!(rebuild.indexed_sessions, 1);
        assert_eq!(rebuild.indexed_messages, 2);
        assert_eq!(rebuild.error_sessions, 0);

        let status = get_index_status().expect("status");
        assert!(status.ready);
        assert_eq!(status.sessions_count, 1);
        assert_eq!(status.messages_count, 2);

        let sessions = list_indexed_sessions(10, Some("claude")).expect("indexed sessions");
        assert_eq!(sessions.len(), 1);
        assert_eq!(sessions[0].session_id, "session-claude-1");
        assert_eq!(sessions[0].message_count, 2);

        let messages =
            get_indexed_session_messages("claude", &fixture.source_path).expect("indexed messages");
        assert_eq!(messages.len(), 2);
        assert_eq!(messages[0].role, "user");
        assert!(messages[0].content.contains("XYLOPHONE_CANARY_42"));

        let result = search_content(
            "XYLOPHONE_CANARY_42",
            10,
            Some("claude"),
            None,
            None,
            Some("relevance"),
        )
        .expect("search content");
        let hits = result.hits;
        assert_eq!(result.total_count, 2);
        assert_eq!(hits.len(), 2);
        assert_eq!(hits[0].provider_id, "claude");
        assert_eq!(hits[0].session_id, "session-claude-1");
        assert!(
            hits[0].snippet.contains("mark"),
            "unexpected snippet: {}",
            hits[0].snippet
        );
    }

    #[test]
    fn search_content_finds_cjk_substrings() {
        let _guard = env_lock()
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let fixture = SearchFixture::new();

        rebuild_index().expect("rebuild search index");

        let result = search_content("删除", 10, Some("claude"), None, None, Some("relevance"))
            .expect("search chinese substring");
        assert!(result.total_count >= 1);
        assert!(!result.hits.is_empty());
        assert!(result.hits[0].snippet.contains("<mark>删除</mark>"));
        assert_eq!(result.hits[0].source_path, fixture.source_path);
    }

    #[test]
    fn refresh_detects_add_update_remove() {
        let _guard = env_lock()
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let fixture = SearchFixture::new();

        let initial = rebuild_index().expect("initial rebuild");
        assert_eq!(initial.indexed_sessions, 1);

        fixture.write_session(
            "session-claude-1",
            &[
                ("user", "Refresh canary ALPHA_1 updated"),
                ("assistant", "Assistant mentions ALPHA_1"),
            ],
        );
        fixture.write_session(
            "session-claude-2",
            &[
                ("user", "Brand new BRAVO_2 session"),
                ("assistant", "BRAVO_2 reply"),
            ],
        );

        let refreshed = refresh_index().expect("refresh");
        assert_eq!(refreshed.added_sessions, 1);
        assert_eq!(refreshed.updated_sessions, 1);
        assert_eq!(refreshed.removed_sessions, 0);

        let hits = search_content("BRAVO_2", 10, Some("claude"), None, None, Some("relevance"))
            .expect("search new session")
            .hits;
        assert_eq!(hits.len(), 2);

        fixture.remove_session("session-claude-1");
        let refreshed = refresh_index().expect("refresh after delete");
        assert_eq!(refreshed.removed_sessions, 1);

        let hits = search_content("ALPHA_1", 10, Some("claude"), None, None, Some("relevance"))
            .expect("search removed session")
            .hits;
        assert!(hits.is_empty());
    }

    #[test]
    fn change_check_detects_removed_indexed_source() {
        let _guard = env_lock()
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let fixture = SearchFixture::new();

        rebuild_index().expect("initial rebuild");
        fs::remove_file(&fixture.source_path).expect("remove indexed source");

        let changes = has_index_changes().expect("check index changes");
        assert!(changes.changed);
    }

    #[test]
    fn refresh_updates_title_when_claude_sidecar_changes() {
        let _guard = env_lock()
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let fixture = SearchFixture::new();

        rebuild_index().expect("initial rebuild");
        let sessions = list_indexed_sessions(10, Some("claude")).expect("indexed sessions");
        assert_eq!(
            sessions[0].title.as_deref(),
            Some("Investigate XYLOPHONE_CANARY_42 in the search index. 请删除旧逻辑。")
        );

        fixture.write_claude_sessions_index(&[(
            "session-claude-1",
            "[@%E7%A4%BE%E5%9B%A2%E9%A6%96%E9%A1%B5.htm](file:///D:/code/demo-script/web-tools/%E7%A4%BE%E5%9B%A2%E9%A6%96%E9%A1%B5.htm)",
        )]);

        let refreshed = refresh_index().expect("refresh after claude sidecar change");
        assert_eq!(refreshed.updated_sessions, 1);

        let sessions = list_indexed_sessions(10, Some("claude")).expect("indexed sessions");
        assert_eq!(sessions[0].title.as_deref(), Some("@社团首页.htm"));
    }

    #[test]
    fn delete_indexed_session_removes_index_rows() {
        let _guard = env_lock()
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let fixture = SearchFixture::new();

        rebuild_index().expect("rebuild");
        let deleted =
            delete_indexed_session("claude", &fixture.source_path).expect("delete indexed session");
        assert!(deleted);

        let sessions = list_indexed_sessions(10, Some("claude")).expect("indexed sessions");
        assert!(sessions.is_empty());
        let hits = search_content(
            "XYLOPHONE_CANARY_42",
            10,
            Some("claude"),
            None,
            None,
            Some("relevance"),
        )
        .expect("search deleted index")
        .hits;
        assert!(hits.is_empty());
    }

    #[test]
    fn search_content_respects_project_and_since_filters() {
        let _guard = env_lock()
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let fixture = SearchFixture::new();

        rebuild_index().expect("rebuild");

        let hits = search_content(
            "XYLOPHONE_CANARY_42",
            10,
            Some("claude"),
            Some(1_000),
            Some(&fixture.claude_project_path),
            Some("recent"),
        )
        .expect("search with filters")
        .hits;
        assert_eq!(hits.len(), 2);

        let misses = search_content(
            "XYLOPHONE_CANARY_42",
            10,
            Some("claude"),
            Some(9_999_999_999_999),
            Some(&fixture.claude_project_path),
            Some("recent"),
        )
        .expect("search with strict since filter")
        .hits;
        assert!(misses.is_empty());
    }

    #[test]
    fn list_queries_hide_empty_placeholder_sessions() {
        let _guard = env_lock()
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let fixture = SearchFixture::new();

        fixture.write_empty_codex_session("empty-codex-session");
        fixture.write_metadata_only_codex_session("metadata-only-codex-session");
        rebuild_index().expect("rebuild");

        let sessions = list_indexed_sessions(20, Some("codex")).expect("codex indexed sessions");
        assert!(sessions.is_empty());

        let paged = list_indexed_sessions_page(20, 0, Some("codex"), None)
            .expect("paged codex indexed sessions");
        assert_eq!(paged.total_count, 0);
        assert!(paged.items.is_empty());

        let projects = list_indexed_projects(Some("codex")).expect("codex indexed projects");
        assert!(projects.is_empty());

        let by_paths = list_indexed_sessions_by_source_paths(
            "codex",
            &[
                fixture.empty_codex_source_path.clone(),
                fixture.metadata_only_codex_source_path.clone(),
            ],
        )
        .expect("codex by-path sessions");
        assert!(by_paths.is_empty());
    }

    #[test]
    fn indexed_messages_keep_tool_calls_but_search_ignores_them() {
        let _guard = env_lock()
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let fixture = SearchFixture::new();

        fixture.write_codex_session_with_tooling("codex-tool-session");
        rebuild_index().expect("rebuild");

        let messages = get_indexed_session_messages("codex", &fixture.codex_tool_source_path)
            .expect("indexed codex tool messages");
        assert_eq!(messages.len(), 4);
        assert_eq!(messages[1].kind, "function_call");
        assert_eq!(messages[1].name.as_deref(), Some("shell_command"));
        assert_eq!(messages[2].kind, "function_call_output");
        assert_eq!(messages[2].call_id.as_deref(), Some("call_900"));

        let search = search_content(
            "TOOL_ARGUMENT_CANARY_77",
            10,
            Some("codex"),
            None,
            None,
            Some("relevance"),
        )
        .expect("search codex tool payload");
        assert_eq!(search.total_count, 0);
        assert!(search.hits.is_empty());
    }

    #[test]
    fn missing_indexed_session_returns_not_found_error() {
        let _guard = env_lock()
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let fixture = SearchFixture::new();

        rebuild_index().expect("rebuild");
        let err = get_indexed_session_messages(
            "claude",
            &PathBuf::from(&fixture.claude_project_path)
                .join("missing-session.jsonl")
                .to_string_lossy(),
        )
        .expect_err("missing indexed session should return a typed error");

        assert!(matches!(err, SearchIndexError::NotFound(_)));
    }

    #[test]
    fn hermes_path_override_can_select_one_store_and_reset_to_the_active_home() {
        let _guard = env_lock()
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let temp = tempdir().unwrap();
        let home = temp.path().join("agent");
        let store = home.join("profiles/work/state.db");
        fs::create_dir_all(store.parent().unwrap()).unwrap();
        fs::File::create(&store).unwrap();
        let _env = EnvGuard::set_many(&[
            ("ACLIV_HOME", temp.path().to_str().unwrap()),
            ("ACLIV_HERMES_DIR", ""),
            ("HERMES_HOME", home.to_str().unwrap()),
        ]);
        let selected = crate::paths::set_provider_path("hermes", store.to_str().unwrap()).unwrap();
        assert!(selected.readable);
        assert_eq!(PathBuf::from(selected.path), store);
        let reset = crate::paths::reset_provider_path("hermes").unwrap();
        assert_eq!(PathBuf::from(reset.path), home);
        let _override = EnvGuard::set_many(&[("ACLIV_HERMES_DIR", store.to_str().unwrap())]);
        assert!(crate::paths::set_provider_path("hermes", home.to_str().unwrap()).is_err());
        assert_eq!(crate::paths::get_provider_base_dir("hermes").unwrap(), store);
    }

    #[test]
    fn hermes_profiles_with_the_same_id_remain_independent_during_refresh() {
        let _guard = env_lock()
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let fixture = SearchFixture::new();
        let home = fixture._tempdir.path().join(".hermes");
        let profile = home.join("profiles/team");
        fs::create_dir_all(&profile).unwrap();
        let create_store = |dir: &std::path::Path, text: &str| {
            let conn = rusqlite::Connection::open(dir.join("state.db")).unwrap();
            conn.execute_batch(
                "PRAGMA journal_mode=WAL;
                 CREATE TABLE sessions (id TEXT PRIMARY KEY, source TEXT, model TEXT,
                    started_at REAL, ended_at REAL, input_tokens INTEGER, output_tokens INTEGER,
                    parent_session_id TEXT);
                 CREATE TABLE messages (id INTEGER PRIMARY KEY, session_id TEXT, role TEXT,
                    content TEXT, tool_calls TEXT, tool_name TEXT, tool_call_id TEXT, timestamp REAL);
                 INSERT INTO sessions VALUES ('7','cli','demo',100,NULL,5,1,NULL);",
            )
            .unwrap();
            conn.execute(
                "INSERT INTO messages (session_id,role,content,timestamp) VALUES ('7','user',?1,100.5)",
                [text],
            )
            .unwrap();
            conn
        };
        let _main = create_store(&home, "magellan");
        let team = create_store(&profile, "andromeda");
        assert_eq!(rebuild_index().unwrap().error_sessions, 0);
        let sessions = list_indexed_sessions(10, Some("hermes")).unwrap();
        assert_eq!(sessions.len(), 2);
        assert_ne!(sessions[0].session_id, sessions[1].session_id);
        let search = |term| search_content(term, 10, Some("hermes"), None, None, None).unwrap();
        let first = search("magellan");
        let second = search("andromeda");
        assert_eq!(first.total_count, 1);
        assert_eq!(second.total_count, 1);
        assert_ne!(first.hits[0].session_id, second.hits[0].session_id);
        let source = &second.hits[0].source_path;
        let messages = get_indexed_session_messages("hermes", source).unwrap();
        assert_eq!(messages[0].content, "andromeda");
        assert!(crate::session_manager::delete_session("hermes", "7", source).is_err());

        team.execute(
            "INSERT INTO messages (session_id,role,content,timestamp) VALUES ('7','assistant','perseus',102)",
            [],
        )
        .unwrap();
        assert_eq!(refresh_index().unwrap().updated_sessions, 1);
        assert_eq!(search("perseus").hits[0].source_path, *source);
        assert_eq!(search("magellan").total_count, 1);
    }

    #[test]
    fn refresh_preserves_sqlite_provider_rows_when_scan_fails() {
        let _guard = env_lock()
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let fixture = SearchFixture::new();
        rebuild_index().expect("initial rebuild");

        let invalid_database = PathBuf::from(&fixture.opencode_root_path).join("opencode.db");
        fs::write(&invalid_database, b"not a sqlite database").expect("write invalid database");
        let frozen_source = format!("{}#frozen-session", invalid_database.display());

        let connection = db::open_connection().expect("open search database");
        schema::run_migrations(&connection).expect("migrate search database");
        let source_id: i64 = connection
            .query_row(
                "SELECT id FROM sources WHERE name = 'opencode'",
                [],
                |row| row.get(0),
            )
            .expect("opencode source");
        connection
            .execute(
                "INSERT INTO projects (source_id, slug, display_path, display_name) VALUES (?1, 'frozen', '/work', 'work')",
                [source_id],
            )
            .expect("insert project");
        let project_id = connection.last_insert_rowid();
        connection
            .execute(
                "INSERT INTO sessions (project_id, source_id, provider_session_id, source_path, title, message_count) VALUES (?1, ?2, 'frozen-session', ?3, 'Frozen', 1)",
                rusqlite::params![project_id, source_id, frozen_source],
            )
            .expect("insert frozen session");
        drop(connection);

        let refreshed = refresh_index().expect("refresh with failed provider");
        assert_eq!(refreshed.error_sessions, 1);
        let sessions = list_indexed_sessions(10, Some("opencode")).expect("opencode sessions");
        assert_eq!(sessions.len(), 1);
        assert_eq!(sessions[0].session_id, "frozen-session");
    }

    fn env_lock() -> &'static Mutex<()> {
        static LOCK: OnceLock<Mutex<()>> = OnceLock::new();
        LOCK.get_or_init(|| Mutex::new(()))
    }

    struct SearchFixture {
        _tempdir: tempfile::TempDir,
        _env: EnvGuard,
        source_path: String,
        claude_project_path: String,
        codex_sessions_path: String,
        empty_codex_source_path: String,
        metadata_only_codex_source_path: String,
        codex_tool_source_path: String,
        opencode_root_path: String,
    }

    impl SearchFixture {
        fn new() -> Self {
            let tempdir = tempdir().expect("tempdir");
            let base = tempdir.path();

            let index_dir = base.join("index");
            let claude_projects = base.join(".claude").join("projects");
            let claude_project = claude_projects.join("demo-project");
            let codex_sessions = base.join(".codex").join("sessions");
            let gemini_tmp = base.join(".gemini").join("tmp");
            let openclaw_agents = base.join(".openclaw").join("agents");
            let opencode_storage = base
                .join(".local")
                .join("share")
                .join("opencode")
                .join("storage");
            let pi_sessions = base.join(".pi").join("agent").join("sessions");
            let omp_sessions = base.join(".omp").join("agent").join("sessions");
            let dsh_sessions = base.join(".dsh").join("sessions");

            fs::create_dir_all(&claude_project).expect("create claude project");
            fs::create_dir_all(&codex_sessions).expect("create codex root");
            fs::create_dir_all(&gemini_tmp).expect("create gemini root");
            fs::create_dir_all(&openclaw_agents).expect("create openclaw root");
            fs::create_dir_all(&opencode_storage).expect("create opencode root");
            fs::create_dir_all(&pi_sessions).expect("create pi root");
            fs::create_dir_all(&omp_sessions).expect("create omp root");
            fs::create_dir_all(&dsh_sessions).expect("create dsh root");

            let source_path = claude_project.join("session-claude-1.jsonl");

            let env = EnvGuard::set_many(&[
                ("ACLIV_INDEX_DIR", index_dir.to_string_lossy().as_ref()),
                (
                    "ACLIV_CLAUDE_DIR",
                    claude_projects.to_string_lossy().as_ref(),
                ),
                ("ACLIV_CODEX_DIR", codex_sessions.to_string_lossy().as_ref()),
                ("ACLIV_GEMINI_DIR", gemini_tmp.to_string_lossy().as_ref()),
                (
                    "ACLIV_OPENCLAW_DIR",
                    openclaw_agents.to_string_lossy().as_ref(),
                ),
                (
                    "ACLIV_OPENCODE_DIR",
                    opencode_storage.to_string_lossy().as_ref(),
                ),
                ("ACLIV_PI_DIR", pi_sessions.to_string_lossy().as_ref()),
                ("ACLIV_OMP_DIR", omp_sessions.to_string_lossy().as_ref()),
                ("ACLIV_DSH_DIR", dsh_sessions.to_string_lossy().as_ref()),
                (
                    "ACLIV_HERMES_DIR",
                    base.join(".hermes").to_string_lossy().as_ref(),
                ),
            ]);

            let fixture = Self {
                _tempdir: tempdir,
                _env: env,
                source_path: source_path.to_string_lossy().to_string(),
                claude_project_path: claude_project.to_string_lossy().to_string(),
                codex_sessions_path: codex_sessions.to_string_lossy().to_string(),
                opencode_root_path: opencode_storage.to_string_lossy().to_string(),
                empty_codex_source_path: codex_sessions
                    .join("empty-codex-session.jsonl")
                    .to_string_lossy()
                    .to_string(),
                metadata_only_codex_source_path: codex_sessions
                    .join("metadata-only-codex-session.jsonl")
                    .to_string_lossy()
                    .to_string(),
                codex_tool_source_path: codex_sessions
                    .join("codex-tool-session.jsonl")
                    .to_string_lossy()
                    .to_string(),
            };
            fixture.write_session(
                "session-claude-1",
                &[
                    (
                        "user",
                        "Investigate XYLOPHONE_CANARY_42 in the search index. 请删除旧逻辑。",
                    ),
                    (
                        "assistant",
                        "XYLOPHONE_CANARY_42 is now indexed and searchable.",
                    ),
                ],
            );
            fixture
        }

        fn write_session(&self, session_id: &str, messages: &[(&str, &str)]) {
            let session_path =
                PathBuf::from(&self.claude_project_path).join(format!("{session_id}.jsonl"));
            let lines = messages
                .iter()
                .enumerate()
                .map(|(index, (role, content))| {
                    let timestamp = format!("2026-03-28T12:{index:02}:00Z");
                    json!({
                        "sessionId": session_id,
                        "cwd": self.claude_project_path,
                        "timestamp": timestamp,
                        "message": {
                            "role": role,
                            "content": content,
                        }
                    })
                })
                .map(|value| value.to_string())
                .collect::<Vec<_>>()
                .join("\n");
            fs::write(session_path, format!("{lines}\n")).expect("write fixture session");
        }

        fn write_claude_sessions_index(&self, entries: &[(&str, &str)]) {
            let index_path = PathBuf::from(&self.claude_project_path).join("sessions-index.json");
            let entries = entries
                .iter()
                .map(|(session_id, first_prompt)| {
                    json!({
                        "sessionId": session_id,
                        "firstPrompt": first_prompt,
                    })
                })
                .collect::<Vec<_>>();
            let payload = json!({
                "version": 1,
                "entries": entries,
            });
            fs::write(index_path, payload.to_string()).expect("write claude sessions index");
        }

        fn write_empty_codex_session(&self, session_id: &str) {
            let session_path =
                PathBuf::from(&self.codex_sessions_path).join(format!("{session_id}.jsonl"));
            fs::write(session_path, "").expect("write empty codex session");
        }

        fn write_metadata_only_codex_session(&self, session_id: &str) {
            let session_path =
                PathBuf::from(&self.codex_sessions_path).join(format!("{session_id}.jsonl"));
            let line = json!({
                "timestamp": "2026-03-29T11:59:59Z",
                "type": "session_meta",
                "payload": {
                    "id": session_id,
                    "cwd": self.claude_project_path,
                    "model": "gpt-5-codex"
                }
            });
            fs::write(session_path, format!("{line}\n"))
                .expect("write metadata-only codex session");
        }

        fn write_codex_session_with_tooling(&self, session_id: &str) {
            let session_path =
                PathBuf::from(&self.codex_sessions_path).join(format!("{session_id}.jsonl"));
            let lines = [
                json!({
                    "timestamp": "2026-03-29T12:00:00Z",
                    "type": "session_meta",
                    "payload": {
                        "id": session_id,
                        "cwd": self.claude_project_path,
                        "model": "gpt-5-codex"
                    }
                }),
                json!({
                    "timestamp": "2026-03-29T12:00:01Z",
                    "type": "response_item",
                    "payload": {
                        "type": "message",
                        "role": "user",
                        "content": [{"type": "input_text", "text": "请检查目录"}]
                    }
                }),
                json!({
                    "timestamp": "2026-03-29T12:00:02Z",
                    "type": "response_item",
                    "payload": {
                        "type": "function_call",
                        "name": "shell_command",
                        "arguments": "{\"command\":\"Write-Output TOOL_ARGUMENT_CANARY_77\"}",
                        "call_id": "call_900"
                    }
                }),
                json!({
                    "timestamp": "2026-03-29T12:00:03Z",
                    "type": "response_item",
                    "payload": {
                        "type": "function_call_output",
                        "call_id": "call_900",
                        "output": "Exit code: 0\nOutput:\nTOOL_ARGUMENT_CANARY_77"
                    }
                }),
                json!({
                    "timestamp": "2026-03-29T12:00:04Z",
                    "type": "response_item",
                    "payload": {
                        "type": "message",
                        "role": "assistant",
                        "content": [{"type": "output_text", "text": "目录检查完成"}]
                    }
                }),
            ]
            .into_iter()
            .map(|value| value.to_string())
            .collect::<Vec<_>>()
            .join("\n");
            fs::write(session_path, format!("{lines}\n")).expect("write codex tool session");
        }

        fn remove_session(&self, session_id: &str) {
            let session_path =
                PathBuf::from(&self.claude_project_path).join(format!("{session_id}.jsonl"));
            if session_path.exists() {
                fs::remove_file(session_path).expect("remove fixture session");
            }
        }
    }

    struct EnvGuard {
        saved: Vec<(String, Option<String>)>,
    }

    impl EnvGuard {
        fn set_many(entries: &[(&str, &str)]) -> Self {
            let mut saved = Vec::with_capacity(entries.len());
            for (key, value) in entries {
                saved.push(((*key).to_string(), std::env::var(key).ok()));
                std::env::set_var(key, value);
            }
            Self { saved }
        }
    }

    impl Drop for EnvGuard {
        fn drop(&mut self) {
            for (key, value) in self.saved.iter().rev() {
                match value {
                    Some(value) => std::env::set_var(key, value),
                    None => std::env::remove_var(key),
                }
            }
        }
    }
}
