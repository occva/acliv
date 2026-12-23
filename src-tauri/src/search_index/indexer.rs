use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::Path;
use std::time::UNIX_EPOCH;

use rusqlite::{params, Connection, OptionalExtension, Transaction};

use crate::session_manager::{self, SessionMeta};

use super::status;
use super::tokenizer;
use super::types::{RebuildSearchIndexResult, RefreshSearchIndexResult, SearchIndexChangeStatus};
use super::{SyncProgress, SyncProgressPhase};

pub fn rebuild_index(connection: &mut Connection) -> Result<RebuildSearchIndexResult, String> {
    let scan = session_manager::scan_sessions_with_status();
    if !scan.failed_providers.is_empty() {
        return Err(format!(
            "Cannot rebuild search index because provider scans failed: {}",
            scan.failed_providers.join(", ")
        ));
    }
    let sessions = scan.sessions;
    let mut error_sessions = 0_i64;

    let transaction = connection
        .transaction()
        .map_err(|e| format!("Failed to start search index transaction: {e}"))?;

    clear_existing_data(&transaction)?;
    let source_ids = seed_sources(&transaction)?;

    for session in &sessions {
        if let Err(err) = upsert_session_index(&transaction, &source_ids, session) {
            error_sessions += 1;
            let source_id = source_ids
                .get(session.provider_id.as_str())
                .copied()
                .unwrap_or_default();
            insert_sync_log(
                &transaction,
                source_id,
                session.source_path.as_deref().unwrap_or_default(),
                "error",
                Some(&err),
            )?;
        }
    }

    cleanup_empty_projects(&transaction)?;
    transaction
        .commit()
        .map_err(|e| format!("Failed to commit search index rebuild: {e}"))?;

    let snapshot = status::get_status(connection)?;
    Ok(RebuildSearchIndexResult {
        db_path: snapshot.db_path,
        sources_count: snapshot.sources_count,
        projects_count: snapshot.projects_count,
        indexed_sessions: snapshot.sessions_count,
        indexed_messages: snapshot.messages_count,
        error_sessions,
    })
}

pub fn refresh_index(connection: &mut Connection) -> Result<RefreshSearchIndexResult, String> {
    refresh_index_inner(connection, Option::<fn(SyncProgress)>::None)
}

pub fn has_index_changes(connection: &Connection) -> Result<SearchIndexChangeStatus, String> {
    let indexed_provider_mtimes = indexed_provider_mtimes(connection)?;
    let latest_provider_mtimes = latest_provider_source_mtimes()?;
    let indexed_source_mtime = indexed_provider_mtimes.values().copied().max();
    let latest_source_mtime = latest_provider_mtimes.values().copied().max();
    let changed = indexed_source_missing(connection)?
        || latest_provider_mtimes.iter().any(|(provider, latest)| {
            match indexed_provider_mtimes.get(provider) {
                Some(indexed) => latest > indexed,
                None => true,
            }
        });

    Ok(SearchIndexChangeStatus {
        changed,
        indexed_source_mtime,
        latest_source_mtime,
    })
}

#[allow(dead_code)]
pub fn refresh_index_with_progress<F>(
    connection: &mut Connection,
    on_progress: F,
) -> Result<RefreshSearchIndexResult, String>
where
    F: FnMut(SyncProgress),
{
    refresh_index_inner(connection, Some(on_progress))
}

