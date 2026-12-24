// src-tauri/src/cmd.rs
#![allow(non_snake_case)]

use crate::paths;
use crate::search_index;
use crate::session_manager;

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppVersionInfo {
    version: String,
    runtime: String,
    platform: String,
    arch: String,
    update_channel: String,
}

// ==================== 核心命令 ====================

/// 扫描所有 provider 的会话列表
#[tauri::command]
pub async fn list_sessions() -> Result<Vec<session_manager::SessionMeta>, String> {
    let sessions = tauri::async_runtime::spawn_blocking(session_manager::scan_sessions)
        .await
        .map_err(|e| format!("Failed to scan sessions: {e}"))?;
    Ok(search_index::filter_cleaned_sessions(sessions))
}

#[tauri::command]
pub async fn list_provider_paths() -> Result<Vec<paths::ProviderPathInfo>, String> {
    tauri::async_runtime::spawn_blocking(paths::list_provider_paths)
        .await
        .map_err(|e| format!("Failed to list provider paths: {e}"))
}

#[tauri::command]
pub async fn set_provider_path(
    providerId: String,
    path: String,
) -> Result<paths::ProviderPathInfo, String> {
    tauri::async_runtime::spawn_blocking(move || paths::set_provider_path(&providerId, &path))
        .await
        .map_err(|e| format!("Failed to save provider path: {e}"))?
}

#[tauri::command]
pub async fn reset_provider_path(providerId: String) -> Result<paths::ProviderPathInfo, String> {
    tauri::async_runtime::spawn_blocking(move || paths::reset_provider_path(&providerId))
        .await
        .map_err(|e| format!("Failed to reset provider path: {e}"))?
}

#[tauri::command]
pub async fn pick_provider_directory(
    app: tauri::AppHandle,
    providerId: String,
) -> Result<Option<String>, String> {
    use tauri_plugin_dialog::DialogExt;

    let info = paths::list_provider_paths()
        .into_iter()
        .find(|item| item.provider_id == providerId)
        .ok_or_else(|| format!("Unsupported provider: {providerId}"))?;
    let initial = info.path;

    let result = tauri::async_runtime::spawn_blocking(move || {
        app.dialog()
            .file()
            .set_directory(initial)
            .blocking_pick_folder()
    })
    .await
    .map_err(|e| format!("Failed to open folder picker: {e}"))?;

    match result {
        Some(file_path) => {
            let resolved = file_path
                .simplified()
                .into_path()
                .map_err(|e| format!("Failed to resolve selected folder: {e}"))?;
            Ok(Some(resolved.to_string_lossy().to_string()))
        }
        None => Ok(None),
    }
}

#[tauri::command]
pub async fn rebuild_search_index() -> Result<search_index::RebuildSearchIndexResult, String> {
    tauri::async_runtime::spawn_blocking(search_index::rebuild_index)
        .await
        .map_err(|e| format!("Failed to rebuild search index: {e}"))?
}

#[tauri::command]
pub async fn refresh_search_index() -> Result<search_index::RefreshSearchIndexResult, String> {
    tauri::async_runtime::spawn_blocking(search_index::refresh_index)
        .await
        .map_err(|e| format!("Failed to refresh search index: {e}"))?
}

#[tauri::command]
pub async fn get_search_index_status() -> Result<search_index::SearchIndexStatus, String> {
    tauri::async_runtime::spawn_blocking(search_index::get_index_status)
        .await
        .map_err(|e| format!("Failed to load search index status: {e}"))?
}

#[tauri::command]
pub async fn has_search_index_changes() -> Result<search_index::SearchIndexChangeStatus, String> {
    tauri::async_runtime::spawn_blocking(search_index::has_index_changes)
        .await
        .map_err(|e| format!("Failed to check search index changes: {e}"))?
}

#[tauri::command]
pub async fn search_content(
    query: String,
    limit: Option<u32>,
    providerId: Option<String>,
    sinceTs: Option<i64>,
    projectPath: Option<String>,
    sortBy: Option<String>,
) -> Result<search_index::SearchContentResult, String> {
    let trimmed = query.trim().to_string();
    if trimmed.is_empty() {
        return Ok(search_index::SearchContentResult {
            total_count: 0,
            hits: Vec::new(),
        });
    }

    let limit = usize::try_from(limit.unwrap_or(50)).unwrap_or(50);
    let provider_id = providerId.and_then(|value| {
        let trimmed = value.trim().to_string();
        if trimmed.is_empty() {
            None
        } else {
            Some(trimmed)
        }
    });
    let project_path = projectPath.and_then(|value| {
        let trimmed = value.trim().to_string();
        if trimmed.is_empty() {
            None
        } else {
            Some(trimmed)
        }
    });

    tauri::async_runtime::spawn_blocking(move || {
        search_index::search_content(
            &trimmed,
            limit,
            provider_id.as_deref(),
            sinceTs,
            project_path.as_deref(),
            sortBy.as_deref(),
        )
    })
    .await
    .map_err(|e| format!("Failed to search indexed content: {e}"))?
}

