use crate::session_manager::providers::utils::FileSignature;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

use crate::paths;

#[allow(dead_code)]
#[derive(Debug, Clone)]
pub(crate) struct WatchTarget {
    pub provider_id: String,
    pub path: PathBuf,
    pub recursive: bool,
}

#[allow(dead_code)]
pub(crate) fn collect_watch_targets() -> Vec<WatchTarget> {
    let mut targets = Vec::new();
    for provider in paths::provider_ids() {
        let Ok(base) = paths::get_provider_base_dir(provider) else {
            // 来源配置只影响该来源，继续收集其他来源。
            continue;
        };
        match provider {
            "claude" => {
                push_target(&mut targets, provider, &base, true);
                if let Some(parent) = base.parent() {
                    push_target(&mut targets, provider, parent, false);
                    let history = parent.join("history.jsonl");
                    push_target(&mut targets, provider, &history, false);
                }
                push_target(&mut targets, provider, &base.join("history.jsonl"), false);
            }
            "codex" => {
                push_target(&mut targets, provider, &base, true);
                let home = codex_home(&base);
                if base.file_name().and_then(|v| v.to_str()) == Some("sessions") {
                    push_target(
                        &mut targets,
                        provider,
                        &home.join("archived_sessions"),
                        true,
                    );
                    push_target(&mut targets, provider, &home, false);
                }
                for name in [
                    "state_5.sqlite",
                    "state_5.sqlite-wal",
                    "session_index.jsonl",
                    "history.jsonl",
                ] {
                    push_target(&mut targets, provider, &home.join(name), false);
                }
            }
            "gemini" => {
                push_target(&mut targets, provider, &base, true);
                if let Some(parent) = base.parent() {
                    push_target(&mut targets, provider, parent, false);
                    push_target(&mut targets, provider, &parent.join("projects.json"), false);
                }
            }
            "opencode" => {
                if base.is_file() {
                    if let Some(parent) = base.parent() {
                        push_target(&mut targets, provider, parent, false);
                    }
                    push_target(&mut targets, provider, &base, false);
                    push_target(
                        &mut targets,
                        provider,
                        &PathBuf::from(format!("{}-wal", base.to_string_lossy())),
                        false,
                    );
                } else {
                    push_target(&mut targets, provider, &base, true);
                }
            }
            "zcode" => {
                push_target(&mut targets, provider, &base.join("cli/db"), true);
                push_target(&mut targets, provider, &base.join("v2"), false);
                let tasks = base.join("v2/tasks-index.sqlite");
                for path in [
                    tasks.clone(),
                    PathBuf::from(format!("{}-wal", tasks.to_string_lossy())),
                    PathBuf::from(format!("{}-shm", tasks.to_string_lossy())),
                ] {
                    push_target(&mut targets, provider, &path, false);
                }
            }
            "hermes" => {
                if base.is_file() {
                    if let Some(parent) = base.parent() {
                        push_target(&mut targets, provider, parent, false);
                    }
                    push_target(&mut targets, provider, &base, false);
                    push_target(
                        &mut targets,
                        provider,
                        &PathBuf::from(format!("{}-wal", base.to_string_lossy())),
                        false,
                    );
                } else {
                    push_target(&mut targets, provider, &base, true);
                }
            }
            _ => push_target(&mut targets, provider, &base, true),
        }
    }
    targets.sort_by(|a, b| {
        b.path
            .components()
            .count()
            .cmp(&a.path.components().count())
            .then_with(|| a.provider_id.cmp(&b.provider_id))
    });
    targets
}

#[allow(dead_code)]
fn push_target(targets: &mut Vec<WatchTarget>, provider: &str, path: &Path, recursive: bool) {
    if !path.exists() {
        return;
    }
    let duplicate = targets.iter().any(|target| {
        target.provider_id == provider && target.path == path && target.recursive == recursive
    });
    if !duplicate {
        targets.push(WatchTarget {
            provider_id: provider.to_string(),
            path: path.to_path_buf(),
            recursive,
        });
    }
}