fn refresh_index_inner<F>(
    connection: &mut Connection,
    mut on_progress: Option<F>,
) -> Result<RefreshSearchIndexResult, String>
where
    F: FnMut(SyncProgress),
{
    emit_progress(
        &mut on_progress,
        SyncProgress {
            phase: SyncProgressPhase::Scanning,
            count: 0,
            total: 0,
        },
    );
    let scan = session_manager::scan_sessions_with_status();
    let failed_providers = scan.failed_providers;
    let sessions = scan.sessions;
    let scanned_sessions = i64::try_from(sessions.len()).unwrap_or(i64::MAX);
    let mut added_sessions = 0_i64;
    let mut updated_sessions = 0_i64;
    let mut removed_sessions = 0_i64;
    let mut skipped_sessions = 0_i64;
    let mut error_sessions = i64::try_from(failed_providers.len()).unwrap_or(i64::MAX);

    let transaction = connection
        .transaction()
        .map_err(|e| format!("Failed to start refresh transaction: {e}"))?;
    let source_ids = seed_sources(&transaction)?;
    let existing = load_existing_sessions(&transaction)?;
    let failed_source_ids: HashSet<i64> = failed_providers
        .iter()
        .filter_map(|provider| source_ids.get(provider).copied())
        .collect();
    for provider in &failed_providers {
        if let Some(source_id) = source_ids.get(provider).copied() {
            insert_sync_log(
                &transaction,
                source_id,
                provider,
                "error",
                Some("Provider scan failed; existing index rows were preserved"),
            )?;
        }
    }
    let mut seen_keys = HashSet::with_capacity(sessions.len());
    emit_progress(
        &mut on_progress,
        SyncProgress {
            phase: SyncProgressPhase::Syncing,
            count: 0,
            total: scanned_sessions,
        },
    );

    for (index, session) in sessions.iter().enumerate() {
        let Some(source_path) = session
            .source_path
            .as_deref()
            .filter(|value| !value.trim().is_empty())
        else {
            error_sessions += 1;
            continue;
        };

        let Some(source_id) = source_ids.get(session.provider_id.as_str()).copied() else {
            error_sessions += 1;
            continue;
        };

        let key = SessionKey::new(source_id, source_path);
        seen_keys.insert(key.clone());
        let file_state = read_source_metadata(session);
        let project = resolve_project(session, source_path);

        match existing.get(&key) {
            Some(record) if record.matches(&file_state, session, &project) => {
                skipped_sessions += 1;
            }
            Some(_) => match upsert_session_index(&transaction, &source_ids, session) {
                Ok(()) => updated_sessions += 1,
                Err(err) => {
                    error_sessions += 1;
                    insert_sync_log(&transaction, source_id, source_path, "error", Some(&err))?;
                }
            },
            None => match upsert_session_index(&transaction, &source_ids, session) {
                Ok(()) => added_sessions += 1,
                Err(err) => {
                    error_sessions += 1;
                    insert_sync_log(&transaction, source_id, source_path, "error", Some(&err))?;
                }
            },
        }

        let next_count = i64::try_from(index + 1).unwrap_or(i64::MAX);
        if next_count == scanned_sessions || next_count % 25 == 0 {
            emit_progress(
                &mut on_progress,
                SyncProgress {
                    phase: SyncProgressPhase::Syncing,
                    count: next_count,
                    total: scanned_sessions,
                },
            );
        }
    }

    for (key, existing_record) in existing {
        if seen_keys.contains(&key) {
            continue;
        }
        if failed_source_ids.contains(&key.source_id) {
            continue;
        }

        delete_indexed_session_row(&transaction, existing_record.session_row_id)?;
        insert_sync_log(
            &transaction,
            key.source_id,
            &key.source_path,
            "deleted",
            Some("Removed from index because source file no longer exists"),
        )?;
        removed_sessions += 1;
    }

    cleanup_empty_projects(&transaction)?;
    transaction
        .commit()
        .map_err(|e| format!("Failed to commit refresh transaction: {e}"))?;

    let snapshot = status::get_status(connection)?;
    let result = RefreshSearchIndexResult {
        db_path: snapshot.db_path,
        scanned_sessions,
        added_sessions,
        updated_sessions,
        removed_sessions,
        skipped_sessions,
        error_sessions,
        indexed_sessions: snapshot.sessions_count,
        indexed_messages: snapshot.messages_count,
    };
    emit_progress(
        &mut on_progress,
        SyncProgress {
            phase: SyncProgressPhase::Done,
            count: scanned_sessions,
            total: scanned_sessions,
        },
    );
    Ok(result)
}

