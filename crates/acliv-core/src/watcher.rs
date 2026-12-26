use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{mpsc, Arc, RwLock};
use std::thread;
use std::time::{Duration, Instant, UNIX_EPOCH};

use notify::{
    event::{CreateKind, ModifyKind, RemoveKind},
    EventKind, RecommendedWatcher, RecursiveMode, Watcher,
};
use serde::Serialize;

use crate::search_index;
use crate::search_index::manifest::{self, WatchTarget};
use crate::search_index::types::IndexedSourceRef;

pub const SEARCH_INDEX_SYNC_EVENT: &str = "search-index-sync";
pub type SyncEventCallback = Arc<dyn Fn(SearchIndexSyncEvent) + Send + Sync>;
const WATCH_BATCH_WINDOW: Duration = Duration::from_millis(800);
const STABILITY_POLL_INTERVAL: Duration = Duration::from_millis(250);
const STABILITY_MAX_WAIT: Duration = Duration::from_millis(1000);
const WATCH_REDISCOVER_INTERVAL: Duration = Duration::from_secs(5);

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchIndexSyncEvent {
    pub phase: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub count: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub total: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub indexed_sessions: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub indexed_messages: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub added_sessions: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub updated_sessions: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub removed_sessions: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub skipped_sessions: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error_sessions: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub changed_sources: Option<Vec<IndexedSourceRef>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub status: Option<search_index::SearchIndexStatus>,
}

impl SearchIndexSyncEvent {
    fn refreshing(message: impl Into<String>) -> Self {
        Self {
            phase: "refreshing".to_string(),
            message: Some(message.into()),
            count: None,
            total: None,
            indexed_sessions: None,
            indexed_messages: None,
            added_sessions: None,
            updated_sessions: None,
            removed_sessions: None,
            skipped_sessions: None,
            error_sessions: None,
            changed_sources: None,
            status: None,
        }
    }

    fn progress(phase: &str, count: i64, total: i64, message: impl Into<String>) -> Self {
        Self {
            phase: phase.to_string(),
            message: Some(message.into()),
            count: Some(count),
            total: Some(total),
            indexed_sessions: None,
            indexed_messages: None,
            added_sessions: None,
            updated_sessions: None,
            removed_sessions: None,
            skipped_sessions: None,
            error_sessions: None,
            changed_sources: None,
            status: None,
        }
    }

    fn updated(
        result: &search_index::RefreshSearchIndexResult,
        status: search_index::SearchIndexStatus,
    ) -> Self {
        Self {
            phase: "updated".to_string(),
            message: None,
            count: Some(result.scanned_sessions),
            total: Some(result.scanned_sessions),
            indexed_sessions: Some(result.indexed_sessions),
            indexed_messages: Some(result.indexed_messages),
            added_sessions: Some(result.added_sessions),
            updated_sessions: Some(result.updated_sessions),
            removed_sessions: Some(result.removed_sessions),
            skipped_sessions: Some(result.skipped_sessions),
            error_sessions: Some(result.error_sessions),
            changed_sources: Some(result.changed_sessions.clone()),
            status: Some(status),
        }
    }

    fn error(message: impl Into<String>) -> Self {
        Self {
            phase: "error".to_string(),
            message: Some(message.into()),
            count: None,
            total: None,
            indexed_sessions: None,
            indexed_messages: None,
            added_sessions: None,
            updated_sessions: None,
            removed_sessions: None,
            skipped_sessions: None,
            error_sessions: None,
            changed_sources: None,
            status: None,
        }
    }
}