#[allow(dead_code)]
pub(crate) fn event_provider_matches(provider_id: &str, path: &Path) -> bool {
    if path
        .file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| name.ends_with("-shm"))
    {
        return false;
    }
    let Ok(base) = paths::get_provider_base_dir(provider_id) else {
        return false;
    };
    match provider_id {
        "claude" => {
            path.starts_with(&base)
                || path
                    .file_name()
                    .and_then(|name| name.to_str())
                    .is_some_and(|name| name == "history.jsonl")
        }
        "codex" => {
            if path.starts_with(&base) {
                return true;
            }
            let home = codex_home(&base);
            if path.starts_with(home.join("archived_sessions")) {
                return true;
            }
            matches!(
                path.file_name().and_then(|name| name.to_str()),
                Some(
                    "state_5.sqlite"
                        | "state_5.sqlite-wal"
                        | "state_5.sqlite-shm"
                        | "session_index.jsonl"
                        | "history.jsonl"
                )
            )
        }
        "gemini" => {
            path.starts_with(&base)
                || path
                    .file_name()
                    .and_then(|name| name.to_str())
                    .is_some_and(|name| name == "projects.json")
        }
        "opencode" => {
            if base.is_file() {
                return path == base || sidecar_name(path, &base, "-wal");
            }
            if !path.starts_with(&base) {
                return false;
            }
            let name = path
                .file_name()
                .and_then(|value| value.to_str())
                .unwrap_or_default();
            if matches!(
                name,
                "opencode.db"
                    | "opencode.db-wal"
                    | "opencode.db-shm"
                    | "opencode.db-journal"
                    | "opencode-next.db"
                    | "opencode-next.db-wal"
                    | "opencode-next.db-shm"
                    | "opencode-next.db-journal"
            ) {
                return true;
            }
            let storage = if base.join("storage").is_dir() {
                base.join("storage")
            } else {
                base
            };
            path.starts_with(storage.join("session"))
                || path.starts_with(storage.join("message"))
                || path.starts_with(storage.join("part"))
                || path.starts_with(storage.join("session_diff"))
        }
        "zcode" => {
            let name = path
                .file_name()
                .and_then(|value| value.to_str())
                .unwrap_or_default();
            let db_file = matches!(
                name,
                "db.sqlite" | "db.sqlite-wal" | "db.sqlite-shm" | "db.sqlite-journal"
            ) && path.starts_with(base.join("cli/db"));
            let tasks_file = matches!(
                name,
                "tasks-index.sqlite"
                    | "tasks-index.sqlite-wal"
                    | "tasks-index.sqlite-shm"
                    | "tasks-index.sqlite-journal"
            ) && path.starts_with(base.join("v2"));
            db_file || tasks_file
        }
        "openclaw" => path.starts_with(&base),
        "pi" | "omp" => {
            if !path.starts_with(&base)
                || path.extension().and_then(|value| value.to_str()) != Some("jsonl")
            {
                return false;
            }
            provider_id != "omp"
                || crate::session_manager::providers::utils::is_omp_session_candidate(&base, path)
        }
        "dsh" => {
            path.starts_with(&base)
                && path
                    .file_name()
                    .and_then(|value| value.to_str())
                    .and_then(dsh_log_generation)
                    .is_some()
        }
        "hermes" => {
            let name = path
                .file_name()
                .and_then(|value| value.to_str())
                .unwrap_or_default();
            if name != "state.db" && name != "state.db-wal" {
                return false;
            }
            if base.is_file() {
                path == base || sidecar_name(path, &base, "-wal")
            } else {
                path == base.join("state.db")
                    || path == base.join("state.db-wal")
                    || path.starts_with(base.join("profiles"))
            }
        }
        _ => path.starts_with(&base),
    }
}

#[allow(dead_code)]
fn sidecar_name(path: &Path, base: &Path, suffix: &str) -> bool {
    path == PathBuf::from(format!("{}{suffix}", base.to_string_lossy()))
}