pub fn delete_indexed_session(
    connection: &mut Connection,
    provider_id: &str,
    source_path: &str,
) -> Result<bool, String> {
    let transaction = connection
        .transaction()
        .map_err(|e| format!("Failed to start delete-index transaction: {e}"))?;
    let source_ids = seed_sources(&transaction)?;
    let Some(source_id) = source_ids.get(provider_id).copied() else {
        return Ok(false);
    };

    let session_row_id = transaction
        .query_row(
            "SELECT id FROM sessions WHERE source_id = ? AND source_path = ?",
            params![source_id, source_path],
            |row| row.get::<_, i64>(0),
        )
        .optional()
        .map_err(|e| format!("Failed to look up indexed session for deletion: {e}"))?;

    let Some(session_row_id) = session_row_id else {
        transaction
            .commit()
            .map_err(|e| format!("Failed to finalize delete-index transaction: {e}"))?;
        return Ok(false);
    };

    delete_indexed_session_row(&transaction, session_row_id)?;
    cleanup_empty_projects(&transaction)?;
    insert_sync_log(
        &transaction,
        source_id,
        source_path,
        "deleted",
        Some("Deleted after provider-side session deletion"),
    )?;
    transaction
        .commit()
        .map_err(|e| format!("Failed to commit delete-index transaction: {e}"))?;
    Ok(true)
}

fn clear_existing_data(transaction: &Transaction<'_>) -> Result<(), String> {
    transaction
        .execute_batch(
            r#"
            DELETE FROM sync_log;
            DELETE FROM messages;
            DELETE FROM sessions;
            DELETE FROM projects;
            "#,
        )
        .map_err(|e| format!("Failed to clear previous search index data: {e}"))
}

fn seed_sources(transaction: &Transaction<'_>) -> Result<HashMap<String, i64>, String> {
    let mut source_ids = HashMap::new();

    for provider in crate::paths::provider_ids() {
        let base_path = crate::paths::get_provider_base_dir(provider)?;
        transaction
            .execute(
                r#"
                INSERT INTO sources (name, base_path)
                VALUES (?, ?)
                ON CONFLICT(name) DO UPDATE SET base_path = excluded.base_path
                "#,
                params![provider, base_path.to_string_lossy().to_string()],
            )
            .map_err(|e| format!("Failed to upsert source {provider}: {e}"))?;

        let source_id = transaction
            .query_row("SELECT id FROM sources WHERE name = ?", [provider], |row| {
                row.get(0)
            })
            .map_err(|e| format!("Failed to fetch source id for {provider}: {e}"))?;
        source_ids.insert(provider.to_string(), source_id);
    }

    Ok(source_ids)
}