#[tauri::command]
pub async fn list_indexed_sessions(
    limit: Option<u32>,
    providerId: Option<String>,
) -> Result<Vec<search_index::IndexedSession>, String> {
    let limit = usize::try_from(limit.unwrap_or(200)).unwrap_or(200);
    let provider_id = providerId.and_then(|value| {
        let trimmed = value.trim().to_string();
        if trimmed.is_empty() {
            None
        } else {
            Some(trimmed)
        }
    });

    tauri::async_runtime::spawn_blocking(move || {
        search_index::list_indexed_sessions(limit, provider_id.as_deref())
    })
    .await
    .map_err(|e| format!("Failed to list indexed sessions: {e}"))?
}

#[tauri::command]
pub async fn list_indexed_sessions_page(
    limit: Option<u32>,
    offset: Option<u32>,
    providerId: Option<String>,
    projectPath: Option<String>,
) -> Result<search_index::PagedIndexedSessionsResult, String> {
    let limit = usize::try_from(limit.unwrap_or(50)).unwrap_or(50);
    let offset = usize::try_from(offset.unwrap_or(0)).unwrap_or(0);
    let provider_id = providerId.and_then(|value| {
        let trimmed = value.trim().to_string();
        if trimmed.is_empty() {
            None
        } else {
            Some(trimmed)
        }
    });
    let project_path = projectPath.and_then(|value| {
        let trimmed = value.trim().to_string();
        if trimmed.is_empty() {
            None
        } else {
            Some(trimmed)
        }
    });

    tauri::async_runtime::spawn_blocking(move || {
        search_index::list_indexed_sessions_page(
            limit,
            offset,
            provider_id.as_deref(),
            project_path.as_deref(),
        )
    })
    .await
    .map_err(|e| format!("Failed to list paged indexed sessions: {e}"))?
}

#[tauri::command]
pub async fn list_indexed_projects(
    providerId: Option<String>,
) -> Result<Vec<search_index::IndexedProjectOption>, String> {
    let provider_id = providerId.and_then(|value| {
        let trimmed = value.trim().to_string();
        if trimmed.is_empty() {
            None
        } else {
            Some(trimmed)
        }
    });

    tauri::async_runtime::spawn_blocking(move || {
        search_index::list_indexed_projects(provider_id.as_deref())
    })
    .await
    .map_err(|e| format!("Failed to list indexed projects: {e}"))?
}

#[tauri::command]
pub async fn list_indexed_sessions_by_source_paths(
    providerId: String,
    sourcePaths: Vec<String>,
) -> Result<Vec<search_index::IndexedSession>, String> {
    let provider_id = providerId.trim().to_string();
    if provider_id.is_empty() {
        return Err("providerId is required".to_string());
    }

    tauri::async_runtime::spawn_blocking(move || {
        search_index::list_indexed_sessions_by_source_paths(&provider_id, &sourcePaths)
    })
    .await
    .map_err(|e| format!("Failed to list indexed sessions by source paths: {e}"))?
}

#[tauri::command]
pub async fn get_indexed_session_messages(
    providerId: String,
    sourcePath: String,
) -> Result<Vec<search_index::IndexedMessage>, String> {
    let provider_id = providerId.trim().to_string();
    let source_path = sourcePath.trim().to_string();
    if provider_id.is_empty() || source_path.is_empty() {
        return Err("providerId and sourcePath are required".to_string());
    }

    tauri::async_runtime::spawn_blocking(move || {
        search_index::get_indexed_session_messages(&provider_id, &source_path)
    })
    .await
    .map_err(|e| format!("Failed to load indexed session messages: {e}"))?
    .map_err(|e| format!("Failed to load indexed session messages: {e}"))
}