pub fn start_search_index_watcher<F>(on_event: F) -> Result<(), String>
where
    F: Fn(SearchIndexSyncEvent) + Send + Sync + 'static,
{
    let targets = manifest::collect_watch_targets();
    if targets.is_empty() {
        log::info!("Search index watcher started without existing roots; will rediscover them");
    }

    let on_event: SyncEventCallback = Arc::new(on_event);
    let (tx, rx) = mpsc::channel::<WatchMessage>();
    let callback_on_event = Arc::clone(&on_event);
    let callback_tx = tx.clone();
    let shared_targets = Arc::new(RwLock::new(targets));
    let callback_targets = Arc::clone(&shared_targets);
    let mut watcher = RecommendedWatcher::new(
        move |result: notify::Result<notify::Event>| match result {
            Ok(event) => {
                if event.need_rescan() {
                    let _ = callback_tx.send(WatchMessage::Rescan);
                    return;
                }
                if !should_refresh(&event.kind) {
                    return;
                }
                let targets = callback_targets
                    .read()
                    .map(|guard| guard.clone())
                    .unwrap_or_default();
                let changes = extract_changed_sources(&targets, &event.paths);
                if changes.is_empty() {
                    if event.paths.is_empty() {
                        let _ = callback_tx.send(WatchMessage::Rescan);
                    }
                } else {
                    let _ = callback_tx.send(WatchMessage::Changes(changes));
                }
            }
            Err(err) => {
                log::error!("Search index watcher notify error: {err}");
                emit_event(
                    &callback_on_event,
                    SearchIndexSyncEvent::error(format!("Watcher error: {err}")),
                );
            }
        },
        notify::Config::default(),
    )
    .map_err(|e| format!("Failed to create search index watcher: {e}"))?;

    let mut watched = HashMap::<PathBuf, bool>::new();
    sync_watch_targets(&mut watcher, &mut watched, &shared_targets);
    // Registration completes before returning so a fingerprint check issued
    // after this call covers changes from the moment the watcher is live.
    drop(tx);
    thread::spawn(move || {
        if let Err(err) = watch_loop(on_event, watcher, watched, shared_targets, rx) {
            log::error!("Search index watcher stopped: {err}");
        }
    });

    Ok(())
}

fn watch_loop(
    on_event: SyncEventCallback,
    mut watcher: RecommendedWatcher,
    mut watched: HashMap<PathBuf, bool>,
    shared_targets: Arc<RwLock<Vec<WatchTarget>>>,
    rx: mpsc::Receiver<WatchMessage>,
) -> Result<(), String> {
    let mut carry_over: Vec<PendingWatchChange> = Vec::new();
    loop {
        sync_watch_targets(&mut watcher, &mut watched, &shared_targets);

        let (mut pending, mut rescan) = if carry_over.is_empty() {
            match rx.recv_timeout(WATCH_REDISCOVER_INTERVAL) {
                Ok(message) => apply_message(Vec::new(), false, message),
                Err(mpsc::RecvTimeoutError::Timeout) => continue,
                Err(mpsc::RecvTimeoutError::Disconnected) => return Ok(()),
            }
        } else {
            (std::mem::take(&mut carry_over), false)
        };

        let deadline = Instant::now() + WATCH_BATCH_WINDOW;
        loop {
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                break;
            }
            match rx.recv_timeout(remaining) {
                Ok(message) => {
                    let (next_pending, next_rescan) = apply_message(Vec::new(), rescan, message);
                    merge_changed_sources(&mut pending, next_pending);
                    rescan = next_rescan;
                }
                Err(mpsc::RecvTimeoutError::Timeout) => break,
                Err(mpsc::RecvTimeoutError::Disconnected) => return Ok(()),
            }
        }

        let (ready, deferred) = stabilize_pending_changes(pending);
        carry_over = deferred;
        if ready.is_empty() && !rescan {
            if !carry_over.is_empty() {
                thread::sleep(STABILITY_POLL_INTERVAL);
            }
            continue;
        }

        let mut providers: HashSet<String> = if rescan {
            crate::paths::provider_ids().map(str::to_owned).collect()
        } else {
            ready.into_iter().map(|change| change.provider_id).collect()
        };
        let mut deferred = crate::session_manager::DeferredPaths::new();
        for change in &carry_over {
            let path = &change.fs_path;
            match change.provider_id.as_str() {
                "codex" | "dsh" => {}
                "gemini" if path.file_name().is_some_and(|name| name != "projects.json") => {}
                _ => {
                    // Shared metadata can affect every session in this provider.
                    providers.remove(&change.provider_id);
                    continue;
                }
            }
            deferred
                .entry(change.provider_id.clone())
                .or_default()
                .insert(path.clone());
        }
        if providers.is_empty() {
            continue;
        }
        let scoped_ref = (!rescan || !carry_over.is_empty()).then_some(&providers);

        emit_event(
            &on_event,
            SearchIndexSyncEvent::refreshing("Detected session file changes"),
        );

        let result =
            search_index::refresh_index_with_progress_scoped(scoped_ref, &deferred, |progress| {
                let (phase, label) = match progress.phase {
                    search_index::SyncProgressPhase::Scanning => ("scanning", "Scanning sessions"),
                    search_index::SyncProgressPhase::Syncing => ("syncing", "Updating local index"),
                    search_index::SyncProgressPhase::Done => ("done", "Sync complete"),
                };
                emit_event(
                    &on_event,
                    SearchIndexSyncEvent::progress(phase, progress.count, progress.total, label),
                );
            });

        match result {
            Ok(result) => {
                let status = match search_index::get_index_status() {
                    Ok(status) => status,
                    Err(err) => {
                        log::error!(
                            "Failed to load search index status after watcher refresh: {err}"
                        );
                        let now = chrono::Local::now();
                        search_index::SearchIndexStatus {
                            db_path: crate::paths::get_search_db_path()
                                .to_string_lossy()
                                .to_string(),
                            ready: result.indexed_sessions > 0,
                            sources_count: 0,
                            projects_count: 0,
                            sessions_count: result.indexed_sessions,
                            messages_count: result.indexed_messages,
                            last_indexed_at: None,
                            last_successful_sync_at: None,
                            last_error_at: None,
                            db_size_bytes: 0,
                            server_now_ms: now.timestamp_millis(),
                            server_timezone_offset_minutes: now.offset().local_minus_utc() / 60,
                            error_count: result.error_sessions,
                            sources: Vec::new(),
                        }
                    }
                };
                emit_event(&on_event, SearchIndexSyncEvent::updated(&result, status));
            }
            Err(err) => {
                log::error!("Search index refresh from watcher failed: {err}");
                emit_event(&on_event, SearchIndexSyncEvent::error(err));
            }
        }

        if !carry_over.is_empty() {
            thread::sleep(STABILITY_POLL_INTERVAL);
        }
    }
}

