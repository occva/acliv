// src-tauri/src/lib.rs（替换全部内容）
#[cfg(feature = "desktop")]
mod cmd;
#[cfg(feature = "desktop")]
mod paths; // 新增
#[cfg(feature = "desktop")]
mod search_index;
#[cfg(feature = "desktop")]
mod session_manager; // 新增
#[cfg(feature = "desktop")]
mod terminal;
#[cfg(feature = "desktop")]
mod watcher;

#[cfg(feature = "desktop")]
use cmd::*;

#[cfg(feature = "desktop")]
#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_process::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .setup(|app| {
            tauri::async_runtime::spawn_blocking(terminal::installed_terminals);
            if let Err(err) = search_index::migrate_index_on_startup() {
                log::warn!("Failed to migrate search index on startup: {err}");
            }
            if cfg!(debug_assertions) {
                app.handle().plugin(
                    tauri_plugin_log::Builder::default()
                        .level(log::LevelFilter::Info)
                        .build(),
                )?;
            }
            if let Err(err) = watcher::start_search_index_watcher(app.handle().clone()) {
                log::error!("Failed to start search index watcher: {err}");
            }
            Ok(())
        })
        .plugin(tauri_plugin_dialog::init())
        .invoke_handler(tauri::generate_handler![
            list_sessions,
            list_provider_paths,
            set_provider_path,
            reset_provider_path,
            pick_provider_directory,
            rebuild_search_index,
            refresh_search_index,
            get_search_index_status,
            has_search_index_changes,
            search_content,
            list_indexed_sessions,
            list_indexed_sessions_page,
            list_indexed_projects,
            list_indexed_sessions_by_source_paths,
            get_indexed_session_messages,
            get_session_messages,
            delete_session,
            scan_history_cleanup,
            execute_history_cleanup,
            get_app_version,
            resume_targets,
            launch_session_terminal,
            open_in_file_explorer,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