/// 获取指定会话的消息详情
#[tauri::command]
pub async fn get_session_messages(
    providerId: String,
    sourcePath: String,
) -> Result<Vec<session_manager::SessionMessage>, String> {
    let provider_id = providerId.clone();
    let source_path = sourcePath.clone();
    tauri::async_runtime::spawn_blocking(move || {
        session_manager::load_messages(&provider_id, &source_path)
    })
    .await
    .map_err(|e| format!("Failed to load session messages: {e}"))?
}

/// 扫描可清理的历史对话（只读预览）
#[tauri::command]
pub async fn scan_history_cleanup(
    request: search_index::HistoryCleanupScanRequest,
) -> Result<search_index::HistoryCleanupScanResult, String> {
    tauri::async_runtime::spawn_blocking(move || search_index::scan_history_cleanup(request))
        .await
        .map_err(|e| format!("Failed to scan history cleanup: {e}"))?
}

/// 执行已确认的历史对话清理
#[tauri::command]
pub async fn execute_history_cleanup(
    request: search_index::HistoryCleanupExecuteRequest,
) -> Result<search_index::HistoryCleanupExecuteResult, String> {
    tauri::async_runtime::spawn_blocking(move || search_index::execute_history_cleanup(request))
        .await
        .map_err(|e| format!("Failed to execute history cleanup: {e}"))?
}

/// 删除指定会话及其 provider 侧关联资源
#[tauri::command]
pub async fn delete_session(
    providerId: String,
    sessionId: String,
    sourcePath: String,
) -> Result<bool, String> {
    let provider_id = providerId.clone();
    let session_id = sessionId.clone();
    let source_path = sourcePath.clone();

    tauri::async_runtime::spawn_blocking(move || {
        match session_manager::delete_session(&provider_id, &session_id, &source_path) {
            Ok(deleted) => {
                if deleted {
                    let _ = search_index::delete_indexed_session(&provider_id, &source_path);
                }
                Ok(deleted)
            }
            Err(err) => {
                if search_index::delete_source_missing_indexed_session(&provider_id, &source_path)? {
                    Ok(true)
                } else {
                    Err(err)
                }
            }
        }
    })
    .await
    .map_err(|e| format!("Failed to delete session: {e}"))?
}

#[tauri::command]
pub async fn get_app_version() -> Result<AppVersionInfo, String> {
    Ok(AppVersionInfo {
        version: env!("CARGO_PKG_VERSION").to_string(),
        runtime: "desktop".to_string(),
        platform: std::env::consts::OS.to_string(),
        arch: std::env::consts::ARCH.to_string(),
        update_channel: "desktop-release".to_string(),
    })
}

// ==================== 系统终端 / 文件管理器 ====================

#[tauri::command]
pub(crate) async fn resume_targets(
    command: String,
    sourcePath: Option<std::path::PathBuf>,
) -> Result<Vec<&'static crate::terminal::Terminal>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        crate::terminal::targets(&command, sourcePath.as_deref())
    })
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn launch_session_terminal(
    command: String,
    sourcePath: Option<std::path::PathBuf>,
    cwd: Option<String>,
    terminalKind: String,
) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        crate::terminal::launch(&command, sourcePath.as_deref(), cwd.as_deref(), &terminalKind)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn open_in_file_explorer(path: String) -> Result<bool, String> {
    #[cfg(target_os = "windows")]
    {
        return open_windows_file_explorer(&path);
    }

    #[cfg(target_os = "macos")]
    {
        return open_macos_finder(&path);
    }

    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        let _ = path;
        Err("File manager integration is only supported on Windows and macOS".to_string())
    }
}

#[cfg(target_os = "windows")]
fn open_windows_file_explorer(path: &str) -> Result<bool, String> {
    use std::path::Path;
    use std::process::Command;

    let target = Path::new(path);
    if !target.exists() {
        return Err(format!("Path not found: {path}"));
    }

    let mut command = Command::new("explorer.exe");
    if target.is_file() {
        command.arg(format!("/select,{}", target.display()));
    } else {
        command.arg(target);
    }

    command
        .spawn()
        .map_err(|e| format!("Failed to open File Explorer: {e}"))?;

    Ok(true)
}

#[cfg(target_os = "macos")]
fn open_macos_finder(path: &str) -> Result<bool, String> {
    use std::path::Path;
    use std::process::Command;

    let target = Path::new(path);
    if !target.exists() {
        return Err(format!("Path not found: {path}"));
    }

    let mut command = Command::new("open");
    if target.is_file() {
        command.args(["-R", path]);
    } else {
        command.arg(path);
    }

    command
        .spawn()
        .map_err(|e| format!("Failed to open Finder: {e}"))?;

    Ok(true)
}