fn apply_message(
    mut pending: Vec<PendingWatchChange>,
    mut rescan: bool,
    message: WatchMessage,
) -> (Vec<PendingWatchChange>, bool) {
    match message {
        WatchMessage::Changes(changes) => merge_changed_sources(&mut pending, changes),
        WatchMessage::Rescan => rescan = true,
    }
    (pending, rescan)
}

enum WatchMessage {
    Changes(Vec<PendingWatchChange>),
    Rescan,
}

fn sync_watch_targets(
    watcher: &mut RecommendedWatcher,
    watched: &mut HashMap<PathBuf, bool>,
    shared_targets: &Arc<RwLock<Vec<WatchTarget>>>,
) {
    let targets = manifest::collect_watch_targets();
    if let Ok(mut guard) = shared_targets.write() {
        *guard = targets.clone();
    }

    let mut desired = HashMap::<PathBuf, bool>::new();
    for target in &targets {
        desired
            .entry(target.path.clone())
            .and_modify(|recursive| *recursive |= target.recursive)
            .or_insert(target.recursive);
    }

    watched.retain(|path, _| {
        if desired.contains_key(path) {
            true
        } else {
            if let Err(err) = watcher.unwatch(path) {
                log::warn!("Failed to stop watching {}: {err}", path.display());
            }
            false
        }
    });

    for (path, recursive) in desired {
        if watched.get(&path) == Some(&recursive) {
            continue;
        }
        if watched.contains_key(&path) {
            let _ = watcher.unwatch(&path);
        }
        let mode = if recursive {
            RecursiveMode::Recursive
        } else {
            RecursiveMode::NonRecursive
        };
        match watcher.watch(&path, mode) {
            Ok(()) => {
                watched.insert(path.clone(), recursive);
                log::info!("Watching provider path: {}", path.display());
            }
            Err(err) => {
                log::warn!("Failed to watch {}: {err}", path.display());
            }
        }
    }
}

