use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::Path;
use std::time::UNIX_EPOCH;

use rusqlite::{params, Connection, OptionalExtension, Transaction};

use crate::session_manager::{self, DeferredPaths, SessionMeta};

use super::manifest;
use super::status;
use super::tokenizer;
use super::types::{
    IndexedSourceRef, RebuildSearchIndexResult, RefreshSearchIndexResult, SearchIndexChangeStatus,
};
use super::{SyncProgress, SyncProgressPhase};

pub fn rebuild_index(connection: &mut Connection) -> Result<RebuildSearchIndexResult, String> {
    let (manifest_snapshot, manifest_failures) = collect_manifest_snapshot(connection, None)?;
    if !manifest_failures.is_empty() {
        let mut failed: Vec<String> = manifest_failures.into_iter().collect();
        failed.sort();
        return Err(format!(
            "Cannot rebuild search index because provider manifests could not be read: {}",
            failed.join(", ")
        ));
    }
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

    write_source_manifests(&transaction, &manifest_snapshot)?;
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
    refresh_index_scoped(connection, None)
}

pub(crate) fn refresh_index_scoped(
    connection: &mut Connection,
    providers: Option<&HashSet<String>>,
) -> Result<RefreshSearchIndexResult, String> {
    refresh_index_inner(
        connection,
        providers,
        &DeferredPaths::new(),
        Option::<fn(SyncProgress)>::None,
    )
}