fn codex_home(sessions_dir: &Path) -> PathBuf {
    if sessions_dir.file_name().and_then(|value| value.to_str()) == Some("sessions") {
        sessions_dir.parent().unwrap_or(sessions_dir).to_path_buf()
    } else {
        sessions_dir.to_path_buf()
    }
}

pub(crate) fn provider_manifest(provider_id: &str) -> Result<String, String> {
    let files = collect_provider_files(provider_id)?;
    let mut hasher = Sha256::new();
    hasher.update(provider_id.as_bytes());
    hasher.update([0]);
    for path in files {
        let metadata = fs::metadata(&path).map_err(|e| {
            format!(
                "Failed to inspect source file {} for {provider_id}: {e}",
                path.display()
            )
        })?;
        if !metadata.is_file() {
            continue;
        }
        hasher.update(path.to_string_lossy().as_bytes());
        hasher.update([0]);
        hasher.update(
            FileSignature::from_metadata(&metadata)
                .revision
                .to_le_bytes(),
        );
    }
    Ok(format!("{:x}", hasher.finalize()))
}

pub(crate) fn collect_provider_files(provider_id: &str) -> Result<Vec<PathBuf>, String> {
    let base = paths::get_provider_base_dir(provider_id)?;
    let mut files = Vec::new();
    match provider_id {
        "claude" => {
            walk_matching(&base, &mut files, |path| {
                path.extension().and_then(|v| v.to_str()) == Some("jsonl")
                    || path.file_name().and_then(|v| v.to_str()) == Some("sessions-index.json")
            })?;
            let history = base
                .parent()
                .map(|dir| dir.join("history.jsonl"))
                .filter(|path| path.exists())
                .unwrap_or_else(|| base.join("history.jsonl"));
            if history.is_file() {
                files.push(history);
            }
        }
        "codex" => {
            walk_matching(&base, &mut files, is_codex_rollout)?;
            let home = codex_home(&base);
            walk_matching(
                &home.join("archived_sessions"),
                &mut files,
                is_codex_rollout,
            )?;
            for name in [
                "state_5.sqlite",
                "state_5.sqlite-wal",
                "session_index.jsonl",
                "history.jsonl",
            ] {
                let path = home.join(name);
                if path.is_file() {
                    files.push(path);
                }
            }
            if let Some(parent) = base.parent() {
                for name in ["session_index.jsonl", "history.jsonl"] {
                    let path = parent.join(name);
                    if path.is_file() {
                        files.push(path);
                    }
                }
            }
        }
        "gemini" => {
            walk_matching(&base, &mut files, |path| {
                let extension = path.extension().and_then(|v| v.to_str());
                matches!(extension, Some("json" | "jsonl"))
                    && path
                        .components()
                        .any(|component| component.as_os_str() == "chats")
            })?;
            if let Some(parent) = base.parent() {
                let projects = parent.join("projects.json");
                if projects.is_file() {
                    files.push(projects);
                }
            }
        }
        "opencode" => {
            if base.is_file() {
                files.push(base.clone());
                push_sidecars(&base, &mut files);
            } else {
                for name in ["opencode.db", "opencode-next.db"] {
                    let database = base.join(name);
                    if database.is_file() {
                        files.push(database.clone());
                        push_sidecars(&database, &mut files);
                    }
                }
                let storage = if base.join("storage").is_dir() {
                    base.join("storage")
                } else {
                    base
                };
                for directory in ["session", "message", "part", "session_diff"] {
                    walk_matching(&storage.join(directory), &mut files, |path| {
                        path.extension().and_then(|v| v.to_str()) == Some("json")
                    })?;
                }
            }
        }
        "zcode" => {
            for database in [base.join("cli/db/db.sqlite"), base.join("v2/tasks-index.sqlite")] {
                if database.is_file() {
                    files.push(database.clone());
                    push_sidecars(&database, &mut files);
                }
            }
        }
        "openclaw" => {
            let entries = read_dir_sorted(&base).map_err(|e| {
                format!(
                    "Failed to inspect OpenClaw agents directory {}: {e}",
                    base.display()
                )
            })?;
            for agent in entries.into_iter().filter(|path| path.is_dir()) {
                let database = agent.join("agent/openclaw-agent.sqlite");
                if database.is_file() {
                    files.push(database.clone());
                    push_sidecars(&database, &mut files);
                }
                let sessions = agent.join("sessions");
                walk_matching(&sessions, &mut files, |path| {
                    path.extension().and_then(|v| v.to_str()) == Some("jsonl")
                        && path
                            .file_name()
                            .and_then(|v| v.to_str())
                            .is_some_and(|name| {
                                !name.starts_with('.')
                                    && !name.contains(".deleted.")
                                    && !name.contains(".reset.")
                                    && !name.contains(".checkpoint.")
                            })
                })?;
            }
        }
        "pi" => walk_matching(&base, &mut files, |path| {
            path.extension().and_then(|v| v.to_str()) == Some("jsonl")
        })?,
        "omp" => {
            crate::session_manager::providers::utils::collect_omp_session_files(&base, &mut files)?
        }
        "dsh" => walk_matching(&base, &mut files, |path| {
            let Some(name) = path.file_name().and_then(|v| v.to_str()) else {
                return false;
            };
            dsh_log_generation(name).is_some()
        })?,
        "hermes" => {
            let databases = crate::session_manager::providers::hermes::database_paths(&base)?;
            for database in databases {
                files.push(database.clone());
                push_sidecars(&database, &mut files);
            }
        }
        _ => {}
    }
    files.sort();
    files.dedup();
    Ok(files)
}