fn should_refresh(kind: &EventKind) -> bool {
    matches!(
        kind,
        EventKind::Create(CreateKind::Any)
            | EventKind::Create(CreateKind::File)
            | EventKind::Create(CreateKind::Folder)
            | EventKind::Modify(ModifyKind::Data(_))
            | EventKind::Modify(ModifyKind::Metadata(_))
            | EventKind::Modify(ModifyKind::Name(_))
            | EventKind::Modify(ModifyKind::Any)
            | EventKind::Remove(RemoveKind::Folder)
            | EventKind::Remove(RemoveKind::File)
            | EventKind::Remove(RemoveKind::Any)
    )
}

fn extract_changed_sources(
    provider_roots: &[WatchTarget],
    paths: &[PathBuf],
) -> Vec<PendingWatchChange> {
    let mut unique = HashMap::<String, PendingWatchChange>::new();
    for path in paths {
        for target in provider_roots {
            if !path.starts_with(&target.path) {
                continue;
            }
            if !manifest::event_provider_matches(&target.provider_id, path) {
                continue;
            }
            let source_path = path.to_string_lossy().to_string();
            let key = format!("{}:{source_path}", target.provider_id);
            unique.entry(key).or_insert_with(|| PendingWatchChange {
                provider_id: target.provider_id.clone(),
                fs_path: path.clone(),
            });
            break;
        }
    }
    unique.into_values().collect()
}

fn merge_changed_sources(target: &mut Vec<PendingWatchChange>, incoming: Vec<PendingWatchChange>) {
    if incoming.is_empty() {
        return;
    }
    let mut unique = target
        .drain(..)
        .map(|item| {
            (
                format!("{}:{}", item.provider_id, item.fs_path.to_string_lossy()),
                item,
            )
        })
        .collect::<HashMap<_, _>>();
    for item in incoming {
        unique.insert(
            format!("{}:{}", item.provider_id, item.fs_path.to_string_lossy()),
            item,
        );
    }
    *target = unique.into_values().collect();
}

fn needs_stability_wait(path: &Path) -> bool {
    let name = path
        .file_name()
        .and_then(|value| value.to_str())
        .unwrap_or_default();
    if name.ends_with(".jsonl")
        || name.ends_with(".sqlite")
        || name.ends_with(".db")
        || name.ends_with("-wal")
        || name.ends_with("-shm")
        || name.ends_with("-journal")
    {
        return false;
    }
    matches!(
        path.extension().and_then(|value| value.to_str()),
        Some("json" | "zst" | "zstd" | "gz")
    )
}

fn stabilize_pending_changes(
    pending: Vec<PendingWatchChange>,
) -> (Vec<PendingWatchChange>, Vec<PendingWatchChange>) {
    let mut ready = Vec::new();
    let mut waiting = Vec::new();
    for change in pending {
        if needs_stability_wait(&change.fs_path) {
            waiting.push(change);
        } else {
            ready.push(change);
        }
    }
    if waiting.is_empty() {
        return (ready, Vec::new());
    }

    let mut last_seen = waiting
        .iter()
        .map(|change| (change.fs_path.clone(), read_path_signature(&change.fs_path)))
        .collect::<HashMap<_, _>>();
    let deadline = Instant::now() + STABILITY_MAX_WAIT;
    let mut deferred = Vec::new();

    loop {
        let remaining = deadline.saturating_duration_since(Instant::now());
        if !remaining.is_zero() {
            thread::sleep(STABILITY_POLL_INTERVAL.min(remaining));
        }
        let mut still_waiting = Vec::new();
        let mut changed = false;
        for change in waiting {
            let signature = read_path_signature(&change.fs_path);
            if last_seen.get(&change.fs_path) == Some(&signature) {
                ready.push(change);
            } else {
                last_seen.insert(change.fs_path.clone(), signature);
                changed = true;
                still_waiting.push(change);
            }
        }
        waiting = still_waiting;
        if waiting.is_empty() {
            break;
        }
        if changed && Instant::now() >= deadline {
            deferred.extend(waiting);
            break;
        }
    }
    (ready, deferred)
}