fn upsert_session_index(
    transaction: &Transaction<'_>,
    source_ids: &HashMap<String, i64>,
    session: &SessionMeta,
) -> Result<(), String> {
    let source_id = source_ids
        .get(session.provider_id.as_str())
        .copied()
        .ok_or_else(|| format!("Missing source id for provider {}", session.provider_id))?;
    let source_path = session
        .source_path
        .as_deref()
        .filter(|value| !value.trim().is_empty())
        .ok_or_else(|| format!("Session {} has no source_path", session.session_id))?;

    let messages = session_manager::load_messages(&session.provider_id, source_path)
        .map_err(|e| format!("Failed to load session messages: {e}"))?;

    let project = resolve_project(session, source_path);
    let project_id = get_or_create_project(transaction, source_id, &project)?;
    let file_state = read_source_metadata(session);
    let message_count = i64::try_from(
        messages
            .iter()
            .filter(|message| !message.is_sidechain)
            .count(),
    )
    .unwrap_or(i64::MAX);
    let has_tool_use = messages
        .iter()
        .any(|message| !message.tool_names.is_empty() || message.role == "tool");

    let existing_session_id = transaction
        .query_row(
            "SELECT id FROM sessions WHERE source_id = ? AND source_path = ?",
            params![source_id, source_path],
            |row| row.get::<_, i64>(0),
        )
        .optional()
        .map_err(|e| {
            format!(
                "Failed to query existing indexed session {}: {e}",
                source_path
            )
        })?;

    let session_row_id = if let Some(existing_session_id) = existing_session_id {
        transaction
            .execute(
                r#"
                UPDATE sessions SET
                  project_id = ?,
                  provider_session_id = ?,
                  title = ?,
                  summary = ?,
                  cwd = ?,
                  model = ?,
                  created_at = ?,
                  last_active_at = ?,
                  message_count = ?,
                  has_tool_use = ?,
                  resume_command = ?,
                  raw_mtime = ?,
                  raw_size = ?,
                  indexed_at = datetime('now')
                WHERE id = ?
                "#,
                params![
                    project_id,
                    session.session_id,
                    session.title.as_deref(),
                    session.summary.as_deref(),
                    session.cwd.as_deref(),
                    session.model.as_deref(),
                    session.created_at,
                    session.last_active_at.or(session.created_at),
                    message_count,
                    has_tool_use,
                    session.resume_command.as_deref(),
                    file_state.raw_mtime,
                    file_state.raw_size,
                    existing_session_id,
                ],
            )
            .map_err(|e| format!("Failed to update session {}: {e}", session.session_id))?;
        transaction
            .execute(
                "DELETE FROM messages WHERE session_id = ?",
                params![existing_session_id],
            )
            .map_err(|e| {
                format!(
                    "Failed to clear old messages for {}: {e}",
                    session.session_id
                )
            })?;
        existing_session_id
    } else {
        transaction
            .execute(
                r#"
                INSERT INTO sessions (
                  project_id,
                  source_id,
                  provider_session_id,
                  source_path,
                  title,
                  summary,
                  cwd,
                  model,
                  created_at,
                  last_active_at,
                  message_count,
                  has_tool_use,
                  resume_command,
                  raw_mtime,
                  raw_size
                ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
                "#,
                params![
                    project_id,
                    source_id,
                    session.session_id,
                    source_path,
                    session.title.as_deref(),
                    session.summary.as_deref(),
                    session.cwd.as_deref(),
                    session.model.as_deref(),
                    session.created_at,
                    session.last_active_at.or(session.created_at),
                    message_count,
                    has_tool_use,
                    session.resume_command.as_deref(),
                    file_state.raw_mtime,
                    file_state.raw_size,
                ],
            )
            .map_err(|e| format!("Failed to insert session {}: {e}", session.session_id))?;
        transaction.last_insert_rowid()
    };

    let mut insert_message = transaction
        .prepare_cached(
            r#"
            INSERT INTO messages (
              session_id,
              source_id,
              msg_uuid,
              parent_uuid,
              role,
              kind,
              name,
              call_id,
              content_text,
              search_text,
              ts,
              is_sidechain,
              tool_names,
              model,
              is_error,
              truncated,
              seq
            )
            VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
            "#,
        )
        .map_err(|e| format!("Failed to prepare message insert statement: {e}"))?;

    for (index, message) in messages.iter().enumerate() {
        let search_text = tokenizer::normalize_search_text(message.searchable_text());
        let tool_names = serde_json::to_string(&message.tool_names).map_err(|e| {
            format!(
                "Failed to encode tool names for {}: {e}",
                session.session_id
            )
        })?;
        insert_message
            .execute(params![
                session_row_id,
                source_id,
                message.msg_uuid.as_deref(),
                message.parent_uuid.as_deref(),
                message.role.as_str(),
                message.kind.as_str(),
                message.name.as_deref(),
                message.call_id.as_deref(),
                message.content.as_str(),
                search_text,
                message.ts,
                message.is_sidechain,
                tool_names,
                message.model.as_deref(),
                message.is_error,
                message.truncated,
                i64::try_from(index).unwrap_or(i64::MAX),
            ])
            .map_err(|e| {
                format!(
                    "Failed to insert message for session {}: {e}",
                    session.session_id
                )
            })?;
    }

    if session.unknown_records > 0 {
        insert_sync_log(
            transaction,
            source_id,
            source_path,
            "warning",
            Some(&format!(
                "Ignored {} unknown or malformed source records",
                session.unknown_records
            )),
        )
    } else {
        insert_sync_log(transaction, source_id, source_path, "ok", None)
    }
}

fn insert_sync_log(
    transaction: &Transaction<'_>,
    source_id: i64,
    source_path: &str,
    status: &str,
    message: Option<&str>,
) -> Result<(), String> {
    transaction
        .execute(
            "INSERT INTO sync_log (source_id, source_path, status, message) VALUES (?, ?, ?, ?)",
            params![source_id, source_path, status, message],
        )
        .map_err(|e| format!("Failed to insert sync log for {source_path}: {e}"))?;
    Ok(())
}

fn get_or_create_project(
    transaction: &Transaction<'_>,
    source_id: i64,
    project: &ResolvedProject,
) -> Result<i64, String> {
    let existing = transaction
        .query_row(
            "SELECT id FROM projects WHERE source_id = ? AND slug = ?",
            params![source_id, project.slug],
            |row| row.get::<_, i64>(0),
        )
        .optional()
        .map_err(|e| format!("Failed to look up project {}: {e}", project.slug))?;

    if let Some(project_id) = existing {
        transaction
            .execute(
                "UPDATE projects SET display_path = ?, display_name = ?, last_synced = datetime('now') WHERE id = ?",
                params![project.display_path, project.display_name, project_id],
            )
            .map_err(|e| format!("Failed to update project {}: {e}", project.slug))?;
        return Ok(project_id);
    }

    transaction
        .execute(
            "INSERT INTO projects (source_id, slug, display_path, display_name, last_synced) VALUES (?, ?, ?, ?, datetime('now'))",
            params![
                source_id,
                project.slug,
                project.display_path,
                project.display_name
            ],
        )
        .map_err(|e| format!("Failed to insert project {}: {e}", project.slug))?;

    Ok(transaction.last_insert_rowid())
}

fn delete_indexed_session_row(
    transaction: &Transaction<'_>,
    session_row_id: i64,
) -> Result<(), String> {
    transaction
        .execute(
            "DELETE FROM messages WHERE session_id = ?",
            params![session_row_id],
        )
        .map_err(|e| {
            format!("Failed to delete indexed messages for session {session_row_id}: {e}")
        })?;
    transaction
        .execute("DELETE FROM sessions WHERE id = ?", params![session_row_id])
        .map_err(|e| format!("Failed to delete indexed session {session_row_id}: {e}"))?;
    Ok(())
}

fn cleanup_empty_projects(transaction: &Transaction<'_>) -> Result<(), String> {
    transaction
        .execute(
            "DELETE FROM projects WHERE id NOT IN (SELECT DISTINCT project_id FROM sessions)",
            [],
        )
        .map_err(|e| format!("Failed to cleanup empty projects: {e}"))?;
    Ok(())
}

fn load_existing_sessions(
    transaction: &Transaction<'_>,
) -> Result<HashMap<SessionKey, IndexedSessionRecord>, String> {
    let mut stmt = transaction
        .prepare(
            r#"
            SELECT
              s.source_id,
              s.source_path,
              s.id,
              s.raw_mtime,
              s.raw_size,
              s.provider_session_id,
              s.title,
              s.summary,
              s.cwd,
              s.model,
              s.created_at,
              s.last_active_at,
              s.resume_command,
              p.display_path,
              p.display_name
            FROM sessions s
            JOIN projects p ON p.id = s.project_id
            "#,
        )
        .map_err(|e| format!("Failed to prepare existing session query: {e}"))?;
    let rows = stmt
        .query_map([], |row| {
            Ok((
                SessionKey::new(row.get(0)?, row.get::<_, String>(1)?),
                IndexedSessionRecord {
                    session_row_id: row.get(2)?,
                    raw_mtime: row.get(3)?,
                    raw_size: row.get(4)?,
                    provider_session_id: row.get(5)?,
                    title: row.get(6)?,
                    summary: row.get(7)?,
                    cwd: row.get(8)?,
                    model: row.get(9)?,
                    created_at: row.get(10)?,
                    last_active_at: row.get(11)?,
                    resume_command: row.get(12)?,
                    project_display_path: row.get(13)?,
                    project_display_name: row.get(14)?,
                },
            ))
        })
        .map_err(|e| format!("Failed to query existing sessions: {e}"))?;

    let mut existing = HashMap::new();
    for row in rows {
        let (key, record) = row.map_err(|e| format!("Failed to read existing session row: {e}"))?;
        existing.insert(key, record);
    }
    Ok(existing)
}

fn read_source_metadata(session: &SessionMeta) -> FileState {
    if session.source_mtime.is_some() || session.source_size.is_some() {
        return FileState {
            raw_mtime: session.source_mtime,
            raw_size: session.source_size,
        };
    }

    let Some(source_path) = session.source_path.as_deref() else {
        return FileState::default();
    };
    let backing_path = source_path
        .rsplit_once('#')
        .map_or(source_path, |(path, _)| path);
    let metadata = match fs::metadata(backing_path) {
        Ok(metadata) => metadata,
        Err(_) => return FileState::default(),
    };

    if metadata.is_dir() {
        return read_directory_source_metadata(Path::new(backing_path));
    }

    let raw_mtime = metadata
        .modified()
        .ok()
        .and_then(|value| value.duration_since(UNIX_EPOCH).ok())
        .and_then(|duration| i64::try_from(duration.as_millis()).ok());
    let raw_size = i64::try_from(metadata.len()).ok();

    FileState {
        raw_mtime,
        raw_size,
    }
}

fn read_directory_source_metadata(path: &Path) -> FileState {
    let mut state = FileState::default();
    collect_directory_metadata(path, &mut state);
    state
}

fn collect_directory_metadata(path: &Path, state: &mut FileState) {
    let entries = match fs::read_dir(path) {
        Ok(entries) => entries,
        Err(_) => return,
    };

    for entry in entries.flatten() {
        let path = entry.path();
        let metadata = match fs::metadata(&path) {
            Ok(metadata) => metadata,
            Err(_) => continue,
        };

        if metadata.is_dir() {
            collect_directory_metadata(&path, state);
            continue;
        }

        if let Some(mtime) = metadata
            .modified()
            .ok()
            .and_then(|value| value.duration_since(UNIX_EPOCH).ok())
            .and_then(|duration| i64::try_from(duration.as_millis()).ok())
        {
            if state
                .raw_mtime
                .map(|current| mtime > current)
                .unwrap_or(true)
            {
                state.raw_mtime = Some(mtime);
            }
        }

        if let Ok(size) = i64::try_from(metadata.len()) {
            state.raw_size = Some(state.raw_size.unwrap_or(0).saturating_add(size));
        }
    }
}

fn indexed_provider_mtimes(connection: &Connection) -> Result<HashMap<String, i64>, String> {
    let mut stmt = connection
        .prepare(
            r#"
            SELECT src.name, MAX(s.raw_mtime)
            FROM sessions s
            JOIN sources src ON src.id = s.source_id
            GROUP BY src.name
            "#,
        )
        .map_err(|e| format!("Failed to prepare indexed provider mtime query: {e}"))?;

    let rows = stmt
        .query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, Option<i64>>(1)?))
        })
        .map_err(|e| format!("Failed to query indexed provider mtimes: {e}"))?;

    let mut mtimes = HashMap::new();
    for row in rows {
        let (provider, mtime) =
            row.map_err(|e| format!("Failed to read indexed provider mtime: {e}"))?;
        if let Some(mtime) = mtime {
            mtimes.insert(provider, mtime);
        }
    }
    Ok(mtimes)
}