pub fn has_index_changes(connection: &Connection) -> Result<SearchIndexChangeStatus, String> {
    let indexed = match load_source_manifests(connection) {
        Ok(manifests) => manifests,
        Err(err) => {
            eprintln!("[WARN] Failed to load source manifests: {err}");
            return Ok(SearchIndexChangeStatus {
                changed: true,
                indexed_source_mtime: None,
                latest_source_mtime: None,
            });
        }
    };
    let mut changed = indexed.is_empty();
    for provider in crate::paths::provider_ids() {
        if changed {
            break;
        }
        match manifest::provider_manifest(provider) {
            Ok(current) => {
                if indexed.get(provider).map(String::as_str) != Some(current.as_str()) {
                    changed = true;
                }
            }
            Err(err) => {
                eprintln!("[WARN] Failed to inspect provider manifest for {provider}: {err}");
                changed = true;
            }
        }
    }
    Ok(SearchIndexChangeStatus {
        changed,
        indexed_source_mtime: None,
        latest_source_mtime: None,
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
    refresh_index_inner(connection, None, &DeferredPaths::new(), Some(on_progress))
}

#[allow(dead_code)]
pub fn refresh_index_with_progress_scoped<F>(
    connection: &mut Connection,
    providers: Option<&HashSet<String>>,
    deferred: &DeferredPaths,
    on_progress: F,
) -> Result<RefreshSearchIndexResult, String>
where
    F: FnMut(SyncProgress),
{
    refresh_index_inner(connection, providers, deferred, Some(on_progress))
}

fn refresh_index_inner<F>(
    connection: &mut Connection,
    providers: Option<&HashSet<String>>,
    deferred: &DeferredPaths,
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
    let (manifest_snapshot, manifest_failures) = collect_manifest_snapshot(connection, providers)?;
    let scan_providers: HashSet<String> = providers
        .map(|set| set.clone())
        .unwrap_or_else(|| crate::paths::provider_ids().map(str::to_string).collect());
    let effective_providers: HashSet<String> = scan_providers
        .difference(&manifest_failures)
        .cloned()
        .collect();
    let scope =
        (providers.is_some() || !manifest_failures.is_empty()).then_some(&effective_providers);
    let scan = session_manager::scan_sessions_with_scope(scope, deferred);
    let mut failed_providers = scan.failed_providers;
    failed_providers.extend(manifest_failures.iter().cloned());
    failed_providers.sort();
    failed_providers.dedup();
    let sessions = scan.sessions;
    let scanned_sessions = i64::try_from(sessions.len()).unwrap_or(i64::MAX);
    let mut added_sessions = 0_i64;
    let mut updated_sessions = 0_i64;
    let mut removed_sessions = 0_i64;
    let mut skipped_sessions = 0_i64;
    let mut error_sessions = i64::try_from(failed_providers.len()).unwrap_or(i64::MAX);
    let mut changed_sessions = Vec::new();
    let mut session_error_providers = HashSet::new();

    let transaction = connection
        .transaction()
        .map_err(|e| format!("Failed to start refresh transaction: {e}"))?;
    let source_ids = seed_sources(&transaction)?;
    let existing = load_existing_sessions(&transaction)?;
    let failed_source_ids: HashSet<i64> = failed_providers
        .iter()
        .filter_map(|provider| source_ids.get(provider).copied())
        .collect();
    let scanned_source_ids: HashSet<i64> = effective_providers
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
            Some(record)
                if record.metadata_matches(session, &project)
                    && record.content_matches(&file_state, session) =>
            {
                skipped_sessions += 1;
            }
            Some(record) if record.content_matches(&file_state, session) => {
                match update_session_metadata(&transaction, &source_ids, record, session) {
                    Ok(()) => {
                        updated_sessions += 1;
                        changed_sessions.push(IndexedSourceRef {
                            provider_id: session.provider_id.clone(),
                            source_path: source_path.to_string(),
                        });
                    }
                    Err(err) => {
                        error_sessions += 1;
                        session_error_providers.insert(session.provider_id.clone());
                        insert_sync_log(&transaction, source_id, source_path, "error", Some(&err))?;
                    }
                }
            }
            Some(_) => match upsert_session_index(&transaction, &source_ids, session) {
                Ok(()) => {
                    updated_sessions += 1;
                    changed_sessions.push(IndexedSourceRef {
                        provider_id: session.provider_id.clone(),
                        source_path: source_path.to_string(),
                    });
                }
                Err(err) => {
                    error_sessions += 1;
                    session_error_providers.insert(session.provider_id.clone());
                    insert_sync_log(&transaction, source_id, source_path, "error", Some(&err))?;
                }
            },
            None => match upsert_session_index(&transaction, &source_ids, session) {
                Ok(()) => {
                    added_sessions += 1;
                    changed_sessions.push(IndexedSourceRef {
                        provider_id: session.provider_id.clone(),
                        source_path: source_path.to_string(),
                    });
                }
                Err(err) => {
                    error_sessions += 1;
                    session_error_providers.insert(session.provider_id.clone());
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
        if failed_source_ids.contains(&key.source_id)
            || !scanned_source_ids.contains(&key.source_id)
        {
            continue;
        }

        let provider = provider_name(&source_ids, key.source_id).unwrap_or_default();
        if deferred.contains_key(provider) {
            continue;
        }
        // A file that still exists may have failed to parse. A different copy
        // selected for the same native session is a legitimate replacement.
        if matches!(
            provider,
            "claude" | "codex" | "dsh" | "pi" | "omp" | "gemini"
        ) && !matches!(Path::new(&key.source_path).try_exists(), Ok(false))
            && !sessions.iter().any(|session| {
                session.provider_id == provider
                    && session.session_id == existing_record.provider_session_id
            })
        {
            error_sessions += 1;
            session_error_providers.insert(provider.to_owned());
            insert_sync_log(
                &transaction,
                key.source_id,
                &key.source_path,
                "error",
                Some("Source could not be scanned, keeping the previous index entry"),
            )?;
            continue;
        }
        delete_indexed_session_row(&transaction, existing_record.session_row_id)?;
        changed_sessions.push(IndexedSourceRef {
            provider_id: provider.to_string(),
            source_path: key.source_path.clone(),
        });
        insert_sync_log(
            &transaction,
            key.source_id,
            &key.source_path,
            "deleted",
            Some("Removed from index because source file no longer exists"),
        )?;
        removed_sessions += 1;
    }

    let manifests_to_write: HashMap<String, String> = manifest_snapshot
        .into_iter()
        .filter(|(provider, _)| {
            !deferred.contains_key(provider)
                && !failed_providers.contains(provider)
                && !session_error_providers.contains(provider)
        })
        .collect();
    write_source_manifests(&transaction, &manifests_to_write)?;
    cleanup_empty_projects(&transaction)?;
    transaction
        .commit()
        .map_err(|e| format!("Failed to commit refresh transaction: {e}"))?;

    changed_sessions.sort_by(|a, b| {
        a.provider_id
            .cmp(&b.provider_id)
            .then_with(|| a.source_path.cmp(&b.source_path))
    });
    changed_sessions.dedup();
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
        changed_sessions,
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
            DELETE FROM source_manifests;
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

    let content = session_manager::load_session_content(&session.provider_id, source_path)
        .map_err(|e| format!("Failed to load session messages: {e}"))?;
    let messages = &content.messages;
    let tokens_used = content
        .stats
        .as_ref()
        .map(|stats| stats.tokens_used)
        .unwrap_or(session.tokens_used);
    let model = content
        .stats
        .as_ref()
        .and_then(|stats| stats.model.as_deref())
        .or(session.model.as_deref());
    let unknown_records = content
        .stats
        .as_ref()
        .map(|stats| stats.unknown_records)
        .unwrap_or(session.unknown_records);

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
                  archived = ?,
                  tokens_used = ?,
                  source_revision = ?,
                  indexed_at = datetime('now')
                WHERE id = ?
                "#,
                params![
                    project_id,
                    session.session_id,
                    session.title.as_deref(),
                    session.summary.as_deref(),
                    session.cwd.as_deref(),
                    model,
                    session.created_at,
                    session.last_active_at.or(session.created_at),
                    message_count,
                    has_tool_use,
                    session.resume_command.as_deref(),
                    file_state.raw_mtime,
                    file_state.raw_size,
                    session.archived,
                    tokens_used,
                    session.source_revision.as_deref(),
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
                  raw_size,
                  archived,
                  tokens_used,
                  source_revision
                ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
                "#,
                params![
                    project_id,
                    source_id,
                    session.session_id,
                    source_path,
                    session.title.as_deref(),
                    session.summary.as_deref(),
                    session.cwd.as_deref(),
                    model,
                    session.created_at,
                    session.last_active_at.or(session.created_at),
                    message_count,
                    has_tool_use,
                    session.resume_command.as_deref(),
                    file_state.raw_mtime,
                    file_state.raw_size,
                    session.archived,
                    tokens_used,
                    session.source_revision.as_deref(),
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

    if unknown_records > 0 {
        insert_sync_log(
            transaction,
            source_id,
            source_path,
            "warning",
            Some(&format!(
                "Ignored {unknown_records} unknown or malformed source records"
            )),
        )
    } else {
        insert_sync_log(transaction, source_id, source_path, "ok", None)
    }
}

fn update_session_metadata(
    transaction: &Transaction<'_>,
    source_ids: &HashMap<String, i64>,
    record: &IndexedSessionRecord,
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
    let project = resolve_project(session, source_path);
    let project_id = get_or_create_project(transaction, source_id, &project)?;
    let file_state = read_source_metadata(session);
    let tokens_used = if session.scan_stats {
        session.tokens_used
    } else {
        record.tokens_used
    };
    let model = if session.scan_stats {
        session.model.as_deref()
    } else {
        record.model.as_deref()
    };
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
              resume_command = ?,
              raw_mtime = ?,
              raw_size = ?,
              archived = ?,
              tokens_used = ?,
              source_revision = ?,
              indexed_at = datetime('now')
            WHERE id = ?
            "#,
            params![
                project_id,
                session.session_id,
                session.title.as_deref(),
                session.summary.as_deref(),
                session.cwd.as_deref(),
                model,
                session.created_at,
                session.last_active_at.or(session.created_at),
                session.resume_command.as_deref(),
                file_state.raw_mtime,
                file_state.raw_size,
                session.archived,
                tokens_used,
                session.source_revision.as_deref(),
                record.session_row_id,
            ],
        )
        .map_err(|e| format!("Failed to update metadata for {}: {e}", session.session_id))?;
    Ok(())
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
              p.display_name,
              s.archived,
              s.tokens_used,
              s.source_revision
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
                    archived: row.get::<_, Option<bool>>(15)?.unwrap_or(false),
                    tokens_used: row.get(16)?,
                    source_revision: row.get(17)?,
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

fn collect_manifest_snapshot(
    connection: &Connection,
    providers: Option<&HashSet<String>>,
) -> Result<(HashMap<String, String>, HashSet<String>), String> {
    let selected: Vec<&str> = match providers {
        Some(set) => crate::paths::provider_ids()
            .filter(|provider| set.contains(*provider))
            .collect(),
        None => crate::paths::provider_ids().collect(),
    };
    let mut manifests = HashMap::new();
    let mut failed = HashSet::new();
    for provider in selected {
        // Missing roots are normal for providers that have never been used.
        // Once indexed, an unavailable root cannot confirm any deletions.
        let root = crate::paths::get_provider_base_dir(provider)?;
        if !root.exists()
            && connection
                .query_row(
                    "SELECT EXISTS(SELECT 1 FROM sessions s JOIN sources p ON p.id = s.source_id
                 WHERE p.name = ?1 AND (?1 != 'codex' OR instr(s.source_path, ?2) = 1))",
                    params![provider, root.to_string_lossy()],
                    |row| row.get::<_, bool>(0),
                )
                .map_err(|e| format!("Failed to check existing {provider} sessions: {e}"))?
        {
            failed.insert(provider.to_owned());
            continue;
        }
        match manifest::provider_manifest(provider) {
            Ok(fingerprint) => {
                manifests.insert(provider.to_string(), fingerprint);
            }
            Err(err) => {
                eprintln!("[WARN] Failed to inspect provider manifest for {provider}: {err}");
                failed.insert(provider.to_string());
            }
        }
    }
    Ok((manifests, failed))
}

fn write_source_manifests(
    transaction: &Transaction<'_>,
    manifests: &HashMap<String, String>,
) -> Result<(), String> {
    for (provider, fingerprint) in manifests {
        transaction
            .execute(
                r#"
                INSERT INTO source_manifests (provider_id, fingerprint, updated_at)
                VALUES (?, ?, datetime('now'))
                ON CONFLICT(provider_id) DO UPDATE SET
                  fingerprint = excluded.fingerprint,
                  updated_at = excluded.updated_at
                "#,
                params![provider, fingerprint],
            )
            .map_err(|e| format!("Failed to store manifest for {provider}: {e}"))?;
    }
    Ok(())
}

fn load_source_manifests(connection: &Connection) -> Result<HashMap<String, String>, String> {
    let mut stmt = connection
        .prepare("SELECT provider_id, fingerprint FROM source_manifests")
        .map_err(|e| format!("Failed to prepare source manifest query: {e}"))?;
    let rows = stmt
        .query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })
        .map_err(|e| format!("Failed to query source manifests: {e}"))?;
    let mut manifests = HashMap::new();
    for row in rows {
        let (provider, fingerprint) =
            row.map_err(|e| format!("Failed to read source manifest: {e}"))?;
        manifests.insert(provider, fingerprint);
    }
    Ok(manifests)
}

fn provider_name(source_ids: &HashMap<String, i64>, source_id: i64) -> Option<&str> {
    source_ids
        .iter()
        .find_map(|(name, id)| (*id == source_id).then_some(name.as_str()))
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
    archived: bool,
    tokens_used: Option<i64>,
    source_revision: Option<String>,
}

impl IndexedSessionRecord {
    fn metadata_matches(&self, session: &SessionMeta, project: &ResolvedProject) -> bool {
        self.provider_session_id == session.session_id
            && self.title == session.title
            && self.summary == session.summary
            && self.cwd == session.cwd
            && (!session.scan_stats || self.model == session.model)
            && self.created_at == session.created_at
            && self.last_active_at == session.last_active_at.or(session.created_at)
            && self.resume_command == session.resume_command
            && self.project_display_path == project.display_path
            && self.project_display_name == project.display_name
            && self.archived == session.archived
            && (!session.scan_stats || self.tokens_used == session.tokens_used)
    }

    fn content_matches(&self, file_state: &FileState, session: &SessionMeta) -> bool {
        if let Some(revision) = session.source_revision.as_deref() {
            self.source_revision.as_deref() == Some(revision)
        } else {
            self.raw_mtime == file_state.raw_mtime
                && self.raw_size == file_state.raw_size
                && self.source_revision.is_none()
        }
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