fn is_codex_rollout(path: &Path) -> bool {
    let Some(name) = path.file_name().and_then(|v| v.to_str()) else {
        return false;
    };
    let name = name.strip_suffix(".zst").unwrap_or(name);
    name.ends_with(".jsonl")
}

fn push_sidecars(database: &Path, files: &mut Vec<PathBuf>) {
    // `-shm` is SQLite's transient shared-memory coordination file; opening a
    // source database read-only can update its mtime without changing data.
    for suffix in ["-wal", "-journal"] {
        let sidecar = PathBuf::from(format!("{}{suffix}", database.to_string_lossy()));
        if sidecar.is_file() {
            files.push(sidecar);
        }
    }
}

fn dsh_log_generation(name: &str) -> Option<u32> {
    let (stem, _) = match name.strip_suffix(".zstd") {
        Some(stem) => (stem, true),
        None => (name, false),
    };
    let version = stem.strip_suffix(".jsonl")?.strip_prefix("session")?;
    if version.is_empty() {
        return Some(0);
    }
    let digits = version.strip_prefix(".v")?;
    if digits.starts_with('0') || !digits.bytes().all(|value| value.is_ascii_digit()) {
        return None;
    }
    digits.parse().ok()
}

fn read_dir_sorted(root: &Path) -> io::Result<Vec<PathBuf>> {
    if !root.exists() {
        return Ok(Vec::new());
    }
    let mut entries: Vec<PathBuf> = fs::read_dir(root)?
        .collect::<io::Result<Vec<_>>>()?
        .into_iter()
        .map(|entry| entry.path())
        .collect();
    entries.sort();
    Ok(entries)
}

fn walk_matching<F>(root: &Path, files: &mut Vec<PathBuf>, matches: F) -> Result<(), String>
where
    F: Fn(&Path) -> bool + Copy,
{
    if !root.exists() {
        return Ok(());
    }
    if root.is_file() {
        if matches(root) {
            files.push(root.to_path_buf());
        }
        return Ok(());
    }
    let entries = fs::read_dir(root)
        .map_err(|e| format!("Failed to inspect source directory {}: {e}", root.display()))?;
    for entry in entries {
        let entry = entry
            .map_err(|e| format!("Failed to inspect source directory {}: {e}", root.display()))?;
        let file_type = entry.file_type().map_err(|e| {
            format!(
                "Failed to inspect source entry {}: {e}",
                entry.path().display()
            )
        })?;
        if file_type.is_dir() {
            walk_matching(&entry.path(), files, matches)?;
        } else if file_type.is_file() && matches(&entry.path()) {
            files.push(entry.path());
        }
    }
    Ok(())
}