fn indexed_source_missing(connection: &Connection) -> Result<bool, String> {
    let mut stmt = connection
        .prepare("SELECT source_path FROM sessions")
        .map_err(|e| format!("Failed to prepare indexed source path query: {e}"))?;
    let rows = stmt
        .query_map([], |row| row.get::<_, String>(0))
        .map_err(|e| format!("Failed to query indexed source paths: {e}"))?;

    for row in rows {
        let source_path = row.map_err(|e| format!("Failed to read indexed source path: {e}"))?;
        let backing_path = source_path
            .rsplit_once('#')
            .map_or(source_path.as_str(), |(path, _)| path);
        if !Path::new(backing_path).exists() {
            return Ok(true);
        }
    }

    Ok(false)
}

fn latest_provider_source_mtimes() -> Result<HashMap<String, i64>, String> {
    let mut latest = HashMap::new();
    for provider in crate::paths::provider_ids() {
        let root = crate::paths::get_provider_base_dir(provider)?;
        if provider == "hermes" {
            // A Hermes home also contains credentials, skills and caches. Only inspect session stores.
            let databases = session_manager::providers::hermes::database_paths(&root)?;
            if let Some(mtime) = databases
                .iter()
                .filter_map(|path| session_manager::providers::utils::sqlite_source_state(path).0)
                .max()
            {
                latest.insert(provider.to_string(), mtime);
            }
            continue;
        }
        let mut roots = vec![root.clone()];
        if provider == "codex"
            && root.file_name().and_then(|value| value.to_str()) == Some("sessions")
        {
            if let Some(home) = root.parent() {
                roots.push(home.join("archived_sessions"));
            }
        }
        let mut provider_latest = None;
        for candidate in roots {
            collect_latest_source_mtime(provider, &candidate, &candidate, &mut provider_latest);
        }
        if let Some(mtime) = provider_latest {
            latest.insert(provider.to_string(), mtime);
        }
    }
    Ok(latest)
}