fn read_path_signature(path: &Path) -> PathSignature {
    let metadata = match fs::metadata(path) {
        Ok(metadata) => metadata,
        Err(_) => return PathSignature::Missing,
    };

    let len = metadata.len();
    let modified = metadata
        .modified()
        .ok()
        .and_then(|value| value.duration_since(UNIX_EPOCH).ok())
        .and_then(|duration| i64::try_from(duration.as_millis()).ok());

    PathSignature::Present {
        len,
        modified_millis: modified,
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum PathSignature {
    Missing,
    Present {
        len: u64,
        modified_millis: Option<i64>,
    },
}

#[derive(Debug, Clone)]
struct PendingWatchChange {
    provider_id: String,
    fs_path: PathBuf,
}

fn emit_event(on_event: &SyncEventCallback, payload: SearchIndexSyncEvent) {
    on_event(payload);
}

#[cfg(test)]
mod tests {
    use std::sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    };

    use tempfile::tempdir;

    use super::*;

    #[test]
    fn stability_wait_only_blocks_whole_file_formats() {
        assert!(!needs_stability_wait(Path::new("session.jsonl")));
        assert!(!needs_stability_wait(Path::new("state_5.sqlite")));
        assert!(!needs_stability_wait(Path::new("opencode.db-wal")));
        assert!(needs_stability_wait(Path::new("session.json")));
        assert!(needs_stability_wait(Path::new("rollout.jsonl.zst")));
        assert!(needs_stability_wait(Path::new("session.v4.jsonl.zstd")));
    }

    #[test]
    fn stabilization_returns_append_sources_immediately() {
        let dir = tempdir().expect("tempdir");
        let jsonl = dir.path().join("session.jsonl");
        let database = dir.path().join("state.sqlite");
        fs::write(&jsonl, "{}\n").expect("write jsonl");
        fs::write(&database, b"sqlite").expect("write database");
        let pending = vec![
            PendingWatchChange {
                provider_id: "claude".to_string(),
                fs_path: jsonl.clone(),
            },
            PendingWatchChange {
                provider_id: "codex".to_string(),
                fs_path: database.clone(),
            },
        ];
        let started = Instant::now();
        let (ready, deferred) = stabilize_pending_changes(pending);
        assert_eq!(ready.len(), 2);
        assert!(deferred.is_empty());
        assert!(started.elapsed() < Duration::from_millis(100));
    }

    #[test]
    fn stabilization_defers_file_that_keeps_changing() {
        let dir = tempdir().expect("tempdir");
        let path = dir.path().join("atomic.json");
        fs::write(&path, "{}").expect("write file");
        let stop = Arc::new(AtomicBool::new(false));
        let writer_path = path.clone();
        let writer_stop = Arc::clone(&stop);
        let writer = thread::spawn(move || {
            for index in 0..40 {
                if writer_stop.load(Ordering::Relaxed) {
                    break;
                }
                let _ = fs::write(&writer_path, format!("{{\"index\":{index}}}"));
                thread::sleep(Duration::from_millis(40));
            }
        });
        let pending = vec![PendingWatchChange {
            provider_id: "gemini".to_string(),
            fs_path: path.clone(),
        }];
        let (ready, deferred) = stabilize_pending_changes(pending);
        stop.store(true, Ordering::Relaxed);
        let _ = writer.join();
        assert!(ready.is_empty());
        assert_eq!(deferred.len(), 1);
    }

    #[test]
    fn stabilization_waits_until_json_file_is_stable() {
        let dir = tempdir().expect("tempdir");
        let path = dir.path().join("projects.json");
        fs::write(&path, "{}").expect("write json");
        let pending = vec![PendingWatchChange {
            provider_id: "gemini".to_string(),
            fs_path: path,
        }];
        let (ready, deferred) = stabilize_pending_changes(pending);
        assert_eq!(ready.len(), 1);
        assert!(deferred.is_empty());
    }
}
