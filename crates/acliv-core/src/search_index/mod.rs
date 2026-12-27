mod cleanup;
mod db;
mod error;
mod indexer;
pub(crate) mod manifest;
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

#[allow(unused_imports)]
pub use cleanup::{
    execute_history_cleanup, scan_history_cleanup, HistoryCleanupCandidate,
    HistoryCleanupExecuteRequest, HistoryCleanupExecuteResult, HistoryCleanupFile,
    HistoryCleanupItemResult, HistoryCleanupScanRequest, HistoryCleanupScanResult,
};
#[cfg(feature = "desktop")]
pub use cleanup::history_cleanup_projects;
pub use error::SearchIndexError;
pub use types::{
    IndexedMessage, IndexedProjectOption, IndexedSession, IndexedSourceSnapshot,
    IndexedStartupSnapshot, MessagePage, MessageWindow, PagedIndexedSessionsResult,
    RebuildSearchIndexResult, RefreshSearchIndexResult, SearchContentResult, SearchIndexChangeStatus,
    SearchIndexStatus, StartupIndexSnapshot,
};

static INDEX_WRITE_LOCK: LazyLock<Mutex<()>> = LazyLock::new(|| Mutex::new(()));

fn empty_index_status() -> SearchIndexStatus {
    let db_path_buf = db::db_path();
    let now = chrono::Local::now();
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
        server_now_ms: now.timestamp_millis(),
        server_timezone_offset_minutes: now.offset().local_minus_utc() / 60,
        error_count: 0,
        sources: Vec::new(),
    }
}

fn search_db_exists() -> bool {
    db::db_path().exists()
}

/// Returns false for a missing or uninitialized index, without migrating or counting rows.
pub fn check_readonly_index() -> Result<bool, String> {
    if !db::db_path()
        .try_exists()
        .map_err(|e| format!("Failed to inspect search DB path: {e}"))?
    {
        return Ok(false);
    }
    let connection = db::open_readonly_connection()?;
    schema::check_readonly_schema(&connection)
}

pub fn rebuild_index() -> Result<RebuildSearchIndexResult, String> {
    let _guard = INDEX_WRITE_LOCK
        .lock()
        .map_err(|_| "Search index write lock is poisoned".to_string())?;
    let mut connection = db::open_connection()?;
    schema::run_migrations(&connection)?;
    indexer::rebuild_index(&mut connection)
}

/// Apply pending schema migrations at app startup so read-only entry points can
/// safely use columns/tables introduced by the current version.
pub fn migrate_index_on_startup() -> Result<(), String> {
    if !search_db_exists() {
        return Ok(());
    }
    let _guard = INDEX_WRITE_LOCK
        .lock()
        .map_err(|_| "Search index write lock is poisoned".to_string())?;
    let connection = db::open_connection()?;
    schema::run_migrations(&connection)
}

/// Hide sessions explicitly cleaned from the index when the UI falls back to
/// reading providers directly. Returns an error when the exclusion table
/// exists but cannot be read, so callers can avoid presenting unfiltered source
/// rows as if they were verified.
pub fn try_filter_cleaned_sessions(
    sessions: Vec<crate::session_manager::SessionMeta>,
) -> Result<Vec<crate::session_manager::SessionMeta>, String> {
    if !search_db_exists() {
        return Ok(sessions);
    }
    let connection = db::open_readonly_connection()?;
    let mut stmt = connection
        .prepare(
            "SELECT provider_id, provider_session_id, content_fingerprint FROM cleaned_sessions",
        )
        .map_err(|e| format!("Failed to read cleanup exclusions: {e}"))?;
    let rows = stmt
        .query_map([], |row| {
            Ok((
                (row.get::<_, String>(0)?, row.get::<_, String>(1)?),
                row.get::<_, String>(2)?,
            ))
        })
        .map_err(|e| format!("Failed to query cleanup exclusions: {e}"))?;
    let mut exclusions = std::collections::HashMap::new();
    for row in rows {
        let (key, fingerprint) =
            row.map_err(|e| format!("Failed to read cleanup exclusions: {e}"))?;
        exclusions.insert(key, fingerprint);
    }
    if exclusions.is_empty() {
        return Ok(sessions);
    }
    Ok(sessions
        .into_iter()
        .filter(|session| {
            let key = (session.provider_id.clone(), session.session_id.clone());
            let Some(expected) = exclusions.get(&key) else {
                return true;
            };
            let Some(source_path) = session.source_path.as_deref() else {
                return false;
            };
            let Ok(content) =
                crate::session_manager::load_session_content(&session.provider_id, source_path)
            else {
                return false;
            };
            let base = crate::session_manager::history_content_fingerprint(&content.messages);
            match crate::session_manager::history_cleanup_fingerprint(
                &session.provider_id,
                source_path,
                &base,
            ) {
                Ok(current) => current != *expected,
                Err(_) => false,
            }
        })
        .collect())
}

/// Hide sessions explicitly cleaned from the index when the UI falls back to
/// reading providers directly. The cleanup scanner itself must keep seeing the
/// preserved source files, so this filter is only for normal list responses.
pub fn filter_cleaned_sessions(
    sessions: Vec<crate::session_manager::SessionMeta>,
) -> Vec<crate::session_manager::SessionMeta> {
    let fallback = sessions.clone();
    try_filter_cleaned_sessions(sessions).unwrap_or(fallback)
}

/// Read the startup snapshot from an existing readable index without scanning
/// provider directories or computing full statistics.
pub fn load_startup_index_snapshot(
    preferred_source: Option<&str>,
) -> Result<StartupIndexSnapshot, String> {
    if !search_db_exists() {
        return Ok(StartupIndexSnapshot::Missing);
    }
    let connection = db::open_readonly_connection()?;
    if !schema::is_startup_schema_readable(&connection)? {
        return Ok(StartupIndexSnapshot::Incompatible);
    }
    query::startup_snapshot(&connection, preferred_source)
        .map(StartupIndexSnapshot::Ready)
}

/// Read all visible indexed sessions and projects for one source in a single
/// short read transaction.
pub fn load_indexed_source_snapshot(
    provider_id: &str,
) -> Result<Option<IndexedSourceSnapshot>, String> {
    if !search_db_exists() {
        return Ok(None);
    }
    let connection = db::open_readonly_connection()?;
    if !schema::is_startup_schema_readable(&connection)? {
        return Ok(None);
    }
    query::source_snapshot(&connection, provider_id).map(Some)
}

pub fn list_indexed_source_ids() -> Result<Vec<String>, String> {
    if !search_db_exists() {
        return Ok(Vec::new());
    }
    let connection = db::open_readonly_connection()?;
    if !schema::is_startup_schema_readable(&connection)? {
        return Ok(Vec::new());
    }
    query::list_visible_source_ids(&connection)
}