fn collect_latest_source_mtime(provider: &str, root: &Path, path: &Path, latest: &mut Option<i64>) {
    if !path.exists() {
        return;
    }
    if path.is_file() {
        if is_source_candidate(provider, root, path) {
            if let Some(mtime) = file_mtime_ms(path) {
                if latest.map(|current| mtime > current).unwrap_or(true) {
                    *latest = Some(mtime);
                }
            }
        }
        return;
    }

    let entries = match fs::read_dir(path) {
        Ok(entries) => entries,
        Err(_) => return,
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_latest_source_mtime(provider, root, &path, latest);
            continue;
        }
        if !is_source_candidate(provider, root, &path) {
            continue;
        }
        let Some(mtime) = file_mtime_ms(&path) else {
            continue;
        };
        if latest.map(|current| mtime > current).unwrap_or(true) {
            *latest = Some(mtime);
        }
    }
}

fn is_source_candidate(provider: &str, root: &Path, path: &Path) -> bool {
    let extension = path.extension().and_then(|ext| ext.to_str());
    let name = path
        .file_name()
        .and_then(|value| value.to_str())
        .unwrap_or_default();
    match provider {
        "codex" => name.ends_with(".jsonl") || name.ends_with(".jsonl.zst"),
        "gemini" => {
            matches!(extension, Some("json" | "jsonl")) && path_components_contain(path, "chats")
        }
        "opencode" => {
            matches!(
                name,
                "opencode.db" | "opencode.db-wal" | "opencode-next.db" | "opencode-next.db-wal"
            ) || (extension == Some("json")
                && (path_under(root, path, "session") || path_under(root, path, "message")))
        }
        "openclaw" => {
            matches!(name, "openclaw-agent.sqlite" | "openclaw-agent.sqlite-wal")
                || extension == Some("jsonl")
        }
        "dsh" => name.ends_with(".jsonl") || name.ends_with(".jsonl.zstd"),
        _ => extension == Some("jsonl"),
    }
}

fn path_under(root: &Path, path: &Path, child: &str) -> bool {
    path.strip_prefix(root)
        .ok()
        .and_then(|relative| relative.components().next())
        .map(|component| component.as_os_str() == child)
        .unwrap_or(false)
}

fn path_components_contain(path: &Path, segment: &str) -> bool {
    path.components()
        .any(|component| component.as_os_str() == segment)
}

fn file_mtime_ms(path: &Path) -> Option<i64> {
    fs::metadata(path)
        .ok()?
        .modified()
        .ok()?
        .duration_since(UNIX_EPOCH)
        .ok()
        .and_then(|duration| i64::try_from(duration.as_millis()).ok())
}

fn resolve_project(session: &SessionMeta, source_path: &str) -> ResolvedProject {
    let display_path = session
        .project_dir
        .as_deref()
        .filter(|value| !value.trim().is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| provider_bucket(session.provider_id.as_str()).to_string());

    let display_name = path_basename(&display_path)
        .or_else(|| {
            Path::new(source_path)
                .parent()
                .and_then(|path| path.file_name())
                .and_then(|value| value.to_str())
                .map(|value| value.to_string())
        })
        .unwrap_or_else(|| provider_bucket(session.provider_id.as_str()).to_string());

    let slug_base = if session
        .project_dir
        .as_deref()
        .map(|value| !value.trim().is_empty())
        .unwrap_or(false)
    {
        display_path.clone()
    } else {
        format!("{}-{display_name}", session.provider_id)
    };

    ResolvedProject {
        slug: slugify(&slug_base),
        display_path,
        display_name,
    }
}