/// Refresh only one provider through the shared write path so a first import
/// can reuse the scan that populates its first-screen index rows.
pub fn refresh_index_for_provider(provider_id: &str) -> Result<RefreshSearchIndexResult, String> {
    let _guard = INDEX_WRITE_LOCK
        .lock()
        .map_err(|_| "Search index write lock is poisoned".to_string())?;
    let mut connection = db::open_connection()?;
    schema::run_migrations(&connection)?;
    let providers = std::collections::HashSet::from([provider_id.to_string()]);
    indexer::refresh_index_scoped(&mut connection, Some(&providers))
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

#[allow(dead_code)]
pub(crate) fn refresh_index_scoped(
    providers: &std::collections::HashSet<String>,
) -> Result<RefreshSearchIndexResult, String> {
    let _guard = INDEX_WRITE_LOCK
        .lock()
        .map_err(|_| "Search index write lock is poisoned".to_string())?;
    let mut connection = db::open_connection()?;
    schema::run_migrations(&connection)?;
    indexer::refresh_index_scoped(&mut connection, Some(providers))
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
    refresh_index_with_progress_scoped(None, &Default::default(), on_progress)
}

#[allow(dead_code)]
pub(crate) fn refresh_index_with_progress_scoped<F>(
    providers: Option<&std::collections::HashSet<String>>,
    deferred: &crate::session_manager::DeferredPaths,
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
    indexer::refresh_index_with_progress_scoped(&mut connection, providers, deferred, on_progress)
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

pub fn get_indexed_message_window(
    provider_id: &str,
    source_path: &str,
    window: MessageWindow,
) -> Result<MessagePage, SearchIndexError> {
    let mut connection = db::open_readonly_connection()
        .map_err(|e| SearchIndexError::internal(format!("Failed to open search DB: {e}")))?;
    // Keep session lookup and both sides of the cursor on the same snapshot during refresh.
    let snapshot = connection
        .transaction()
        .map_err(|e| SearchIndexError::internal(format!("Failed to start index read: {e}")))?;
    query::get_message_window(&snapshot, provider_id, source_path, window)
}

pub fn search_content(
    query: &str,
    limit: usize,
    provider_id: Option<&str>,
    since_ts: Option<i64>,
    project_path: Option<&str>,
    sort_by: Option<&str>,
) -> Result<SearchContentResult, String> {
    search_content_page(query, limit, 0, provider_id, since_ts, project_path, sort_by)
}

pub fn search_content_page(
    query: &str,
    limit: usize,
    offset: usize,
    provider_id: Option<&str>,
    since_ts: Option<i64>,
    project_path: Option<&str>,
    sort_by: Option<&str>,
) -> Result<SearchContentResult, String> {
    if !search_db_exists() {
        return Ok(query::empty_search_result());
    }

    let mut connection = db::open_readonly_connection()?;
    // Count and page must see the same snapshot even if the GUI refreshes the index.
    let snapshot = connection
        .transaction()
        .map_err(|e| format!("Failed to start search read: {e}"))?;
    query::search_content(
        &snapshot,
        query,
        limit,
        offset,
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

pub fn delete_source_missing_indexed_session(
    provider_id: &str,
    source_path: &str,
) -> Result<bool, String> {
    let _guard = INDEX_WRITE_LOCK
        .lock()
        .map_err(|_| "Search index write lock is poisoned".to_string())?;
    let mut connection = db::open_connection()?;
    schema::run_migrations(&connection)?;
    indexer::delete_source_missing_indexed_session(&mut connection, provider_id, source_path)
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

        assert!(!check_readonly_index().expect("missing index"));
        assert!(!index_dir.exists());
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
    fn readonly_index_distinguishes_uninitialized_and_empty_from_incompatible() {
        let db = rusqlite::Connection::open_in_memory().unwrap();
        assert!(!schema::check_readonly_schema(&db).unwrap());
        schema::run_migrations(&db).unwrap();
        assert!(schema::check_readonly_schema(&db).unwrap());
        db.execute_batch("PRAGMA user_version = 1").unwrap();
        assert!(schema::check_readonly_schema(&db).is_err());
    }

    #[test]
    fn readonly_index_rejects_missing_message_search_and_stats_schema() {
        for change in [
            "DROP TABLE messages",
            "ALTER TABLE messages DROP COLUMN truncated",
            "DROP TABLE messages_fts",
            "DROP TABLE messages_fts; CREATE TABLE messages_fts(search_text TEXT)",
            "DROP TABLE sync_log",
        ] {
            let db = rusqlite::Connection::open_in_memory().unwrap();
            schema::run_migrations(&db).unwrap();
            db.execute_batch(change).unwrap();
            db.execute_batch("PRAGMA query_only = ON").unwrap();
            assert!(schema::check_readonly_schema(&db).is_err(), "{change}");
        }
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
        assert_eq!(refreshed.removed_sessions, 0);
        assert_eq!(refreshed.updated_sessions, 1);

        let hits = search_content("ALPHA_1", 10, Some("claude"), None, None, Some("relevance"))
            .expect("search retained session")
            .hits;
        assert!(!hits.is_empty());
        assert!(delete_indexed_session("claude", &fixture.source_path).unwrap());
        let hits = search_content("ALPHA_1", 10, Some("claude"), None, None, Some("relevance"))
            .expect("search deleted session")
            .hits;
        assert!(hits.is_empty());
    }

    #[test]
    fn source_missing_session_can_be_deleted_from_index() {
        let _guard = env_lock()
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let fixture = SearchFixture::new();
        rebuild_index().expect("initial rebuild");
        fixture.remove_session("session-claude-1");
        refresh_index().expect("mark source missing");
        assert_eq!(list_indexed_sessions(10, Some("claude")).unwrap().len(), 1);
        assert!(
            list_indexed_sessions(10, Some("claude")).unwrap()[0]
                .source_missing
        );
        let messages = get_indexed_session_messages("claude", &fixture.source_path).unwrap();
        assert!(messages[0].content.contains("XYLOPHONE_CANARY_42"));
        let result = search_content("XYLOPHONE_CANARY_42", 10, Some("claude"), None, None, None).unwrap();
        assert!(result.hits.iter().any(|hit| hit.source_path == fixture.source_path));
        assert!(delete_source_missing_indexed_session("claude", &fixture.source_path).unwrap());
        assert!(list_indexed_sessions(10, Some("claude")).unwrap().is_empty());
    }

    #[cfg(feature = "desktop")]
    #[test]
    fn cleanup_projects_include_retained_and_unindexed_sources() {
        let _guard = env_lock().lock().unwrap_or_else(|e| e.into_inner());
        let fixture = SearchFixture::new();
        rebuild_index().unwrap();
        fixture.remove_session("session-claude-1");
        refresh_index().unwrap();
        fixture.write_codex_session_with_tooling("codex-tool-session");
        let projects = history_cleanup_projects().unwrap();
        assert!(projects["claude"].contains(&fixture.claude_project_path));
        assert!(projects["codex"].contains(&fixture.claude_project_path));
    }

    #[test]
    fn history_cleanup_only_index_and_file_delete_flow() {
        let _guard = env_lock()
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let fixture = SearchFixture::new();
        rebuild_index().expect("initial rebuild");
        let source_bytes = fs::read(&fixture.source_path).expect("read source");

        let scan = scan_history_cleanup(HistoryCleanupScanRequest {
            preset: Some("3m".to_string()),
            provider_ids: vec!["claude".to_string()],
            ..Default::default()
        })
        .expect("scan cleanup");
        let candidate = scan
            .candidates
            .iter()
            .find(|candidate| candidate.session_id == "session-claude-1")
            .expect("cleanup candidate");
        assert_eq!(candidate.category, "both");
        assert_eq!(candidate.file_count, 1);
        assert!(candidate.selectable_index);

        let result = execute_history_cleanup(HistoryCleanupExecuteRequest {
            scan_token: scan.scan_token.clone(),
            delete_files: false,
            selected_ids: vec![candidate.id.clone()],
        })
        .expect("execute index-only cleanup");
        assert_eq!(result.completed_items, 1);
        assert_eq!(result.deleted_db_sessions, 1);
        assert_eq!(result.deleted_files, 0);
        assert_eq!(fs::read(&fixture.source_path).expect("source preserved"), source_bytes);
        assert_eq!(result.excluded_sessions, 1);
        assert!(search_content("XYLOPHONE_CANARY_42", 10, Some("claude"), None, None, Some("relevance"))
            .unwrap()
            .hits
            .is_empty());
        let connection = super::db::open_connection().expect("open index database");
        let exclusion_count: i64 = connection
            .query_row(
                "SELECT COUNT(*) FROM cleaned_sessions WHERE provider_id = 'claude' AND provider_session_id = 'session-claude-1'",
                [],
                |row| row.get(0),
            )
            .expect("count cleanup exclusion");
        assert_eq!(exclusion_count, 1);
        drop(connection);

        refresh_index().expect("refresh respects exclusion");
        assert!(search_content("XYLOPHONE_CANARY_42", 10, Some("claude"), None, None, Some("relevance"))
            .unwrap()
            .hits
            .is_empty());

        fixture.write_session(
            "session-claude-1",
            &[
                ("user", "Investigate XYLOPHONE_CANARY_42"),
                ("assistant", "NEW_ACTIVITY_AFTER_CLEANUP"),
            ],
        );
        let refreshed = refresh_index().expect("refresh reimports new activity");
        assert_eq!(refreshed.added_sessions, 1);
        assert!(!search_content("XYLOPHONE_CANARY_42", 10, Some("claude"), None, None, Some("relevance"))
            .unwrap()
            .hits
            .is_empty());

        let scan = scan_history_cleanup(HistoryCleanupScanRequest {
            preset: Some("3m".to_string()),
            provider_ids: vec!["claude".to_string()],
            ..Default::default()
        })
        .expect("rescan cleanup");
        let candidate = scan
            .candidates
            .iter()
            .find(|candidate| candidate.session_id == "session-claude-1")
            .expect("cleanup candidate after reimport");
        assert_eq!(candidate.category, "both");
        let result = execute_history_cleanup(HistoryCleanupExecuteRequest {
            scan_token: scan.scan_token,
            delete_files: true,
            selected_ids: vec![candidate.id.clone()],
        })
        .expect("execute cleanup with files");
        assert_eq!(result.completed_items, 1);
        assert_eq!(result.deleted_db_sessions, 1);
        assert_eq!(result.deleted_files, 1);
        assert_eq!(result.excluded_sessions, 0);
        assert!(!PathBuf::from(&fixture.source_path).exists());
        let connection = super::db::open_connection().expect("open index database");
        let exclusion_count: i64 = connection
            .query_row(
                "SELECT COUNT(*) FROM cleaned_sessions WHERE provider_id = 'claude' AND provider_session_id = 'session-claude-1'",
                [],
                |row| row.get(0),
            )
            .expect("count cleanup exclusion after file delete");
        assert_eq!(exclusion_count, 0);
        drop(connection);
        assert!(search_content("XYLOPHONE_CANARY_42", 10, Some("claude"), None, None, Some("relevance"))
            .unwrap()
            .hits
            .is_empty());
    }

    #[test]
    fn history_cleanup_local_only_requires_file_delete_and_works_without_index() {
        let _guard = env_lock()
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let fixture = SearchFixture::new();
        let scan = scan_history_cleanup(HistoryCleanupScanRequest {
            preset: Some("3m".to_string()),
            provider_ids: vec!["claude".to_string()],
            ..Default::default()
        })
        .expect("local-only cleanup scan");
        let candidate = scan
            .candidates
            .iter()
            .find(|candidate| candidate.session_id == "session-claude-1")
            .expect("local-only candidate");
        assert_eq!(candidate.category, "local_only");
        assert_eq!(candidate.file_count, 1);
        assert!(!super::db::db_path().exists());

        let err = execute_history_cleanup(HistoryCleanupExecuteRequest {
            scan_token: scan.scan_token.clone(),
            delete_files: false,
            selected_ids: vec![candidate.id.clone()],
        })
        .expect_err("local-only cleanup must be explicit about deleting files");
        assert!(err.contains("仅本地对话"));

        let result = execute_history_cleanup(HistoryCleanupExecuteRequest {
            scan_token: scan.scan_token,
            delete_files: true,
            selected_ids: vec![candidate.id.clone()],
        })
        .expect("local-only file delete");
        assert_eq!(result.completed_items, 1);
        assert_eq!(result.deleted_files, 1);
        assert_eq!(result.deleted_db_sessions, 0);
        assert!(!PathBuf::from(&fixture.source_path).exists());
    }

    #[test]
    fn omp_subagents_fold_into_parent_cleanup_and_legacy_rows_are_pruned() {
        let _guard = env_lock()
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let _fixture = SearchFixture::new();
        let now = chrono::Utc::now();
        let old = now - chrono::Duration::days(160);
        let old_child = now - chrono::Duration::days(150);
        let recent = now - chrono::Duration::hours(1);
        let old_iso = old.to_rfc3339_opts(chrono::SecondsFormat::Millis, true);
        let old_child_iso = old_child.to_rfc3339_opts(chrono::SecondsFormat::Millis, true);
        let recent_iso = recent.to_rfc3339_opts(chrono::SecondsFormat::Millis, true);
        let omp_root = PathBuf::from(std::env::var("ACLIV_OMP_DIR").expect("omp root env"));
        let project_dir = omp_root.join("-tmp-OMPProject");
        let stem = "2026-05-01T00-00-00-000Z_omp-parent";
        let parent_path = project_dir.join(format!("{stem}.jsonl"));
        let sidecar_dir = project_dir.join(stem);
        fs::create_dir_all(&sidecar_dir).expect("create OMP sidecar");
        let parent_lines = [
            json!({
                "type": "session",
                "version": 3,
                "id": "omp-parent",
                "timestamp": old_iso,
                "cwd": "/tmp/omp-project"
            }),
            json!({
                "type": "message",
                "id": "p1",
                "timestamp": old_iso,
                "message": {
                    "role": "assistant",
                    "content": [{"type": "text", "text": "PARENT_OLD"}]
                }
            }),
        ]
        .into_iter()
        .map(|value| value.to_string())
        .collect::<Vec<_>>()
        .join("\n");
        fs::write(&parent_path, format!("{parent_lines}\n")).expect("write OMP parent");
        let child_path = sidecar_dir.join("Reviewer.jsonl");
        let write_child = |message_timestamp: &str| {
            let child_lines = [
                json!({
                    "type": "session",
                    "version": 3,
                    "id": "omp-subagent-1",
                    "timestamp": old_iso,
                    "cwd": "/tmp/omp-project",
                    "parentSession": parent_path.to_string_lossy(),
                    "forkTrigger": "task"
                }),
                json!({
                    "type": "message",
                    "id": "c1",
                    "timestamp": message_timestamp,
                    "message": {
                        "role": "assistant",
                        "content": [{"type": "text", "text": "SUBAGENT_ACTIVITY"}]
                    }
                }),
            ]
            .into_iter()
            .map(|value| value.to_string())
            .collect::<Vec<_>>()
            .join("\n");
            fs::write(&child_path, format!("{child_lines}\n")).expect("write OMP subagent");
        };
        write_child(&recent_iso);

        rebuild_index().expect("rebuild with OMP parent");
        let indexed = list_indexed_sessions(10, Some("omp")).expect("omp sessions");
        assert_eq!(indexed.len(), 1);
        assert_eq!(indexed[0].session_id, "omp-parent");

        // Simulate a legacy row indexed before nested subagent transcripts were excluded.
        let connection = super::db::open_connection().expect("open index");
        let (project_id, source_id): (i64, i64) = connection
            .query_row(
                "SELECT s.project_id, s.source_id FROM sessions s JOIN sources src ON src.id = s.source_id WHERE src.name = 'omp' LIMIT 1",
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .expect("omp project/source");
        connection
            .execute(
                "INSERT INTO sessions (project_id, source_id, provider_session_id, source_path, title, last_active_at, message_count) VALUES (?, ?, 'omp-subagent-1', ?, 'legacy subagent', ?, 1)",
                rusqlite::params![
                    project_id,
                    source_id,
                    child_path.to_string_lossy().to_string(),
                    old.timestamp_millis()
                ],
            )
            .expect("insert legacy nested row");
        drop(connection);

        let refreshed = refresh_index().expect("refresh prunes nested OMP row");
        assert_eq!(refreshed.removed_sessions, 1);
        assert_eq!(refreshed.error_sessions, 0);
        let indexed = list_indexed_sessions(10, Some("omp")).expect("omp sessions after prune");
        assert_eq!(indexed.len(), 1);
        assert_eq!(indexed[0].session_id, "omp-parent");

        // Recent linked subagent activity protects the whole parent group.
        let active_scan = scan_history_cleanup(HistoryCleanupScanRequest {
            preset: Some("3m".to_string()),
            provider_ids: vec!["omp".to_string()],
            ..Default::default()
        })
        .expect("scan OMP cleanup with active subagent");
        assert!(active_scan.candidates.is_empty());

        // Once the linked subagent is also inactive, only the parent is a candidate.
        write_child(&old_child_iso);
        let scan = scan_history_cleanup(HistoryCleanupScanRequest {
            preset: Some("3m".to_string()),
            provider_ids: vec!["omp".to_string()],
            ..Default::default()
        })
        .expect("scan OMP cleanup");
        assert!(!scan
            .candidates
            .iter()
            .any(|candidate| candidate.session_id == "omp-subagent-1"));
        let parent = scan
            .candidates
            .iter()
            .find(|candidate| candidate.session_id == "omp-parent")
            .expect("parent cleanup candidate");
        assert_eq!(parent.category, "both");
        assert_eq!(parent.last_active_at, Some(old_child.timestamp_millis()));
        assert!(parent.file_count >= 2);

        let result = execute_history_cleanup(HistoryCleanupExecuteRequest {
            scan_token: scan.scan_token,
            delete_files: true,
            selected_ids: vec![parent.id.clone()],
        })
        .expect("delete OMP parent and sidecar");
        assert_eq!(result.completed_items, 1);
        assert_eq!(result.deleted_db_sessions, 1);
        assert!(result.deleted_files >= 2);
        assert!(!parent_path.exists());
        assert!(!sidecar_dir.exists());
    }

    #[test]
    fn history_cleanup_handles_upstream_deleted_index_only_session() {
        let _guard = env_lock()
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let fixture = SearchFixture::new();
        rebuild_index().expect("initial rebuild");
        fs::remove_file(&fixture.source_path).expect("remove source");
        refresh_index().expect("refresh retains source-missing copy");

        let scan = scan_history_cleanup(HistoryCleanupScanRequest {
            preset: Some("3m".to_string()),
            provider_ids: vec!["claude".to_string()],
            ..Default::default()
        })
        .expect("scan index-only cleanup");
        let candidate = scan
            .candidates
            .iter()
            .find(|candidate| candidate.session_id == "session-claude-1")
            .expect("index-only candidate");
        assert_eq!(candidate.category, "index_only");
        assert_eq!(candidate.file_count, 0);
        assert!(candidate.selectable_index);
        let result = execute_history_cleanup(HistoryCleanupExecuteRequest {
            scan_token: scan.scan_token,
            delete_files: false,
            selected_ids: vec![candidate.id.clone()],
        })
        .expect("delete index-only session");
        assert_eq!(result.completed_items, 1);
        assert_eq!(result.deleted_db_sessions, 1);
        assert_eq!(result.deleted_files, 0);
        assert!(list_indexed_sessions(10, Some("claude")).unwrap().is_empty());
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
    fn zcode_sessions_index_and_removed_tasks_are_pruned() {
        let _guard = env_lock()
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let fixture = SearchFixture::new();
        let home = fixture._tempdir.path().join(".zcode");
        let db_dir = home.join("cli/db");
        fs::create_dir_all(&db_dir).expect("create zcode db dir");
        let database = rusqlite::Connection::open(db_dir.join("db.sqlite")).expect("open zcode db");
        database
            .execute_batch(
                r#"
                CREATE TABLE session (
                    id TEXT PRIMARY KEY, project_id TEXT NOT NULL, parent_id TEXT,
                    directory TEXT NOT NULL, title TEXT NOT NULL,
                    time_created INTEGER NOT NULL, time_updated INTEGER NOT NULL,
                    time_archived INTEGER,
                    task_type TEXT NOT NULL DEFAULT 'interactive',
                    title_source TEXT NOT NULL DEFAULT 'first_input'
                );
                CREATE TABLE message (
                    id TEXT PRIMARY KEY, session_id TEXT NOT NULL,
                    time_created INTEGER NOT NULL, time_updated INTEGER NOT NULL,
                    data TEXT NOT NULL, sequence INTEGER
                );
                CREATE TABLE part (
                    id TEXT PRIMARY KEY, message_id TEXT NOT NULL, session_id TEXT NOT NULL,
                    time_created INTEGER NOT NULL, time_updated INTEGER NOT NULL,
                    data TEXT NOT NULL, sequence INTEGER
                );
                INSERT INTO session VALUES
                    ('sess_keep', 'p', NULL, '/work/app', '保留会话', 1000, 5000, NULL, 'interactive', 'first_input'),
                    ('sess_drop', 'p', NULL, '/work/app', '待删除会话', 1000, 4000, NULL, 'interactive', 'first_input');
                INSERT INTO message VALUES
                    ('m1', 'sess_keep', 1000, 1000, '{"role":"user","time":{"created":1000}}', 0),
                    ('m2', 'sess_keep', 2000, 2000, '{"role":"assistant","time":{"created":2000}}', 1),
                    ('m3', 'sess_drop', 1000, 1000, '{"role":"user","time":{"created":1000}}', 0);
                INSERT INTO part VALUES
                    ('p1', 'm1', 'sess_keep', 1000, 1000, '{"type":"text","text":"保留提问"}', 0),
                    ('p2', 'm2', 'sess_keep', 2000, 2000, '{"type":"text","text":"保留回答"}', 0),
                    ('p3', 'm3', 'sess_drop', 1000, 1000, '{"type":"text","text":"删除提问"}', 0);
                "#,
            )
            .expect("write zcode fixture");
        drop(database);

        rebuild_index().expect("initial rebuild");
        let sessions = list_indexed_sessions(20, Some("zcode")).expect("zcode sessions");
        assert_eq!(sessions.len(), 2);
        let keep = sessions
            .iter()
            .find(|session| session.session_id == "sess_keep")
            .expect("kept session");
        let messages = get_indexed_session_messages("zcode", &keep.source_path).expect("messages");
        assert_eq!(messages.len(), 2);
        assert_eq!(messages[0].content, "保留提问");
        assert_eq!(messages[1].content, "保留回答");

        let tasks_dir = home.join("v2");
        fs::create_dir_all(&tasks_dir).expect("create tasks dir");
        let tasks = rusqlite::Connection::open(tasks_dir.join("tasks-index.sqlite"))
            .expect("open tasks index");
        tasks
            .execute_batch(
                r#"
                CREATE TABLE tasks (task_id TEXT, deleted INTEGER, migration_source TEXT);
                INSERT INTO tasks VALUES ('sess_drop', 1, NULL);
                "#,
            )
            .expect("write tasks index");
        drop(tasks);

        assert!(has_index_changes().expect("tasks change detected").changed);
        let refreshed = refresh_index().expect("refresh zcode");
        assert_eq!(refreshed.removed_sessions, 1);
        let sessions = list_indexed_sessions(20, Some("zcode")).expect("zcode sessions after prune");
        assert_eq!(sessions.len(), 1);
        assert_eq!(sessions[0].session_id, "sess_keep");
        assert!(!sessions[0].source_missing);
        let hits = search_content(
            "保留提问",
            10,
            Some("zcode"),
            None,
            None,
            Some("relevance"),
        )
        .expect("search zcode content")
        .hits;
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].message_role, "user");

        // A temporarily missing ZCode database must not discard the indexed copy.
        fs::remove_file(home.join("cli/db/db.sqlite")).expect("remove zcode db");
        refresh_index().expect("refresh after zcode db disappears");
        let sessions = list_indexed_sessions(20, Some("zcode")).expect("retained zcode copy");
        assert_eq!(sessions.len(), 1);
        assert_eq!(sessions[0].session_id, "sess_keep");
        assert!(sessions[0].source_missing);
    }

    #[test]
    fn zcode_history_cleanup_only_removes_index_copy() {
        let _guard = env_lock()
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let fixture = SearchFixture::new();
        let home = fixture._tempdir.path().join(".zcode");
        let db_dir = home.join("cli/db");
        fs::create_dir_all(&db_dir).expect("create zcode db dir");
        let db_path = db_dir.join("db.sqlite");
        let database = rusqlite::Connection::open(&db_path).expect("open zcode db");
        database
            .execute_batch(
                r#"
                CREATE TABLE session (
                    id TEXT PRIMARY KEY, project_id TEXT NOT NULL, parent_id TEXT,
                    directory TEXT NOT NULL, title TEXT NOT NULL,
                    time_created INTEGER NOT NULL, time_updated INTEGER NOT NULL,
                    time_archived INTEGER,
                    task_type TEXT NOT NULL DEFAULT 'interactive',
                    title_source TEXT NOT NULL DEFAULT 'first_input'
                );
                CREATE TABLE message (
                    id TEXT PRIMARY KEY, session_id TEXT NOT NULL,
                    time_created INTEGER NOT NULL, time_updated INTEGER NOT NULL,
                    data TEXT NOT NULL, sequence INTEGER
                );
                CREATE TABLE part (
                    id TEXT PRIMARY KEY, message_id TEXT NOT NULL, session_id TEXT NOT NULL,
                    time_created INTEGER NOT NULL, time_updated INTEGER NOT NULL,
                    data TEXT NOT NULL, sequence INTEGER
                );
                INSERT INTO session VALUES
                    ('sess_cleanup', 'p', NULL, '/work/app', '待清理会话', 1000, 5000, NULL, 'interactive', 'first_input');
                INSERT INTO message VALUES
                    ('m1', 'sess_cleanup', 1000, 1000, '{"role":"user","time":{"created":1000},"semantics":{"kind":"user_prompt","origin":"real_user"}}', 0),
                    ('m2', 'sess_cleanup', 1500, 1500, '{"role":"user","time":{"created":1500},"semantics":{"kind":"system_reminder","transcriptVisibility":"hidden","source":"environment"}}', 1),
                    ('m3', 'sess_cleanup', 2000, 2000, '{"role":"assistant","time":{"created":2000},"semantics":{"kind":"assistant_response","transcriptVisibility":"visible"}}', 2);
                INSERT INTO part VALUES
                    ('p1', 'm1', 'sess_cleanup', 1000, 1000, '{"type":"text","text":"清理检索关键字"}', 0),
                    ('p2', 'm2', 'sess_cleanup', 1500, 1500, '{"type":"text","text":"隐藏提醒不应命中"}', 0),
                    ('p3', 'm3', 'sess_cleanup', 2000, 2000, '{"type":"text","text":"清理回答"}', 0);
                "#,
            )
            .expect("write zcode fixture");
        drop(database);

        rebuild_index().expect("rebuild");
        assert_eq!(
            search_content("清理检索关键字", 10, Some("zcode"), None, None, Some("relevance"))
                .expect("search visible zcode content")
                .hits
                .len(),
            1
        );
        assert_eq!(
            search_content("隐藏提醒不应命中", 10, Some("zcode"), None, None, Some("relevance"))
                .expect("search hidden zcode meta")
                .hits
                .len(),
            0
        );

        let scan = scan_history_cleanup(HistoryCleanupScanRequest {
            preset: Some("3m".to_string()),
            provider_ids: vec!["zcode".to_string()],
            ..Default::default()
        })
        .expect("scan zcode cleanup");
        let candidate = scan
            .candidates
            .iter()
            .find(|candidate| candidate.session_id == "sess_cleanup")
            .expect("zcode cleanup candidate");
        assert_eq!(candidate.category, "both");
        assert!(candidate.has_index);
        assert!(candidate.has_local);
        assert!(candidate.selectable_index);
        assert!(!candidate.selectable_files);
        assert!(!candidate.file_delete_supported);

        let err = execute_history_cleanup(HistoryCleanupExecuteRequest {
            scan_token: scan.scan_token.clone(),
            delete_files: true,
            selected_ids: vec![candidate.id.clone()],
        })
        .expect_err("zcode shared database cannot delete source files");
        assert!(!err.is_empty());

        let result = execute_history_cleanup(HistoryCleanupExecuteRequest {
            scan_token: scan.scan_token.clone(),
            delete_files: false,
            selected_ids: vec![candidate.id.clone()],
        })
        .expect("cleanup zcode index copy");
        assert_eq!(result.completed_items, 1);
        assert_eq!(result.deleted_db_sessions, 1);
        assert_eq!(result.deleted_files, 0);
        assert_eq!(result.excluded_sessions, 1);
        assert!(db_path.is_file());
        let source_connection = rusqlite::Connection::open(&db_path).expect("open zcode source");
        let source_count: i64 = source_connection
            .query_row("SELECT COUNT(*) FROM session WHERE id = 'sess_cleanup'", [], |row| row.get(0))
            .expect("count source session");
        assert_eq!(source_count, 1);
        drop(source_connection);
        assert!(search_content("清理检索关键字", 10, Some("zcode"), None, None, Some("relevance"))
            .expect("search after cleanup")
            .hits
            .is_empty());
        refresh_index().expect("refresh respects zcode cleanup exclusion");
        assert!(list_indexed_sessions(10, Some("zcode"))
            .expect("list after refresh")
            .is_empty());
    }

    #[test]
    fn zcode_manifest_and_watch_events_cover_database_and_tasks() {
        let _guard = env_lock()
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let fixture = SearchFixture::new();
        let home = fixture._tempdir.path().join(".zcode");
        let db_dir = home.join("cli/db");
        let tasks_dir = home.join("v2");
        fs::create_dir_all(&db_dir).expect("create zcode db dir");
        fs::create_dir_all(&tasks_dir).expect("create zcode tasks dir");
        let database = db_dir.join("db.sqlite");
        let database_wal = db_dir.join("db.sqlite-wal");
        let tasks = tasks_dir.join("tasks-index.sqlite");
        fs::write(&database, b"db").expect("write zcode db");
        fs::write(&database_wal, b"wal").expect("write zcode wal");
        fs::write(&tasks, b"tasks").expect("write zcode tasks");

        let files = manifest::collect_provider_files("zcode").expect("collect zcode files");
        assert!(files.contains(&database));
        assert!(files.contains(&database_wal));
        assert!(files.contains(&tasks));

        let before = manifest::provider_manifest("zcode").expect("zcode manifest");
        fs::write(&database, b"db-updated").expect("update zcode db");
        let after = manifest::provider_manifest("zcode").expect("updated zcode manifest");
        assert_ne!(before, after);

        assert!(manifest::event_provider_matches("zcode", &database));
        assert!(manifest::event_provider_matches("zcode", &database_wal));
        assert!(manifest::event_provider_matches("zcode", &tasks));
        assert!(!manifest::event_provider_matches(
            "zcode",
            &home.join("cli/db/unrelated.txt")
        ));
        assert!(!manifest::event_provider_matches(
            "zcode",
            &tasks_dir.join("config.json")
        ));

        let targets = manifest::collect_watch_targets();
        assert!(targets.iter().any(|target| {
            target.provider_id == "zcode" && target.path == db_dir && target.recursive
        }));
        assert!(targets.iter().any(|target| {
            target.provider_id == "zcode" && target.path == tasks && !target.recursive
        }));
    }

    #[test]
    fn stale_content_revision_triggers_reparse() {
        let _guard = env_lock()
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let fixture = SearchFixture::new();
        fixture.write_session("revision-session", &[("user", "hello")]);
        rebuild_index().expect("initial rebuild");
        assert!(!has_index_changes().expect("fresh index").changed);

        let source_path = PathBuf::from(&fixture.claude_project_path)
            .join("revision-session.jsonl")
            .to_string_lossy()
            .to_string();
        let connection = super::db::open_connection().expect("open index");
        connection
            .execute(
                "UPDATE sessions SET index_revision = 0 WHERE provider_session_id = 'revision-session'",
                [],
            )
            .expect("mark stale revision");
        connection
            .execute(
                "UPDATE messages SET content_text = 'legacy' WHERE session_id = (SELECT id FROM sessions WHERE provider_session_id = 'revision-session')",
                [],
            )
            .expect("simulate legacy message rows");
        drop(connection);

        assert!(has_index_changes().expect("stale revision").changed);
        refresh_index().expect("refresh stale content revision");
        assert!(!has_index_changes().expect("refreshed revision").changed);
        let messages = get_indexed_session_messages("claude", &source_path).expect("indexed messages");
        assert_eq!(messages.len(), 1);
        assert_eq!(messages[0].content, "hello");
    }

    #[test]
    fn manifest_detects_copied_file_with_old_mtime() {
        let _guard = env_lock()
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let fixture = SearchFixture::new();

        rebuild_index().expect("initial rebuild");
        assert!(!has_index_changes().expect("unchanged manifest").changed);

        let original = PathBuf::from(&fixture.source_path);
        let copy = original.parent().unwrap().join("old-copied-session.jsonl");
        let content = fs::read_to_string(&original)
            .expect("read source session")
            .replace("session-claude-1", "old-copied-session");
        fs::write(&copy, content).expect("write copied session");
        let file = fs::OpenOptions::new()
            .write(true)
            .open(&copy)
            .expect("open copied session");
        let old_time =
            std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_500_000_000);
        file.set_times(std::fs::FileTimes::new().set_modified(old_time))
            .expect("preserve old copied mtime");
        drop(file);

        assert!(has_index_changes().expect("copied file manifest").changed);
        let refreshed = refresh_index().expect("refresh copied session");
        assert_eq!(refreshed.added_sessions, 1);
        let sessions = list_indexed_sessions(20, Some("claude")).expect("indexed claude sessions");
        assert!(sessions
            .iter()
            .any(|session| session.session_id == "old-copied-session"));
        assert!(!has_index_changes().expect("manifest after refresh").changed);
    }

    #[test]
    fn codex_state_metadata_update_preserves_messages() {
        let _guard = env_lock()
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let fixture = SearchFixture::new();
        fixture.write_codex_session_with_tooling("codex-state-session");
        let home = PathBuf::from(&fixture.codex_sessions_path)
            .parent()
            .expect("codex home")
            .to_path_buf();
        let state_db = home.join("state_5.sqlite");
        let connection = rusqlite::Connection::open(&state_db).expect("open codex state db");
        connection
            .execute_batch(
                "CREATE TABLE threads (
                    id TEXT PRIMARY KEY,
                    rollout_path TEXT,
                    cwd TEXT,
                    title TEXT,
                    name TEXT,
                    tokens_used INTEGER,
                    archived INTEGER,
                    model TEXT,
                    created_at_ms INTEGER,
                    updated_at_ms INTEGER
                 );
                 INSERT INTO threads VALUES (
                    'codex-state-session', NULL, '/work', 'Initial state title',
                    'Initial state title', 321, 1, 'state-model', 1000, 2000
                 );",
            )
            .expect("seed codex state db");
        drop(connection);

        rebuild_index().expect("initial rebuild");
        let sessions = list_indexed_sessions(10, Some("codex")).expect("codex sessions");
        let session = sessions
            .iter()
            .find(|session| session.session_id == "codex-state-session")
            .expect("indexed codex session");
        assert_eq!(session.title.as_deref(), Some("Initial state title"));
        assert_eq!(session.tokens_used, Some(321));
        assert!(session.archived);
        let initial_messages =
            get_indexed_session_messages("codex", &session.source_path).expect("initial messages");
        assert_eq!(initial_messages.len(), 4);

        std::thread::sleep(std::time::Duration::from_millis(10));
        let connection = rusqlite::Connection::open(&state_db).expect("reopen codex state db");
        connection
            .execute(
                "UPDATE threads SET name = 'Updated state title', tokens_used = 999, archived = 0 WHERE id = 'codex-state-session'",
                [],
            )
            .expect("update codex state db");
        drop(connection);

        assert!(has_index_changes().expect("state db manifest").changed);
        let refreshed = refresh_index().expect("metadata-only refresh");
        assert_eq!(refreshed.updated_sessions, 1);
        assert_eq!(refreshed.added_sessions, 0);
        assert_eq!(refreshed.removed_sessions, 0);
        assert!(refreshed.changed_sessions.iter().any(
            |source| source.provider_id == "codex" && source.source_path == session.source_path
        ));

        let sessions = list_indexed_sessions(10, Some("codex")).expect("updated codex sessions");
        let session = sessions
            .iter()
            .find(|session| session.session_id == "codex-state-session")
            .expect("updated codex session");
        assert_eq!(session.title.as_deref(), Some("Updated state title"));
        assert_eq!(session.tokens_used, Some(999));
        assert!(!session.archived);
        let updated_messages =
            get_indexed_session_messages("codex", &session.source_path).expect("updated messages");
        assert_eq!(updated_messages.len(), initial_messages.len());
        assert_eq!(updated_messages[0].content, initial_messages[0].content);
    }

    #[test]
    fn opencode_part_change_updates_only_related_session_revision() {
        let _guard = env_lock()
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let fixture = SearchFixture::new();
        let storage = PathBuf::from(&fixture.opencode_root_path);
        let session_dir = storage.join("session/project");
        fs::create_dir_all(&session_dir).expect("create opencode session dir");
        let write_session = |id: &str, body: &str| {
            let message_dir = storage.join("message").join(id);
            let part_dir = storage.join("part").join(format!("{id}-m1"));
            fs::create_dir_all(&message_dir).expect("create message dir");
            fs::create_dir_all(&part_dir).expect("create part dir");
            fs::write(
                session_dir.join(format!("{id}.json")),
                json!({
                    "id": id,
                    "title": format!("Title {id}"),
                    "directory": "/work",
                    "time": {"created": 1000, "updated": 2000}
                })
                .to_string(),
            )
            .expect("write opencode session");
            fs::write(
                message_dir.join("m1.json"),
                json!({
                    "id": format!("{id}-m1"),
                    "role": "user",
                    "time": {"created": 1000}
                })
                .to_string(),
            )
            .expect("write opencode message");
            fs::write(
                part_dir.join("p1.json"),
                json!({"type": "text", "text": body}).to_string(),
            )
            .expect("write opencode part");
        };
        write_session("oc-one", "alpha body");
        write_session("oc-two", "bravo body");

        rebuild_index().expect("initial rebuild");
        let sessions =
            list_indexed_sessions(20, Some("opencode")).expect("indexed opencode sessions");
        assert_eq!(sessions.len(), 2);
        assert!(!has_index_changes().expect("unchanged parts").changed);

        std::thread::sleep(std::time::Duration::from_millis(10));
        fs::write(
            storage.join("part/oc-one-m1/p1.json"),
            json!({"type": "text", "text": "updated alpha body with more bytes"}).to_string(),
        )
        .expect("update opencode part");
        assert!(has_index_changes().expect("part manifest").changed);
        let refreshed = refresh_index().expect("refresh after part update");
        assert_eq!(refreshed.updated_sessions, 1);
        assert_eq!(refreshed.added_sessions, 0);

        let messages = get_indexed_session_messages(
            "opencode",
            &storage.join("message/oc-one").to_string_lossy(),
        )
        .expect("updated opencode messages");
        assert_eq!(messages[0].content, "updated alpha body with more bytes");
        let other = get_indexed_session_messages(
            "opencode",
            &storage.join("message/oc-two").to_string_lossy(),
        )
        .expect("other opencode messages");
        assert_eq!(other[0].content, "bravo body");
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
        assert_eq!(
            crate::paths::get_provider_base_dir("hermes").unwrap(),
            store
        );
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

        team.execute(
            "UPDATE messages SET content = 'phoenix' WHERE role = 'assistant'",
            [],
        )
        .unwrap();
        assert!(has_index_changes().unwrap().changed);
        assert_eq!(refresh_index().unwrap().updated_sessions, 1);
        assert_eq!(search("perseus").total_count, 0);
        assert_eq!(search("phoenix").hits[0].source_path, *source);
        assert!(!has_index_changes().unwrap().changed);
    }

    #[test]
    fn refresh_restores_inherited_messages_after_parent_removal() {
        let _guard = env_lock().lock().unwrap_or_else(|e| e.into_inner());
        let fixture = SearchFixture::new();
        let dir = PathBuf::from(&fixture.claude_project_path);
        let parent = "11111111-1111-4111-8111-111111111111";
        let child = "22222222-2222-4222-8222-222222222222";
        let row = |id: &str, uuid: &str| {
            json!({
                "type":"user", "uuid":uuid, "sessionId":id, "cwd":"/work",
                "timestamp":"2026-11-01T00:00:00Z", "message":{"role":"user","content":uuid}
            })
        };
        let original = dir.join(format!("{parent}.jsonl"));
        let branch = dir.join(format!("{child}.jsonl"));
        fs::write(&original, row(parent, "root").to_string()).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(20));
        fs::write(
            &branch,
            format!("{}\n{}", row(child, "root"), row(child, "own")),
        )
        .unwrap();
        let first = || {
            get_indexed_session_messages("claude", &branch.to_string_lossy())
                .unwrap()
                .remove(0)
                .content
        };
        rebuild_index().unwrap();
        assert_eq!(first(), "Inherited conversation history omitted");
        fs::remove_file(original).unwrap();
        refresh_index().unwrap();
        assert_eq!(first(), "root");
    }

    #[cfg(unix)]
    #[test]
    fn omp_partial_project_failure_refreshes_healthy_sessions_and_preserves_snapshot() {
        let _guard = env_lock().lock().unwrap_or_else(|e| e.into_inner());
        let _fixture = SearchFixture::new();
        let root = crate::paths::get_omp_sessions_dir();
        let project = root.join("broken");
        let offline = root.with_file_name("offline");
        let old = project.join("old.jsonl");
        let healthy = root.join("healthy/current.jsonl");
        fs::create_dir(&project).unwrap();
        fs::create_dir(healthy.parent().unwrap()).unwrap();
        fs::write(&old, r#"{"role":"user","content":"original"}"#).unwrap();
        rebuild_index().unwrap();

        fs::rename(&project, &offline).unwrap();
        std::os::unix::fs::symlink(&project, &project).unwrap();
        fs::write(&healthy, r#"{"role":"user","content":"new"}"#).unwrap();
        let providers = std::collections::HashSet::from(["omp".to_owned()]);
        let scan = crate::session_manager::scan_sessions_with_scope(
            Some(&providers),
            &Default::default(),
        );
        assert_eq!(scan.failed_providers, ["omp"]);
        assert_eq!(scan.sessions.len(), 1);
        assert_eq!(scan.sessions[0].session_id, "current");
        assert!(manifest::provider_manifest("omp").is_err());
        let result = refresh_index_for_provider("omp").unwrap();
        assert_eq!(result.error_sessions, 1);
        assert_eq!(result.added_sessions, 1);
        assert_eq!(result.updated_sessions, 0);
        for (path, expected) in [(&old, "original"), (&healthy, "new")] {
            assert_eq!(
                get_indexed_session_messages("omp", &path.to_string_lossy()).unwrap()[0].content,
                expected
            );
        }

        fs::remove_file(&project).unwrap();
        fs::rename(offline, project).unwrap();
        assert!(has_index_changes().unwrap().changed);
        assert_eq!(refresh_index_for_provider("omp").unwrap().error_sessions, 0);
        assert!(!has_index_changes().unwrap().changed);
    }

    #[test]
    fn missing_root_preserves_omp_until_deletion_is_confirmed() {
        let _guard = env_lock().lock().unwrap_or_else(|e| e.into_inner());
        let _fixture = SearchFixture::new();
        let root = crate::paths::get_omp_sessions_dir();
        let path = root.join("project/session.jsonl");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, r#"{"role":"user","content":"offline"}"#).unwrap();
        rebuild_index().unwrap();
        let offline = root.with_file_name("offline");
        fs::rename(&root, &offline).unwrap();
        let result = refresh_index().unwrap();
        assert_eq!(result.removed_sessions, 0);
        assert_eq!(result.error_sessions, 1);
        assert_eq!(
            get_indexed_session_messages("omp", &path.to_string_lossy()).unwrap()[0].content,
            "offline"
        );
        assert!(has_index_changes().unwrap().changed);
        fs::rename(offline, root).unwrap();
        fs::remove_file(&path).unwrap();
        assert_eq!(refresh_index().unwrap().removed_sessions, 0);
        assert_eq!(
            get_indexed_session_messages("omp", &path.to_string_lossy()).unwrap()[0].content,
            "offline"
        );
        assert!(delete_indexed_session("omp", &path.to_string_lossy()).unwrap());
    }

    #[test]
    fn gemini_refresh_skips_unstable_file_and_retries_parse_failure() {
        let _guard = env_lock().lock().unwrap_or_else(|e| e.into_inner());
        let _fixture = SearchFixture::new();
        let dir = crate::paths::get_gemini_tmp_dir().join("project/chats");
        fs::create_dir_all(&dir).unwrap();
        let write = |id: &str, text: &str| {
            fs::write(
                dir.join(format!("{id}.json")),
                json!({
                    "sessionId":id, "messages":[{"type":"user","content":text}]
                })
                .to_string(),
            )
            .unwrap();
        };
        let first = |id: &str| {
            get_indexed_session_messages(
                "gemini",
                &dir.join(format!("{id}.json")).to_string_lossy(),
            )
            .unwrap()
            .remove(0)
            .content
        };
        write("one", "before");
        write("two", "original");
        rebuild_index().unwrap();
        write("one", "after");
        write("two", "writing");
        let path = dir.join("two.json");
        let providers = ["gemini".to_owned()].into();
        let deferred = [("gemini".to_owned(), [path.clone()].into())].into();
        let result =
            refresh_index_with_progress_scoped(Some(&providers), &deferred, |_| {}).unwrap();
        assert_eq!(result.error_sessions, 0);
        assert_eq!(first("one"), "after");
        assert_eq!(first("two"), "original");
        assert!(has_index_changes().unwrap().changed);
        fs::write(path, "{").unwrap();
        let result = refresh_index().unwrap();
        assert_eq!(result.error_sessions, 1);
        assert_eq!(first("two"), "original");
        assert!(has_index_changes().unwrap().changed);
        write("two", "complete");
        refresh_index().unwrap();
        assert_eq!(first("two"), "complete");
        assert!(!has_index_changes().unwrap().changed);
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
                (
                    "ACLIV_ZCODE_DIR",
                    base.join(".zcode").to_string_lossy().as_ref(),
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