fn provider_bucket(provider_id: &str) -> &'static str {
    match provider_id {
        "claude" => "Claude Code Sessions",
        "codex" => "Codex Sessions",
        "gemini" => "Gemini CLI Sessions",
        "openclaw" => "OpenClaw Sessions",
        "opencode" => "OpenCode Sessions",
        "pi" => "Pi Sessions",
        "omp" => "omp Sessions",
        "dsh" => "DeepSeek Harness Sessions",
        "hermes" => "Hermes Agent Sessions",
        _ => "Unknown Sessions",
    }
}

fn path_basename(value: &str) -> Option<String> {
    let trimmed = value.trim().trim_end_matches(['/', '\\']);
    if trimmed.is_empty() {
        return None;
    }

    trimmed
        .split(['/', '\\'])
        .next_back()
        .filter(|segment| !segment.is_empty())
        .map(|segment| segment.to_string())
}

fn slugify(input: &str) -> String {
    let mut slug = String::with_capacity(input.len());
    let mut prev_dash = false;

    for ch in input.chars() {
        let lower = ch.to_ascii_lowercase();
        if lower.is_ascii_alphanumeric() {
            slug.push(lower);
            prev_dash = false;
        } else if !prev_dash {
            slug.push('-');
            prev_dash = true;
        }
    }

    let slug = slug.trim_matches('-').to_string();
    if slug.is_empty() {
        "default".to_string()
    } else {
        slug
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct SessionKey {
    source_id: i64,
    source_path: String,
}

impl SessionKey {
    fn new(source_id: i64, source_path: impl Into<String>) -> Self {
        Self {
            source_id,
            source_path: source_path.into(),
        }
    }
}

#[derive(Debug, Clone, Default)]
struct FileState {
    raw_mtime: Option<i64>,
    raw_size: Option<i64>,
}

#[derive(Debug, Clone)]
struct IndexedSessionRecord {
    session_row_id: i64,
    raw_mtime: Option<i64>,
    raw_size: Option<i64>,
    provider_session_id: String,
    title: Option<String>,
    summary: Option<String>,
    cwd: Option<String>,
    model: Option<String>,
    created_at: Option<i64>,
    last_active_at: Option<i64>,
    resume_command: Option<String>,
    project_display_path: String,
    project_display_name: String,
}

impl IndexedSessionRecord {
    fn matches(
        &self,
        file_state: &FileState,
        session: &SessionMeta,
        project: &ResolvedProject,
    ) -> bool {
        self.raw_mtime == file_state.raw_mtime
            && self.raw_size == file_state.raw_size
            && self.provider_session_id == session.session_id
            && self.title == session.title
            && self.summary == session.summary
            && self.cwd == session.cwd
            && self.model == session.model
            && self.created_at == session.created_at
            && self.last_active_at == session.last_active_at.or(session.created_at)
            && self.resume_command == session.resume_command
            && self.project_display_path == project.display_path
            && self.project_display_name == project.display_name
    }
}

fn emit_progress<F>(on_progress: &mut Option<F>, progress: SyncProgress)
where
    F: FnMut(SyncProgress),
{
    if let Some(callback) = on_progress.as_mut() {
        callback(progress);
    }
}

struct ResolvedProject {
    slug: String,
    display_path: String,
    display_name: String,
}

#[cfg(test)]
mod source_candidate_tests {
    use std::path::Path;

    use super::is_source_candidate;

    #[test]
    fn sqlite_wal_files_are_source_candidates() {
        let root = Path::new("/data");
        assert!(is_source_candidate(
            "opencode",
            root,
            Path::new("/data/opencode.db-wal")
        ));
        assert!(is_source_candidate(
            "opencode",
            root,
            Path::new("/data/opencode-next.db-wal")
        ));
        assert!(is_source_candidate(
            "openclaw",
            root,
            Path::new("/data/openclaw-agent.sqlite-wal")
        ));
    }
}
