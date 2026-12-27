mod conversation;

use conversation::{scanned_session, SessionTarget, Transcript};
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::mpsc::Receiver;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use acliv_core::paths::{self, ProviderPathInfo};
use acliv_core::search_index::types::{
    IndexedProjectOption, IndexedSession, IndexedSourceRef, SearchFragmentHit, SearchIndexStatus,
};
use acliv_core::search_index::{
    self, HistoryCleanupCandidate, HistoryCleanupExecuteRequest, HistoryCleanupExecuteResult,
    HistoryCleanupScanRequest, HistoryCleanupScanResult, StartupIndexSnapshot,
};
use acliv_core::session_manager::{self, SessionMessage, SessionMeta};
use acliv_core::terminal::{self, Terminal};
use acliv_core::watcher;

use chrono::{Datelike, Local, NaiveDate, TimeZone};
use gpui_kit::component::{
    input::{InputEvent, InputState}, ThemeMode,
};
use gpui_kit::*;

use crate::actions::*;
use crate::i18n::{self, Locale};
use crate::services::update;
use crate::ui::{DetailRow, TranscriptScroll, mermaid_fit_scale};
use crate::{config, perf, platform, theme};

pub(crate) const SEARCH_RESULT_LIMIT: usize = 50;
pub(crate) const LIBRARY_PAGE_SIZE: usize = 50;
pub(crate) const LIST_VIEW_PAGE_SIZE: usize = 50;

const DEFAULT_PROVIDER_IDS: &[&str] = &[
    "claude", "codex", "gemini", "openclaw", "opencode", "pi", "omp", "dsh", "hermes", "zcode",
];

#[derive(Clone)]
pub(crate) struct MermaidZoom {
    pub(crate) source: String,
    pub(crate) scale: f32,
}

#[derive(Clone, Copy)]
pub(crate) struct ConversationScrollPosition {
    message: usize,
    offset: Pixels,
    at_bottom: bool,
}

impl ConversationScrollPosition {
    fn capture(state: &ListState, rows: &[DetailRow]) -> Option<Self> {
        let top = state.logical_scroll_top();
        let row = rows.get(top.item_ix).or_else(|| rows.last())?;
        Some(Self {
            message: row.first_message(),
            offset: top.offset_in_item,
            at_bottom: state.is_following_tail(),
        })
    }

    fn relocate(&mut self, previous: &[SessionMessage], messages: &[SessionMessage]) {
        let Some(id) = previous[self.message].msg_uuid.as_deref() else {
            return;
        };
        if messages.get(self.message).and_then(|m| m.msg_uuid.as_deref()) != Some(id) {
            if let Some(index) = messages.iter().position(|m| m.msg_uuid.as_deref() == Some(id)) {
                self.message = index;
            }
        }
    }

    fn restore(self, scroller: &TranscriptScroll, rows: &[DetailRow]) {
        if self.at_bottom {
            scroller.follow_tail();
        } else if let Some(item_ix) = DetailRow::row_for_message(rows, self.message) {
            let offset_in_item = if rows[item_ix].first_message() == self.message {
                self.offset
            } else {
                px(0.)
            };
            scroller.list.scroll_to(ListOffset { item_ix, offset_in_item });
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Screen {
    List,
    Detail,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Modal {
    None,
    Search,
    Settings,
    ProviderEdit,
    Confirm,
    Mermaid,
}

#[derive(Clone)]
pub(crate) enum UpdateUiState {
    Idle,
    Checking,
    Current(String),
    Available(update::UpdateInfo),
    Downloading(update::UpdateInfo, u64),
    Ready(update::StagedUpdate),
    Error {
        stage: &'static str,
        message: String,
        retry: Option<update::UpdateInfo>,
    },
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum SettingsTab {
    General,
    Overview,
    Cleanup,
    Sessions,
    Providers,
    Mcp,
    About,
}

pub(crate) enum ConfirmAction {
    DeleteSession { target: SessionTarget, title: String, project: String, index_only: bool },
    Cleanup,
}

pub(crate) const APP_T: &[(&str, &str)] = &[
    ("全部", "All"),
    ("7 天", "7 days"),
    ("30 天", "30 days"),
    ("90 天", "90 days"),
    ("相关度", "Relevance"),
    ("最近", "Recent"),
    ("搜索会话或消息…", "Search conversations or messages…"),
    ("选择日期", "Select date"),
    ("Provider 路径", "Provider path"),
    ("扫描本地会话中…", "Scanning local conversations…"),
    ("正在加载会话…", "Loading conversations…"),
    ("加载会话失败：{}", "Failed to load conversations: {}"),
    ("重试", "Retry"),
    ("加载更多会话", "Load more conversations"),
    ("正在检查索引…", "Checking search index…"),
    ("正在同步本地索引…", "Updating local index…"),
    ("正在扫描会话…", "Scanning sessions…"),
    ("正在同步索引…", "Syncing search index…"),
    ("索引同步失败", "Search index sync failed"),
    ("索引同步失败：{}", "Search index sync failed: {}"),
    ("索引已同步", "Search index synced"),
    ("已切换为中文", "Switched to English"),
    ("检查索引…", "Checking index…"),
    ("索引就绪 · {} 个会话 · {} 条消息", "Index ready · {} sessions · {} messages"),
    ("索引尚未建立", "Index not built yet"),
    ("索引初始化失败：{}", "Failed to initialize index: {}"),
    ("文件监听启动失败：{}", "Failed to start file watcher: {}"),
    ("已同步：新增 {} · 更新 {} · 移除 {}", "Synced: {} added · {} updated · {} removed"),
    ("{} 个会话 · {} 个来源", "{} sessions · {} sources"),
    ("{} 条消息", "{} messages"),
    ("会话已发生变化，请重新选择", "The session has changed. Please select it again."),
    ("正在加载 {}…", "Loading {}…"),
    ("{} 条消息（含 {} 条压测消息）", "{} messages (including {} stress-test messages)"),
    ("加载会话失败：{}", "Failed to load session: {}"),
    ("加载失败：{}", "Load failed: {}"),
    ("该会话没有恢复命令", "This session has no resume command"),
    ("正在通过 {} 打开终端…", "Opening terminal in {}…"),
    ("已在 {} 中打开", "Opened in {}"),
    ("打开终端失败：{}", "Failed to open terminal: {}"),
    ("已在{}中打开", "Opened in {}"),
    ("该会话不支持删除", "This session cannot be deleted"),
    ("正在删除会话…", "Deleting session…"),
    ("已删除会话", "Session deleted"),
    ("删除失败：{}", "Delete failed: {}"),
    ("正在重建索引…", "Rebuilding index…"),
    ("正在增量同步…", "Syncing incrementally…"),
    ("重建完成：{} 个会话，{} 条消息", "Rebuild complete: {} sessions, {} messages"),
    ("同步完成：新增 {} · 更新 {} · 移除 {}", "Sync complete: {} added · {} updated · {} removed"),
    ("索引操作失败：{}", "Index operation failed: {}"),
    ("路径不能为空", "Path cannot be empty"),
    ("已保存 {} 的路径", "Saved path for {}"),
    ("保存路径失败：{}", "Failed to save path: {}"),
    ("已重置 {} 的路径", "Reset path for {}"),
    ("重置路径失败：{}", "Failed to reset path: {}"),
    ("请选择结束日期（YYYY-MM-DD）", "Please select an end date (YYYY-MM-DD)"),
    ("结束日期不能晚于今天", "End date cannot be later than today"),
    ("所选会话不满足清理条件，请检查依赖与文件删除限制", "Selected sessions do not meet cleanup conditions; check dependencies and file deletion restrictions"),
    ("清理完成：{} 项成功，{} 项失败，删除 {} 条消息，{} 个文件", "Cleanup complete: {} succeeded, {} failed, {} messages deleted, {} files deleted"),
    ("清理失败：{}", "Cleanup failed: {}"),
    ("检查更新", "Check for updates"),
    ("下载/校验", "Download/Verify"),
    ("安装", "Install"),
    ("未命名会话", "Untitled session"),
    ("检测到会话文件变化…", "Detected session file changes…"),
    ("同步完成", "Sync complete"),
];

pub(crate) fn app_t(zh: &'static str) -> &'static str {
    i18n::tr(APP_T, zh)
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum SearchRange {
    All,
    Days7,
    Days30,
    Days90,
}

impl SearchRange {
    pub(crate) fn since_ts(self) -> Option<i64> {
        let days = match self {
            SearchRange::All => return None,
            SearchRange::Days7 => 7,
            SearchRange::Days30 => 30,
            SearchRange::Days90 => 90,
        };
        Some(Local::now().timestamp_millis() - days * 24 * 60 * 60 * 1000)
    }

    pub(crate) fn label(self) -> &'static str {
        match self {
            SearchRange::All => app_t("全部"),
            SearchRange::Days7 => app_t("7 天"),
            SearchRange::Days30 => app_t("30 天"),
            SearchRange::Days90 => app_t("90 天"),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum SearchSort {
    Relevance,
    Recent,
}

impl SearchSort {
    pub(crate) fn api_value(self) -> &'static str {
        match self {
            SearchSort::Relevance => "relevance",
            SearchSort::Recent => "recent",
        }
    }

    pub(crate) fn label(self) -> &'static str {
        match self {
            SearchSort::Relevance => app_t("相关度"),
            SearchSort::Recent => app_t("最近"),
        }
    }
}

#[derive(Clone)]
pub(crate) struct SearchEntry {
    pub(crate) provider_id: String,
    pub(crate) session_id: String,
    pub(crate) source_path: String,
    pub(crate) title: String,
    pub(crate) project: String,
    pub(crate) timestamp: Option<i64>,
    pub(crate) snippet: Option<String>,
    pub(crate) seq: Option<usize>,
}

pub(crate) struct Toast {
    pub(crate) id: u64,
    pub(crate) message: String,
    pub(crate) is_error: bool,
}

pub(crate) struct PrototypeApp {
    pub(crate) focus_handle: FocusHandle,
    pub(crate) locale: Locale,
    pub(crate) settings_locale_menu_open: bool,
    pub(crate) sessions: Vec<IndexedSession>,
    deleting: bool,
    pub(crate) provider_paths: Vec<ProviderPathInfo>,
    pub(crate) selected_source: Option<String>,
    pub(crate) source_menu_open: bool,
    pub(crate) source_other_expanded: bool,
    pub(crate) selected_project: Option<String>,
    pub(crate) selected_session: Option<usize>,
    pub(crate) view: Screen,
    pub(crate) modal: Modal,
    pub(crate) settings_tab: SettingsTab,
    pub(crate) mcp_auth: crate::mcp::auth::Auth,
    pub(crate) confirm_mcp_reset: bool,
    pub(crate) confirm_action: Option<ConfirmAction>,
    pub(crate) mermaid_zoom: Option<MermaidZoom>,
    pub(crate) update_state: UpdateUiState,
    pub(crate) update_task: Option<Task<()>>,
    pub(crate) update_poll_task: Option<Task<()>>,
    pub(crate) messages: Arc<Mutex<Vec<SessionMessage>>>,
    pub(crate) detail_rows: Arc<Vec<DetailRow>>,
    pub(crate) detail_contents: Arc<Vec<SharedString>>,
    pub(crate) detail_rail_indices: Vec<usize>,
    pub(crate) message_count: usize,
    pub(crate) scroller: TranscriptScroll,
    pub(crate) hit_marker: Arc<AtomicUsize>,
    pending_detail_refresh: bool,
    pub(crate) scroll_positions: HashMap<(String, String), ConversationScrollPosition>,
    pub(crate) hide_tool_calls: bool,
    pub(crate) hide_tool_calls_flag: Arc<AtomicBool>,
    pub(crate) status: SharedString,
    pub(crate) list_loading: bool,
    pub(crate) list_error: Option<String>,
    pub(crate) loading: bool,
    pub(crate) error: Option<String>,
    pub(crate) is_dark: bool,
    pub(crate) pane_layout: config::PaneLayout,
    pub(crate) compact_project_paths: bool,
    pub(crate) show_session_ids: bool,
    pub(crate) show_process_details: bool,
    pub(crate) show_process_details_flag: Arc<AtomicBool>,
    pub(crate) expanded_detail_blocks: HashSet<String>,
    pub(crate) sidebar_collapsed: bool,
    pub(crate) sidebar_width: f32,
    pub(crate) resume_terminal: Option<String>,
    pub(crate) resume_terminal_by_provider: HashMap<String, String>,
    pub(crate) resume_targets: Vec<&'static Terminal>,
    pub(crate) selected_terminal: Option<&'static Terminal>,
    pub(crate) terminal_menu_open: bool,
    pub(crate) terminal_launching: bool,
    pub(crate) project_menu_open: bool,
    pub(crate) search_input: Entity<InputState>,
    pub(crate) search_query: String,
    pub(crate) search_entries: Vec<SearchEntry>,
    pub(crate) search_selection: usize,
    pub(crate) search_pending: bool,
    pub(crate) search_total_count: usize,
    pub(crate) searched_query: String,
    pub(crate) search_range: SearchRange,
    pub(crate) search_sort: SearchSort,
    pub(crate) search_all_providers: bool,
    pub(crate) search_project_only: bool,
    pub(crate) search_sort_menu_open: bool,
    pub(crate) search_project_menu_open: bool,
    pub(crate) index_status: Option<Result<SearchIndexStatus, String>>,
    pub(crate) indexed_source_ids: Vec<String>,
    pub(crate) list_view_limit: usize,
    pub(crate) list_gen: u64,
    pub(crate) pending_list_reload: bool,
    pub(crate) sync_status: String,
    pub(crate) overview_loading: bool,
    pub(crate) overview_other_sources_expanded: bool,
    pub(crate) provider_path_menu_open: Option<String>,
    pub(crate) provider_paths_other_expanded: bool,
    pub(crate) index_busy: Option<String>,
    pub(crate) index_action_message: Option<(bool, String)>,
    pub(crate) library_items: Vec<IndexedSession>,
    pub(crate) library_total: i64,
    pub(crate) library_offset: usize,
    pub(crate) library_loading: bool,
    pub(crate) library_error: Option<String>,
    pub(crate) library_provider: Option<String>,
    pub(crate) library_project: Option<String>,
    pub(crate) library_provider_menu_open: bool,
    pub(crate) library_project_menu_open: bool,
    pub(crate) library_projects: Vec<IndexedProjectOption>,
    pub(crate) cleanup_preset: String,
    pub(crate) cleanup_start_input: Entity<InputState>,
    pub(crate) cleanup_end_input: Entity<InputState>,
    pub(crate) cleanup_providers_open: bool,
    pub(crate) cleanup_projects_open: bool,
    pub(crate) cleanup_providers: HashSet<String>,
    pub(crate) cleanup_projects: HashSet<String>,
    pub(crate) cleanup_project_options: HashMap<String, HashSet<String>>,
    pub(crate) cleanup_projects_loading: bool,
    pub(crate) cleanup_delete_files: bool,
    pub(crate) cleanup_picker: Option<u8>,
    pub(crate) cleanup_calendar_focus: FocusHandle,
    pub(crate) cleanup_calendar_focus_date: Option<NaiveDate>,
    pub(crate) cleanup_calendar_year: i32,
    pub(crate) cleanup_calendar_month: u32,
    pub(crate) cleanup_scan: Option<HistoryCleanupScanResult>,
    pub(crate) cleanup_selected: HashSet<String>,
    pub(crate) cleanup_expanded: HashSet<String>,
    pub(crate) cleanup_only_selected: bool,
    pub(crate) cleanup_scanning: bool,
    pub(crate) cleanup_executing: bool,
    pub(crate) cleanup_result: Option<HistoryCleanupExecuteResult>,
    pub(crate) cleanup_error: Option<String>,
    pub(crate) edit_provider_id: Option<String>,
    pub(crate) edit_provider_name: String,
    pub(crate) edit_path_input: Entity<InputState>,
    pub(crate) toast: Option<Toast>,
    pub(crate) toast_id: u64,
    pub(crate) request_gen: u64,
    pub(crate) search_gen: u64,
    pub(crate) overview_gen: u64,
    pub(crate) cleanup_gen: u64,
    pub(crate) library_gen: u64,
    pub(crate) demo_appended: bool,
    pub(crate) _subscriptions: Vec<Subscription>,
    watcher_registration: Option<Task<()>>,
    pub(crate) background_task: Option<Task<()>>,
    pub(crate) icon_task: Option<Task<()>>,
    status_task: Option<Task<()>>,
    detail_refresh_task: Option<Task<()>>,
    pub(crate) list_task: Option<Task<()>>,
    pub(crate) terminal_task: Option<Task<()>>,
    pub(crate) load_task: Option<Task<()>>,
    pub(crate) search_task: Option<Task<()>>,
    pub(crate) overview_task: Option<Task<()>>,
    pub(crate) library_task: Option<Task<()>>,
    cleanup_scan_task: Option<Task<()>>,
    cleanup_projects_task: Option<Task<()>>,
    pub(crate) watcher_task: Option<Task<()>>,
    pub(crate) toast_task: Option<Task<()>>,
    pub(crate) rebuild_task: Option<Task<()>>,
}

impl PrototypeApp {
    pub(crate) fn new(
        window: &mut Window,
        ui: config::UiState,
        snapshot_rx: Receiver<Result<StartupIndexSnapshot, String>>,
        cx: &mut Context<Self>,
    ) -> Self {
        perf::mark("app_new_start");
        let locale = Locale::from_code(&ui.locale);
        i18n::set_locale(locale);
        let is_dark = ui.is_dark();
        theme::apply(
            if is_dark {
                ThemeMode::Dark
            } else {
                ThemeMode::Light
            },
            cx,
        );
        perf::mark("theme_ready");

        let focus_handle = cx.focus_handle();
        let cleanup_calendar_focus = cx.focus_handle();
        let search_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder(app_t("搜索会话或消息…"))
        });
        let cleanup_start_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder(app_t("选择日期"))
        });
        let cleanup_end_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder(app_t("选择日期"))
        });
        let edit_path_input =
            cx.new(|cx| InputState::new(window, cx).placeholder(app_t("Provider 路径")));
        let mut subscriptions = vec![cx.subscribe_in(&search_input, window, Self::on_search_event)];
        for input in [&cleanup_start_input, &cleanup_end_input] {
            subscriptions.push(cx.subscribe(input, |this, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) && !this.cleanup_executing {
                    this.reset_cleanup_preview();
                    cx.notify();
                }
            }));
        }
        let scroller = TranscriptScroll::new();
        perf::mark("inputs_ready");

        let process_details = ui.show_process_details;
        let mut app = Self {
            focus_handle,
            locale,
            settings_locale_menu_open: false,
            sessions: Vec::new(),
            deleting: false,
            provider_paths: Vec::new(),
            selected_source: ui
                .source
                .clone()
                .filter(|source| DEFAULT_PROVIDER_IDS.contains(&source.as_str())),
            source_menu_open: false,
            source_other_expanded: false,
            selected_project: ui.project.clone(),
            selected_session: None,
            view: Screen::List,
            modal: Modal::None,
            settings_tab: SettingsTab::General,
            mcp_auth: crate::mcp::auth::Auth::default(),
            confirm_mcp_reset: false,
            confirm_action: None,
            mermaid_zoom: None,
            update_state: UpdateUiState::Idle,
            update_task: None,
            update_poll_task: None,
            messages: Arc::new(Mutex::new(Vec::new())),
            detail_rows: Arc::new(Vec::new()),
            detail_contents: Arc::new(Vec::new()),
            detail_rail_indices: Vec::new(),
            message_count: 0,
            scroller,
            hit_marker: Arc::new(AtomicUsize::new(usize::MAX)),
            pending_detail_refresh: false,
            scroll_positions: HashMap::new(),
            hide_tool_calls: false,
            hide_tool_calls_flag: Arc::new(AtomicBool::new(false)),
            status: app_t("正在加载会话…").into(),
            list_loading: true,
            list_error: None,
            loading: false,
            error: None,
            is_dark,
            pane_layout: ui.pane_layout,
            compact_project_paths: ui.compact_project_paths,
            show_session_ids: ui.show_session_ids,
            show_process_details: process_details,
            show_process_details_flag: Arc::new(AtomicBool::new(process_details)),
            expanded_detail_blocks: HashSet::new(),
            sidebar_collapsed: ui.sidebar_collapsed,
            sidebar_width: ui.sidebar_width.clamp(220.0, 420.0),
            resume_terminal: ui.resume_terminal.clone(),
            resume_terminal_by_provider: ui.resume_terminal_by_provider.clone(),
            resume_targets: Vec::new(),
            selected_terminal: None,
            terminal_menu_open: false,
            terminal_launching: false,
            project_menu_open: false,
            search_input,
            search_query: String::new(),
            search_entries: Vec::new(),
            search_selection: 0,
            search_pending: false,
            search_total_count: 0,
            searched_query: String::new(),
            search_range: SearchRange::All,
            search_sort: SearchSort::Relevance,
            search_all_providers: false,
            search_project_only: false,
            search_sort_menu_open: false,
            search_project_menu_open: false,
            index_status: None,
            indexed_source_ids: Vec::new(),
            list_view_limit: LIST_VIEW_PAGE_SIZE,
            list_gen: 0,
            pending_list_reload: false,
            sync_status: app_t("正在检查索引…").into(),
            overview_loading: false,
            overview_other_sources_expanded: false,
            provider_path_menu_open: None,
            provider_paths_other_expanded: false,
            index_busy: None,
            index_action_message: None,
            library_items: Vec::new(),
            library_total: 0,
            library_offset: 0,
            library_loading: false,
            library_error: None,
            library_provider: None,
            library_project: None,
            library_provider_menu_open: false,
            library_project_menu_open: false,
            library_projects: Vec::new(),
            cleanup_preset: "1y".into(),
            cleanup_start_input,
            cleanup_end_input,
            cleanup_providers_open: false,
            cleanup_projects_open: false,
            cleanup_providers: HashSet::new(),
            cleanup_projects: HashSet::new(),
            cleanup_project_options: HashMap::new(),
            cleanup_projects_loading: false,
            cleanup_delete_files: false,
            cleanup_picker: None,
            cleanup_calendar_focus,
            cleanup_calendar_focus_date: None,
            cleanup_calendar_year: Local::now().year(),
            cleanup_calendar_month: Local::now().month(),
            cleanup_scan: None,
            cleanup_selected: HashSet::new(),
            cleanup_expanded: HashSet::new(),
            cleanup_only_selected: false,
            cleanup_scanning: false,
            cleanup_executing: false,
            cleanup_result: None,
            cleanup_error: None,
            edit_provider_id: None,
            edit_provider_name: String::new(),
            edit_path_input,
            toast: None,
            toast_id: 0,
            request_gen: 0,
            search_gen: 0,
            overview_gen: 0,
            cleanup_gen: 0,
            library_gen: 0,
            demo_appended: false,
            _subscriptions: subscriptions,
            watcher_registration: None,
            background_task: None,
            icon_task: None,
            status_task: None,
            detail_refresh_task: None,
            list_task: None,
            terminal_task: None,
            load_task: None,
            search_task: None,
            overview_task: None,
            library_task: None,
            cleanup_scan_task: None,
            cleanup_projects_task: None,
            watcher_task: None,
            toast_task: None,
            rebuild_task: None,
        };
        perf::mark("app_struct_ready");
        let mut early_snapshot = None;
        let mut early_applied = false;
        match snapshot_rx.try_recv() {
            Ok(result) => {
                let can_apply_early = matches!(
                    &result,
                    Ok(StartupIndexSnapshot::Ready(snapshot))
                        if snapshot.source_id.is_some()
                            && !snapshot.sessions.is_empty()
                            && !app.selected_project.as_ref().is_some_and(|project| {
                                !snapshot
                                    .projects
                                    .iter()
                                    .any(|entry| entry.project == *project)
                            })
                );
                if can_apply_early {
                    if let Ok(StartupIndexSnapshot::Ready(snapshot)) = result {
                        app.apply_indexed_startup_snapshot(snapshot, cx);
                        early_applied = true;
                    }
                } else {
                    early_snapshot = Some(result);
                }
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => {}
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                early_snapshot = Some(Err("startup snapshot channel closed".to_string()));
            }
        }
        if std::env::var_os("ACLIV_PERF_SKIP_WATCHER").is_none() {
            app.start_watcher(cx);
        }
        if early_applied {
            app.start_background_sync(cx);
        } else {
            app.start_startup(early_snapshot, snapshot_rx, cx);
        }
        app.schedule_app_icon(cx);
        cx.activate(true);
        window.activate_window();
        platform::activate_app();
        app.focus_handle.clone().focus(window, cx);
        perf::mark("app_new_done");
        app
    }

    fn schedule_app_icon(&mut self, cx: &mut Context<Self>) {
        self.icon_task = Some(cx.spawn(async move |this, cx| {
            cx.background_spawn(async {
                std::thread::sleep(Duration::from_millis(3000));
            })
            .await;
            this.update(cx, |_this, cx| {
                perf::mark("app_icon_deferred_start");
                platform::install_app_icon();
                perf::mark("app_icon_installed");
                cx.notify();
            })
            .ok();
        }));
    }

    pub(crate) fn save_ui(&self) {
        config::save(&config::UiState {
            version: 1,
            theme: if self.is_dark { "dark" } else { "light" }.into(),
            locale: self.locale.code().into(),
            pane_layout: self.pane_layout,
            compact_project_paths: self.compact_project_paths,
            show_session_ids: self.show_session_ids,
            show_process_details: self.show_process_details,
            sidebar_collapsed: self.sidebar_collapsed,
            sidebar_width: self.sidebar_width,
            source: self.selected_source.clone(),
            project: self.selected_project.clone(),
            resume_terminal: self.resume_terminal.clone(),
            resume_terminal_by_provider: self.resume_terminal_by_provider.clone(),
        });
    }

    pub(crate) fn select_locale(
        &mut self,
        locale: Locale,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.settings_locale_menu_open = false;
        if self.locale != locale {
            self.locale = locale;
            i18n::set_locale(locale);
            self.refresh_localized_placeholders(window, cx);
            crate::setup_menus(cx);
            self.show_toast(app_t("已切换为中文"), false, cx);
        }
        self.save_ui();
        cx.notify();
    }

    fn refresh_localized_placeholders(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.search_input.update(cx, |state, cx| {
            state.set_placeholder(
                i18n::tr(APP_T, "搜索会话或消息…"),
                window,
                cx,
            );
        });
        for input in [&self.cleanup_start_input, &self.cleanup_end_input] {
            input.update(cx, |state, cx| {
                state.set_placeholder(app_t("选择日期"), window, cx);
            });
        }
        self.edit_path_input.update(cx, |state, cx| {
            state.set_placeholder(
                i18n::tr(APP_T, "Provider 路径"),
                window,
                cx,
            );
        });
    }

    pub(crate) fn show_toast(&mut self, message: impl Into<String>, is_error: bool, cx: &mut Context<Self>) {
        self.toast_id += 1;
        let id = self.toast_id;
        self.toast = Some(Toast {
            id,
            message: message.into(),
            is_error,
        });
        cx.notify();
        self.toast_task = Some(cx.spawn(async move |this, cx| {
            cx.background_spawn(async {
                std::thread::sleep(Duration::from_millis(2600));
            })
            .await;
            this.update(cx, |this, cx| {
                if this.toast.as_ref().is_some_and(|toast| toast.id == id) {
                    this.toast = None;
                    cx.notify();
                }
            })
            .ok();
        }));
    }

    pub(crate) fn current_session_key(&self) -> Option<(String, String)> {
        self.selected_session
            .and_then(|index| self.sessions.get(index))
            .map(|meta| (meta.provider_id.clone(), meta.session_id.clone()))
    }

    fn apply_sessions(&mut self, sessions: Vec<IndexedSession>) {
        let previous_key = self.current_session_key();
        self.sessions = sessions;
        self.normalize_selection();
        if let Some((provider_id, session_id)) = previous_key {
            if let Some(index) = self
                .sessions
                .iter()
                .position(|meta| meta.provider_id == provider_id && meta.session_id == session_id)
            {
                self.selected_session = Some(index);
            } else {
                self.clear_selection();
            }
        } else {
            self.selected_session = None;
        }
    }

    fn clear_selection(&mut self) {
        self.selected_session = None;
        self.view = Screen::List;
        self.loading = false;
        self.request_gen += 1;
        self.pending_detail_refresh = false;
        self.detail_refresh_task = None;
        self.load_task = None;
        self.terminal_task = None;
        self.message_count = 0;
        self.messages.lock().unwrap().clear();
        self.clear_detail_cache();
        self.scroller.reset(0);
    }

    fn list_status_text(&self) -> SharedString {
        i18n::format(
            APP_T,
            "{} 个会话 · {} 个来源",
            &[&self.sessions.len(), &self.source_ids().len()],
        )
        .into()
    }

    fn maybe_auto_open_demo(&mut self, cx: &mut Context<Self>) {
        let auto_open = std::env::var_os("ACLIV_PROTO_DEMO").is_some()
            || std::env::var_os("ACLIV_PROTO_BULK").is_some();
        if auto_open && self.selected_session.is_none() && !self.sessions.is_empty() {
            self.open_conversation(0, cx);
        }
    }

    fn apply_indexed_startup_snapshot(
        &mut self,
        snapshot: search_index::IndexedStartupSnapshot,
        cx: &mut Context<Self>,
    ) {
        self.indexed_source_ids = snapshot.source_ids;
        if snapshot.source_id.is_some() {
            self.selected_source = snapshot.source_id;
        }
        self.apply_sessions(snapshot.sessions);
        self.list_loading = false;
        self.list_error = None;
        self.loading = false;
        self.status = self.list_status_text();
        perf::mark_values(
            "list_committed",
            &[
                ("sessions", self.sessions.len() as f64),
                ("sources", self.source_ids().len() as f64),
            ],
        );
        self.maybe_auto_open_demo(cx);
        cx.notify();
    }

    fn apply_scanned_startup_source(
        &mut self,
        provider_id: &str,
        sessions: Vec<SessionMeta>,
        cx: &mut Context<Self>,
    ) {
        if !sessions.is_empty() {
            self.indexed_source_ids = vec![provider_id.to_string()];
        }
        self.selected_source = Some(provider_id.to_string());
        self.list_loading = false;
        self.list_error = None;
        self.loading = false;
        self.apply_sessions(sessions.into_iter().filter_map(scanned_session).collect());
        self.status = self.list_status_text();
        perf::mark_values(
            "list_committed",
            &[("sessions", self.sessions.len() as f64)],
        );
        self.maybe_auto_open_demo(cx);
        cx.notify();
    }

    fn apply_indexed_startup_source(
        &mut self,
        provider_id: &str,
        snapshot: search_index::IndexedSourceSnapshot,
        source_ids: Vec<String>,
        cx: &mut Context<Self>,
    ) {
        self.indexed_source_ids = source_ids;
        self.selected_source = Some(provider_id.to_string());
        self.apply_sessions(snapshot.sessions);
        self.list_loading = false;
        self.list_error = None;
        self.loading = false;
        self.status = self.list_status_text();
        perf::mark_values(
            "list_committed",
            &[
                ("sessions", self.sessions.len() as f64),
                ("sources", self.source_ids().len() as f64),
            ],
        );
        self.maybe_auto_open_demo(cx);
        cx.notify();
    }

    fn apply_source_snapshot(
        &mut self,
        snapshot: search_index::IndexedSourceSnapshot,
        cx: &mut Context<Self>,
    ) {
        let previous = self.selected_session
            .filter(|_| self.view == Screen::Detail)
            .and_then(|index| self.sessions.get(index))
            .map(|row| (row.source_path.clone(), row.source_missing, row.resume_command.clone()));
        self.apply_sessions(snapshot.sessions);
        if let (Some((path, missing, command)), Some(index)) = (previous, self.selected_session) {
            let current = &self.sessions[index];
            if current.source_path != path || current.source_missing != missing || current.resume_command != command {
                self.select_session(index, None, cx);
            }
        }
        if !self.list_loading {
            if self.view == Screen::List {
                self.status = self.list_status_text();
            }
            perf::mark_values(
                "list_reloaded",
                &[("sessions", self.sessions.len() as f64)],
            );
        }
    }

    fn spawn_load_source(
        &mut self,
        provider: String,
        show_loading: bool,
        cx: &mut Context<Self>,
    ) {
        self.load_source(provider, show_loading, None, cx);
    }

    fn load_source(
        &mut self,
        provider: String,
        show_loading: bool,
        open: Option<SearchEntry>,
        cx: &mut Context<Self>,
    ) {
        self.list_gen += 1;
        let generation = self.list_gen;
        let show_loading = show_loading || self.list_loading;
        if show_loading {
            self.list_loading = true;
            self.list_error = None;
            self.status = app_t("正在加载会话…").into();
        }
        let provider_for_task = provider.clone();
        self.list_task = Some(cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn(async move {
                    let snapshot = match search_index::load_indexed_source_snapshot(&provider_for_task) {
                        Ok(Some(snapshot)) if !snapshot.sessions.is_empty() => snapshot,
                        Ok(Some(snapshot)) => {
                            if show_loading {
                                search_index::refresh_index_for_provider(&provider_for_task)?;
                                search_index::load_indexed_source_snapshot(&provider_for_task)?
                                    .ok_or_else(|| "搜索索引不可用".to_string())?
                            } else {
                                snapshot
                            }
                        }
                        Ok(None) => {
                            search_index::refresh_index_for_provider(&provider_for_task)?;
                            search_index::load_indexed_source_snapshot(&provider_for_task)?
                                .ok_or_else(|| "搜索索引不可用".to_string())?
                        }
                        Err(error) => return Err(error),
                    };
                    let source_ids = search_index::list_indexed_source_ids()?;
                    Ok::<_, String>((snapshot, source_ids))
                })
                .await;
            this.update(cx, |this, cx| {
                if this.list_gen != generation
                    || this.selected_source.as_deref() != Some(provider.as_str())
                {
                    return;
                }
                match result {
                    Ok((snapshot, source_ids)) => {
                        this.indexed_source_ids = source_ids;
                        this.apply_source_snapshot(snapshot, cx);
                        this.list_loading = false;
                        this.list_error = None;
                        if this.view == Screen::List {
                            this.status = this.list_status_text();
                        }
                        if let Some(entry) = open {
                            if let Some(index) = entry.position(&this.sessions) {
                                this.open_conversation_at(index, entry.seq, cx);
                            } else {
                                this.show_toast(app_t("会话已发生变化，请重新选择"), true, cx);
                            }
                        }
                        if show_loading {
                            perf::mark_values(
                                "list_committed",
                                &[("sessions", this.sessions.len() as f64)],
                            );
                            this.maybe_auto_open_demo(cx);
                        }
                        this.start_background_sync(cx);
                        if this.pending_list_reload {
                            this.pending_list_reload = false;
                            this.spawn_load_source(provider, false, cx);
                        }
                    }
                    Err(error) => {
                        if show_loading {
                            this.list_loading = false;
                            this.list_error = Some(error.clone());
                            this.status = i18n::format(
                                APP_T,
                                "加载会话失败：{}",
                                &[&error],
                            )
                            .into();
                        } else {
                            this.sync_status = i18n::format(
                                APP_T,
                                "索引同步失败：{}",
                                &[&error],
                            );
                        }
                    }
                }
                if this.modal == Modal::Settings
                    && this.settings_tab == SettingsTab::Sessions
                {
                    this.load_library(cx);
                }
                cx.notify();
            })
            .ok();
        }));
    }

    pub(crate) fn start_startup(
        &mut self,
        initial_snapshot: Option<Result<StartupIndexSnapshot, String>>,
        snapshot_rx: Receiver<Result<StartupIndexSnapshot, String>>,
        cx: &mut Context<Self>,
    ) {
        let preferred_source = self.selected_source.clone();
        let preferred_project = self.selected_project.clone();
        // Replacing list_task on navigation cancels every startup continuation,
        // including migration, provider verification and the first-import scan.
        self.list_task = Some(cx.spawn(async move |this, cx| {
            let mut outcome = match initial_snapshot {
                Some(result) => result,
                None => cx
                    .background_spawn(async move {
                        snapshot_rx
                            .recv()
                            .unwrap_or_else(|_| Err("startup snapshot channel closed".to_string()))
                    })
                    .await,
            };

            if matches!(&outcome, Ok(StartupIndexSnapshot::Incompatible)) {
                let _ = this.update(cx, |this, cx| {
                    this.sync_status = app_t("正在检查索引…").into();
                    cx.notify();
                });
                let migrated = cx
                    .background_spawn(async { search_index::migrate_index_on_startup() })
                    .await;
                outcome = match migrated {
                    Ok(()) => {
                        let preferred = preferred_source.clone();
                        cx.background_spawn(async move {
                            search_index::load_startup_index_snapshot(preferred.as_deref())
                        })
                        .await
                    }
                    Err(error) => Err(error),
                };
            }

            let mut applied = false;
            let mut needs_first_import = false;
            let mut failure: Option<String> = None;
            match outcome {
                Ok(StartupIndexSnapshot::Ready(snapshot)) => {
                    let missing_saved_project = snapshot.source_id.is_some()
                        && preferred_project.as_ref().is_some_and(|project| {
                            !snapshot.projects.iter().any(|entry| entry.project == *project)
                        });
                    if snapshot.source_id.is_some()
                        && (snapshot.sessions.is_empty() || missing_saved_project)
                    {
                        let provider = snapshot.source_id.clone().unwrap_or_default();
                        let verified = cx
                            .background_spawn(async move {
                                search_index::refresh_index_for_provider(&provider)?;
                                let source_snapshot =
                                    search_index::load_indexed_source_snapshot(&provider)?;
                                let source_ids = search_index::list_indexed_source_ids()?;
                                Ok::<_, String>((provider, source_snapshot, source_ids))
                            })
                            .await;
                        match verified {
                            Ok((provider, Some(source_snapshot), source_ids)) => {
                                let _ = this.update(cx, |this, cx| {
                                    this.apply_indexed_startup_source(
                                        &provider,
                                        source_snapshot,
                                        source_ids,
                                        cx,
                                    );
                                });
                                applied = true;
                            }
                            Ok((provider, None, source_ids)) => {
                                let empty = search_index::IndexedSourceSnapshot {
                                    provider_id: provider.clone(),
                                    sessions: Vec::new(),
                                };
                                let _ = this.update(cx, |this, cx| {
                                    this.apply_indexed_startup_source(
                                        &provider, empty, source_ids, cx,
                                    );
                                });
                                applied = true;
                            }
                            Err(error) => failure = Some(error),
                        }
                    } else if snapshot.source_id.is_none() {
                        needs_first_import = true;
                    } else {
                        let _ = this.update(cx, |this, cx| {
                            this.apply_indexed_startup_snapshot(snapshot, cx);
                        });
                        applied = true;
                    }
                }
                Ok(StartupIndexSnapshot::Missing) => {
                    needs_first_import = true;
                }
                Ok(StartupIndexSnapshot::Incompatible) => {
                    failure = Some("搜索索引结构与当前版本不兼容".to_string());
                }
                Err(error) => {
                    failure = Some(error);
                }
            }

            if needs_first_import && failure.is_none() {
                let candidates: Vec<String> = match preferred_source.as_deref() {
                    Some(provider) if DEFAULT_PROVIDER_IDS.contains(&provider) => {
                        vec![provider.to_string()]
                    }
                    _ => DEFAULT_PROVIDER_IDS
                        .iter()
                        .map(|provider| provider.to_string())
                        .collect(),
                };
                let mut last_empty: Option<(String, Vec<SessionMeta>)> = None;
                for provider in candidates {
                    let provider_for_task = provider.clone();
                    let result = cx
                        .background_spawn(async move {
                            let sessions =
                                session_manager::scan_sessions_for_provider(&provider_for_task);
                            let sessions = search_index::try_filter_cleaned_sessions(sessions)?;
                            Ok::<_, String>((provider_for_task, sessions))
                        })
                        .await;
                    match result {
                        Ok((provider, sessions)) => {
                            if !sessions.is_empty() || preferred_source.is_some() {
                                let _ = this.update(cx, |this, cx| {
                                    this.apply_scanned_startup_source(&provider, sessions, cx);
                                });
                                applied = true;
                                break;
                            }
                            if last_empty.is_none() {
                                last_empty = Some((provider, sessions));
                            }
                        }
                        Err(error) => {
                            failure = Some(error);
                            if preferred_source.is_some() {
                                break;
                            }
                        }
                    }
                }
                if !applied {
                    if let Some((provider, sessions)) = last_empty {
                        let _ = this.update(cx, |this, cx| {
                            this.apply_scanned_startup_source(&provider, sessions, cx);
                        });
                        applied = true;
                        failure = None;
                    }
                }
            }

            if !applied {
                let error = failure.unwrap_or_else(|| "加载会话失败".to_string());
                let _ = this.update(cx, |this, cx| {
                    this.list_loading = false;
                    this.loading = false;
                    this.list_error = Some(error.clone());
                    this.index_status = Some(Err(error.clone()));
                    this.status = i18n::format(APP_T, "加载会话失败：{}", &[&error]).into();
                    cx.notify();
                });
                return;
            }

            let _ = this.update(cx, |this, cx| {
                this.start_background_sync(cx);
                cx.notify();
            });
        }));
    }

    fn start_background_sync(&mut self, cx: &mut Context<Self>) {
        // The first successful list can also come from a retry or source switch.
        if self.background_task.is_some() {
            return;
        }
        let registration = self.watcher_registration.take();
        self.background_task = Some(cx.spawn(async move |this, cx| {
            // Check fingerprints after registration to cover writes made while
            // loading the snapshot, without blocking the window on registration.
            if let Some(registration) = registration {
                registration.await;
            }
            let (provider_paths, result) = cx
                .background_spawn(async {
                    let paths = paths::list_provider_paths();
                    let result = search_index::migrate_index_on_startup().and_then(|()| {
                        let status = search_index::get_index_status()?;
                        let changes = search_index::has_index_changes()?;
                        let source_ids = search_index::list_indexed_source_ids()?;
                        Ok((status, changes.changed, source_ids))
                    });
                    (paths, result)
                })
                .await;
            let changed = this.update(cx, |this, cx| {
                this.provider_paths = provider_paths;
                if this.modal == Modal::Settings && this.settings_tab == SettingsTab::Overview {
                    this.overview_loading = false;
                }
                let (status, changed, source_ids) = match result {
                    Ok(result) => result,
                    Err(error) => {
                        this.report_startup_sync_error(error, cx);
                        return None;
                    }
                };
                perf::mark_values(
                    "index_ready",
                    &[
                        ("sessions", status.sessions_count as f64),
                        ("messages", status.messages_count as f64),
                    ],
                );
                this.set_startup_index_status(status, source_ids);
                cx.notify();
                Some(changed)
            });
            let Ok(Some(changed)) = changed else {
                return;
            };
            if changed {
                perf::mark("sync_started");
                let refresh = cx
                    .background_spawn(async { search_index::refresh_index() })
                    .await;
                match refresh {
                    Ok(result) => {
                        perf::mark_values(
                            "sync_completed",
                            &[
                                ("scanned", result.scanned_sessions as f64),
                                ("added", result.added_sessions as f64),
                                ("updated", result.updated_sessions as f64),
                                ("removed", result.removed_sessions as f64),
                            ],
                        );
                        let updated = cx
                            .background_spawn(async {
                                let status = search_index::get_index_status()?;
                                let source_ids = search_index::list_indexed_source_ids()?;
                                Ok::<_, String>((status, source_ids))
                            })
                            .await;
                        let _ = this.update(cx, |this, cx| match updated {
                            Ok((status, source_ids)) => {
                                this.set_startup_index_status(status, source_ids);
                            }
                            Err(error) => this.report_startup_sync_error(error, cx),
                        });
                    }
                    Err(error) => {
                        let _ = this.update(cx, |this, cx| {
                            this.report_startup_sync_error(error, cx);
                        });
                        return;
                    }
                }
            }

            // Any refresh committed while the snapshot was read (for example
            // by the watcher during startup) must win over that snapshot.
            let current = this
                .update(cx, |this, cx| {
                    if this.modal == Modal::Settings && this.settings_tab == SettingsTab::Sessions {
                        this.load_library(cx);
                    }
                    cx.notify();
                    if this.list_loading {
                        this.pending_list_reload = true;
                        return None;
                    }
                    this.pending_list_reload = false;
                    this.selected_source
                        .clone()
                        .map(|source| (source, this.list_gen))
                })
                .ok()
                .flatten();
            if let Some((provider, generation)) = current {
                let provider_for_task = provider.clone();
                let snapshot = cx
                    .background_spawn(async move {
                        search_index::load_indexed_source_snapshot(&provider_for_task)
                    })
                    .await;
                let _ = this.update(cx, |this, cx| {
                    if this.list_gen != generation
                        || this.selected_source.as_deref() != Some(provider.as_str())
                    {
                        return;
                    }
                    match snapshot {
                        Ok(Some(snapshot)) => {
                            this.apply_source_snapshot(snapshot, cx);
                            cx.notify();
                        }
                        Ok(None) => {}
                        Err(error) => this.report_startup_sync_error(error, cx),
                    }
                });
            }
        }));
    }

    fn set_startup_index_status(&mut self, status: SearchIndexStatus, source_ids: Vec<String>) {
        self.indexed_source_ids = source_ids;
        self.sync_status = if status.ready {
            i18n::format(
                APP_T,
                "索引就绪 · {} 个会话 · {} 条消息",
                &[&status.sessions_count, &status.messages_count],
            )
        } else {
            app_t("索引尚未建立").into()
        };
        self.index_status = Some(Ok(status));
    }

    fn report_startup_sync_error(&mut self, error: String, cx: &mut Context<Self>) {
        perf::mark("sync_failed");
        self.sync_status = i18n::format(APP_T, "索引同步失败：{}", &[&error]);
        self.index_status = Some(Err(error));
        cx.notify();
    }

    fn start_watcher(&mut self, cx: &mut Context<Self>) {
        self.watcher_registration = Some(cx.spawn(async move |this, cx| {
            let (tx, rx) = std::sync::mpsc::channel();
            let registered = cx
                .background_spawn(async move {
                    watcher::start_search_index_watcher(move |event| {
                        let _ = tx.send(event);
                    })
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                if let Err(error) = registered {
                    perf::mark("watcher_failed");
                    let message = i18n::format(APP_T, "文件监听启动失败：{}", &[&error]);
                    this.show_toast(message, true, cx);
                    return;
                }
                perf::mark("watcher_started");
                this.watcher_task = Some(cx.spawn(async move |this, cx| loop {
                    cx.background_executor().timer(Duration::from_millis(250)).await;
                    for event in rx.try_iter() {
                        if this.update(cx, |this, cx| this.on_watcher_event(event, cx)).is_err() {
                            return;
                        }
                    }
                }));
            });
        }));
    }

    pub(crate) fn on_watcher_event(&mut self, event: watcher::SearchIndexSyncEvent, cx: &mut Context<Self>) {
        match event.phase.as_str() {
            "refreshing" | "scanning" | "syncing" => {
                self.sync_status = localize_sync_message(
                    event.message
                        .as_deref()
                        .unwrap_or(app_t("正在同步索引…")),
                );
                cx.notify();
            }
            "error" => {
                let message = event
                    .message
                    .clone()
                    .unwrap_or_else(|| app_t("索引同步失败").to_string());
                self.sync_status = message.clone();
                self.index_status = Some(Err(message));
                cx.notify();
            }
            "updated" => {
                if let Some(status) = event.status.clone() {
                    self.index_status = Some(Ok(status));
                }
                self.sync_status = match (
                    event.added_sessions,
                    event.updated_sessions,
                    event.removed_sessions,
                ) {
                    (Some(added), Some(updated), Some(removed)) => i18n::format(
                        APP_T,
                        "已同步：新增 {} · 更新 {} · 移除 {}",
                        &[&added, &updated, &removed],
                    ),
                    _ => app_t("索引已同步").into(),
                };
                let changed = event.changed_sources.unwrap_or_default();
                let counts = (
                    event.added_sessions,
                    event.updated_sessions,
                    event.removed_sessions,
                );
                let known_zero = matches!(
                    counts,
                    (Some(added), Some(updated), Some(removed))
                        if added == 0 && updated == 0 && removed == 0
                );
                if !known_zero || !changed.is_empty() {
                    self.refresh_after_watcher(changed, cx);
                }
                cx.notify();
            }
            _ => {}
        }
    }

    fn apply_detail_messages(
        &mut self,
        messages: Vec<SessionMessage>,
        mermaid_sources: Vec<String>,
        cx: &mut Context<Self>,
    ) {
        if !mermaid_sources.is_empty() {
            let task = cx.spawn(async move |_this, cx| {
                cx.background_spawn(async move {
                    crate::ui::prewarm_mermaid_sources(&mermaid_sources);
                })
                .await;
            });
            task.detach();
        }
        let count = messages.len();
        let mut anchor = self.detail_scroll_position();
        {
            let mut previous = self.messages.lock().unwrap();
            if let Some(position) = anchor.as_mut().filter(|position| !position.at_bottom) {
                position.relocate(&previous, &messages);
            }
            *previous = messages;
        }
        self.message_count = count;
        self.rebuild_detail_transcript();
        let rows = self.detail_rows.as_slice();
        self.scroller.resize(rows.len());
        if let Some(anchor) = anchor {
            anchor.restore(&self.scroller, rows);
        } else {
            self.scroller.jump_to(0);
        }
        self.scroller.list.remeasure_items(0..rows.len());
        self.status = i18n::format(APP_T, "{} 条消息", &[&count]).into();
    }

    pub(crate) fn refresh_after_watcher(
        &mut self,
        changed: Vec<IndexedSourceRef>,
        cx: &mut Context<Self>,
    ) {
        let Some(provider) = self.selected_source.clone() else {
            return;
        };
        if !changed.is_empty() && !changed.iter().any(|source| source.provider_id == provider) {
            return;
        }
        if self.view == Screen::Detail && self.selected_session
            .and_then(|index| self.sessions.get(index))
            .is_some_and(|session| affects_detail(session, &changed))
        {
            self.refresh_detail(cx);
        }
        if self.list_loading {
            self.pending_list_reload = true;
        } else {
            self.spawn_load_source(provider, false, cx);
        }
    }

    fn refresh_detail(&mut self, cx: &mut Context<Self>) {
        if self.loading {
            self.pending_detail_refresh = true;
            return;
        }
        let Some(meta) = self.selected_session.and_then(|i| self.sessions.get(i)) else {
            return;
        };
        let provider = meta.provider_id.clone();
        let path = meta.source_path.clone();
        let generation = self.request_gen;
        self.detail_refresh_task = Some(cx.spawn(async move |this, cx| {
            let result = cx.background_spawn(async move {
                Transcript::load(&provider, &path, None)
            }).await;
            let _ = this.update(cx, |this, cx| {
                if this.request_gen != generation || this.view != Screen::Detail {
                    return;
                }
                match result {
                    Ok(detail) => {
                        this.error = None;
                        this.apply_detail_messages(detail.messages, detail.mermaid, cx);
                    }
                    Err(error) => {
                        this.sync_status = i18n::format(APP_T, "加载会话失败：{}", &[&error]);
                    }
                }
                cx.notify();
            });
        }));
    }

    pub(crate) fn rescan_sessions(&mut self, cx: &mut Context<Self>) {
        if self.list_loading {
            self.pending_list_reload = true;
        } else if let Some(provider) = self.selected_source.clone() {
            self.spawn_load_source(provider, false, cx);
        }
        self.status_task = Some(cx.spawn(async move |this, cx| {
            let (provider_paths, status) = cx
                .background_spawn(async {
                    (
                        paths::list_provider_paths(),
                        search_index::get_index_status().ok(),
                    )
                })
                .await;
            this.update(cx, |this, cx| {
                this.provider_paths = provider_paths;
                if let Some(status) = status {
                    this.index_status = Some(Ok(status));
                }
                if this.modal == Modal::Settings
                    && this.settings_tab == SettingsTab::Sessions
                {
                    this.load_library(cx);
                }
                cx.notify();
            })
            .ok();
        }));
    }

    pub(crate) fn reload_provider_after_path_change(
        &mut self,
        provider_id: String,
        cx: &mut Context<Self>,
    ) {
        cx.spawn(async move |this, cx| {
            let result = cx.background_spawn(async move {
                search_index::refresh_index_for_provider(&provider_id)
            }).await;
            let _ = this.update(cx, |this, cx| {
                if let Err(error) = result {
                    this.show_toast(i18n::format(APP_T, "索引初始化失败：{}", &[&error]), true, cx);
                }
                this.rescan_sessions(cx);
            });
        }).detach();
    }

    pub(crate) fn retry_list_load(&mut self, cx: &mut Context<Self>) {
        let provider = self
            .selected_source
            .clone()
            .unwrap_or_else(|| DEFAULT_PROVIDER_IDS[0].to_string());
        self.selected_source = Some(provider.clone());
        self.list_error = None;
        self.spawn_load_source(provider, true, cx);
        cx.notify();
    }

    pub(crate) fn source_ids(&self) -> Vec<String> {
        let mut ids: Vec<String> = self
            .sessions
            .iter()
            .map(|session| session.provider_id.clone())
            .chain(self.indexed_source_ids.iter().cloned())
            .collect::<std::collections::BTreeSet<_>>()
            .into_iter()
            .collect();
        ids.sort();
        ids
    }

    pub(crate) fn provider_ids(&self) -> Vec<String> {
        let mut ids: Vec<String> = if self.provider_paths.is_empty() {
            DEFAULT_PROVIDER_IDS
                .iter()
                .map(|id| id.to_string())
                .collect()
        } else {
            self.provider_paths
                .iter()
                .map(|path| path.provider_id.clone())
                .collect()
        };
        let mut seen = HashSet::new();
        ids.retain(|id| seen.insert(id.clone()));
        ids
    }

    pub(crate) fn provider_is_local(&self, provider_id: &str) -> bool {
        if let Some(path) = self
            .provider_paths
            .iter()
            .find(|path| path.provider_id == provider_id)
        {
            return path.exists && path.readable;
        }
        self.sessions
            .iter()
            .any(|session| session.provider_id == provider_id)
            || self
                .indexed_source_ids
                .iter()
                .any(|source| source == provider_id)
            || self
                .index_status
                .as_ref()
                .and_then(|result| result.as_ref().ok())
                .is_some_and(|status| {
                    status
                        .sources
                        .iter()
                        .any(|source| source.provider_id == provider_id && source.sessions_count > 0)
                })
    }

    pub(crate) fn source_options(&self) -> (Vec<String>, Vec<String>) {
        let mut primary = Vec::new();
        let mut other = Vec::new();
        for id in self.provider_ids() {
            let selected = self.selected_source.as_deref() == Some(id.as_str());
            if selected || self.provider_is_local(&id) {
                primary.push(id);
            } else {
                other.push(id);
            }
        }
        (primary, other)
    }

    pub(crate) fn normalize_selection(&mut self) {
        let ids = self.provider_ids();
        let current = self
            .selected_source
            .clone()
            .filter(|source| ids.iter().any(|id| id == source));
        let source = current
            .or_else(|| {
                ids.iter()
                    .find(|id| self.sessions.iter().any(|session| &session.provider_id == *id))
                    .cloned()
            })
            .or_else(|| ids.first().cloned())
            .unwrap_or_else(|| DEFAULT_PROVIDER_IDS[0].to_string());
        self.selected_source = Some(source);
        let groups = self.project_groups();
        if self
            .selected_project
            .as_deref()
            .is_some_and(|project| groups.iter().any(|(key, _, _)| key == project))
        {
            return;
        }
        self.selected_project = groups.first().map(|(key, _, _)| key.clone());
    }

    pub(crate) fn provider_name(&self, provider_id: &str) -> String {
        self.provider_paths
            .iter()
            .find(|path| path.provider_id == provider_id)
            .map(|path| path.name.clone())
            .unwrap_or_else(|| {
                match provider_id {
                    "claude" => "Claude Code",
                    "codex" => "Codex",
                    "gemini" => "Gemini CLI",
                    "openclaw" => "OpenClaw",
                    "opencode" => "OpenCode",
                    "pi" => "Pi",
                    "omp" => "omp",
                    "dsh" => "DeepSeek Harness",
                    "hermes" => "Hermes Agent",
                    "zcode" => "ZCode",
                    _ => return provider_id.to_string(),
                }
                .to_string()
            })
    }

    pub(crate) fn source_label(&self, source: Option<&str>) -> String {
        source
            .or(self.selected_source.as_deref())
            .map(|id| self.provider_name(id))
            .unwrap_or_else(|| self.provider_name(DEFAULT_PROVIDER_IDS[0]))
    }

    pub(crate) fn filtered_session_indices(&self) -> Vec<usize> {
        self.sessions
            .iter()
            .enumerate()
            .filter(|(_, meta)| {
                if let Some(source) = self.selected_source.as_deref() {
                    if meta.provider_id != source {
                        return false;
                    }
                }
                if let Some(project) = self.selected_project.as_deref() {
                    if project_key(meta).as_deref() != Some(project) {
                        return false;
                    }
                }
                true
            })
            .map(|(index, _)| index)
            .collect()
    }

    pub(crate) fn project_groups(&self) -> Vec<(String, String, usize)> {
        let mut counts: HashMap<String, usize> = HashMap::new();
        for meta in &self.sessions {
            if let Some(source) = self.selected_source.as_deref() {
                if meta.provider_id != source {
                    continue;
                }
            }
            if let Some(key) = project_key(meta) {
                *counts.entry(key).or_insert(0) += 1;
            }
        }
        let mut groups: Vec<(String, String, usize)> = counts
            .into_iter()
            .map(|(key, count)| {
                let label = if self.compact_project_paths {
                    base_name(&key)
                        .map(str::to_string)
                        .unwrap_or_else(|| key.clone())
                } else {
                    key.clone()
                };
                (key, label, count)
            })
            .collect();
        groups.sort_by(|a, b| {
            b.2.cmp(&a.2)
                .then_with(|| a.1.to_lowercase().cmp(&b.1.to_lowercase()))
        });
        groups
    }

    pub(crate) fn all_project_keys(&self) -> Vec<String> {
        cleanup_project_keys(&self.cleanup_project_options, &self.cleanup_providers, &self.cleanup_projects)
    }

    fn load_cleanup_projects(&mut self, cx: &mut Context<Self>) {
        self.cleanup_projects_loading = true;
        self.cleanup_projects_task = Some(cx.spawn(async move |this, cx| {
            let result = cx.background_spawn(async { search_index::history_cleanup_projects() }).await;
            let _ = this.update(cx, |this, cx| {
                this.cleanup_projects_loading = false;
                match result {
                    Ok(options) => this.cleanup_project_options = options,
                    Err(error) => this.cleanup_error = Some(error),
                }
                cx.notify();
            });
        }));
    }

    pub(crate) fn select_source(&mut self, source: String, cx: &mut Context<Self>) {
        if self.selected_source.as_deref() == Some(source.as_str()) {
            self.source_menu_open = false;
            self.source_other_expanded = false;
            cx.notify();
            return;
        }
        self.save_current_scroll();
        self.selected_source = Some(source.clone());
        self.selected_project = None;
        self.clear_selection();
        self.sessions.clear();
        self.source_menu_open = false;
        self.source_other_expanded = false;
        self.terminal_menu_open = false;
        self.view = Screen::List;
        self.list_view_limit = LIST_VIEW_PAGE_SIZE;
        self.save_ui();
        if self.library_provider != self.selected_source && self.library_offset != 0 {
            self.library_offset = 0;
        }
        self.spawn_load_source(source, true, cx);
        cx.notify();
    }

    pub(crate) fn select_project(&mut self, project: String, cx: &mut Context<Self>) {
        self.save_current_scroll();
        self.selected_project = Some(project);
        self.list_view_limit = LIST_VIEW_PAGE_SIZE;
        self.source_menu_open = false;
        self.source_other_expanded = false;
        self.view = Screen::List;
        self.terminal_menu_open = false;
        self.save_ui();
        cx.notify();
    }

    pub(crate) fn load_more_conversations(&mut self, cx: &mut Context<Self>) {
        self.list_view_limit = self.list_view_limit.saturating_add(LIST_VIEW_PAGE_SIZE);
        cx.notify();
    }

    pub(crate) fn navigate_projects(&mut self, delta: isize, cx: &mut Context<Self>) {
        let groups = self.project_groups();
        if groups.is_empty() {
            return;
        }
        self.save_current_scroll();
        let current = self
            .selected_project
            .as_ref()
            .and_then(|project| groups.iter().position(|(key, _, _)| key == project));
        let next = match (current, delta < 0) {
            (Some(index), false) => (index + 1).min(groups.len() - 1),
            (Some(index), true) => index.saturating_sub(1),
            (None, false) => 0,
            (None, true) => groups.len() - 1,
        };
        self.selected_project = Some(groups[next].0.clone());
        self.view = Screen::List;
        self.save_ui();
        cx.notify();
    }

    pub(crate) fn set_pane_layout(
        &mut self,
        layout: config::PaneLayout,
        cx: &mut Context<Self>,
    ) {
        if self.pane_layout == layout {
            return;
        }
        self.pane_layout = layout;
        self.save_ui();
        cx.notify();
    }

    pub(crate) fn toggle_sidebar(&mut self, cx: &mut Context<Self>) {
        self.sidebar_collapsed = !self.sidebar_collapsed;
        self.source_menu_open = false;
        self.source_other_expanded = false;
        self.save_ui();
        cx.notify();
    }

    pub(crate) fn open_conversation(&mut self, index: usize, cx: &mut Context<Self>) {
        self.open_conversation_at(index, None, cx);
    }

    fn open_conversation_at(&mut self, index: usize, seq: Option<usize>, cx: &mut Context<Self>) {
        perf::mark_values("conversation_click", &[("index", index as f64)]);
        self.view = Screen::Detail;
        self.modal = Modal::None;
        self.terminal_menu_open = false;
        self.select_session(index, seq, cx);
    }

    pub(crate) fn go_back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.save_current_scroll();
        self.view = Screen::List;
        self.terminal_menu_open = false;
        self.focus_handle.focus(window, cx);
        cx.notify();
    }

    fn detail_scroll_position(&self) -> Option<ConversationScrollPosition> {
        ConversationScrollPosition::capture(&self.scroller.list, &self.detail_rows)
    }

    fn save_current_scroll(&mut self) {
        if let (Some(key), Some(position)) = (self.current_session_key(), self.detail_scroll_position())
        {
            self.scroll_positions.insert(key, position);
        }
    }

    fn update_detail_filter(&mut self, cx: &mut Context<Self>) {
        let anchor = self.detail_scroll_position();
        self.rebuild_detail_rows_cache();
        let rows = self.detail_rows.as_slice();
        self.scroller.reset(rows.len());
        if let Some(anchor) = anchor {
            anchor.restore(&self.scroller, rows);
        }
        cx.notify();
    }

    pub(crate) fn jump_to_message(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some(row) = DetailRow::row_for_message(&self.detail_rows, index) else {
            return;
        };
        self.hit_marker.store(index, Ordering::Relaxed);
        self.scroller.jump_to(row);
        cx.notify();
    }

    pub(crate) fn toggle_hide_tool_calls(&mut self, cx: &mut Context<Self>) {
        self.hide_tool_calls = !self.hide_tool_calls;
        self.hide_tool_calls_flag
            .store(self.hide_tool_calls, Ordering::Relaxed);
        self.update_detail_filter(cx);
    }

    pub(crate) fn toggle_process_details(&mut self, cx: &mut Context<Self>) {
        self.show_process_details = !self.show_process_details;
        self.show_process_details_flag
            .store(self.show_process_details, Ordering::Relaxed);
        self.save_ui();
        self.update_detail_filter(cx);
    }

    pub(crate) fn toggle_detail_block(&mut self, key: String, cx: &mut Context<Self>) {
        if !self.expanded_detail_blocks.remove(&key) {
            self.expanded_detail_blocks.insert(key);
        }
        self.scroller.list.remeasure_items(0..self.detail_rows.len());
        cx.notify();
    }

    fn select_session(&mut self, index: usize, seq: Option<usize>, cx: &mut Context<Self>) {
        self.save_current_scroll();
        let Some(meta) = self.sessions.get(index) else {
            return;
        };
        self.pending_detail_refresh = false;
        self.detail_refresh_task = None;
        let source_path = meta.source_path.clone();
        let title = session_display_title(meta);
        let provider_id = meta.provider_id.clone();
        let terminal_command = meta.resume_command.as_ref().filter(|_| !meta.source_missing).cloned();
        perf::mark_label(
            "session_selected",
            "sample",
            &perf::session_sample_hash(&meta.provider_id, &meta.session_id),
        );
        self.selected_session = Some(index);
        self.request_gen += 1;
        let request_gen = self.request_gen;
        self.loading = true;
        self.error = None;
        self.terminal_menu_open = false;
        self.project_menu_open = false;
        self.expanded_detail_blocks.clear();
        self.hit_marker.store(usize::MAX, Ordering::Relaxed);
        self.messages.lock().unwrap().clear();
        self.message_count = 0;
        self.clear_detail_cache();
        self.scroller.reset(0);
        self.status = i18n::format(
            APP_T,
            "正在加载 {}…",
            &[&title],
        )
        .into();
        self.resume_targets.clear();
        self.selected_terminal = None;
        perf::mark("detail_load_started");
        cx.notify();

        self.terminal_task = terminal_command.map(|command| {
            let terminal_source = source_path.clone();
            let terminal_provider = provider_id.clone();
            cx.spawn(async move |this, cx| {
                let targets = cx.background_spawn(async move {
                    terminal::targets(&command, Some(Path::new(&terminal_source)))
                }).await;
                if targets.is_empty() {
                    return;
                }
                let active = this.update(cx, |this, cx| {
                    if this.request_gen != request_gen {
                        return false;
                    }
                    this.resume_targets = targets;
                    let preferred = this.resume_terminal_by_provider.get(&terminal_provider)
                        .or(this.resume_terminal.as_ref());
                    this.selected_terminal = preferred.and_then(|id| {
                        this.resume_targets.iter().find(|target| target.id() == id).copied()
                    }).or_else(|| this.resume_targets.first().copied());
                    cx.notify();
                    true
                });
                if !matches!(active, Ok(true)) {
                    return;
                }
                cx.background_executor().timer(Duration::from_millis(250)).await;
                cx.background_spawn(async { terminal::ensure_icons_loaded() }).await;
                let _ = this.update(cx, |this, cx| {
                    if this.request_gen == request_gen {
                        cx.notify();
                    }
                });
            })
        });
        self.load_task = Some(cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn(async move { Transcript::load(&provider_id, &source_path, seq) })
                .await;

            this.update(cx, |this, cx| {
                if this.request_gen != request_gen {
                    return;
                }
                this.loading = false;
                match result {
                    Ok(Transcript { mut messages, mermaid: mermaid_sources, jump }) => {
                        if !mermaid_sources.is_empty() {
                            let task = cx.spawn(async move |_this, cx| {
                                cx.background_spawn(async move {
                                    crate::ui::prewarm_mermaid_sources(&mermaid_sources);
                                })
                                .await;
                            });
                            task.detach();
                        }
                        let mut bulk = 0usize;
                        if let Some(count) = std::env::var("ACLIV_PROTO_BULK")
                            .ok()
                            .and_then(|value| value.parse::<usize>().ok())
                        {
                            bulk = count.min(20_000);
                            for offset in 0..bulk {
                                messages.push(SessionMessage::plain(
                                    if offset % 2 == 0 { "user".into() } else { "assistant".into() },
                                    format!(
                                        "### 压测消息 {}\n\n- 虚拟列表验证第 {} 条\n- 支持文本选择与复制\n\n```text\nstress message {}\n```",
                                        offset + 1,
                                        offset + 1,
                                        offset + 1
                                    ),
                                    Some(chrono::Utc::now().timestamp_millis()),
                                ));
                            }
                        }
                        let count = messages.len();
                        if let Some(meta) = this.selected_session.and_then(|i| this.sessions.get_mut(i)) {
                            meta.message_count = count as i64;
                        }
                        *this.messages.lock().unwrap() = messages;
                        this.message_count = count;
                        this.rebuild_detail_transcript();
                        let saved = this
                            .current_session_key()
                            .and_then(|key| this.scroll_positions.get(&key).copied());
                        let rows = this.detail_rows.as_slice();
                        this.scroller.reset(rows.len());
                        if let Some(row) = jump.and_then(|seq| DetailRow::row_for_message(rows, seq)) {
                            this.scroller.jump_to(row);
                        } else if let Some(saved) = saved {
                            saved.restore(&this.scroller, rows);
                        }
                        if let Some(seq) = jump {
                            if count > 0 {
                                this.hit_marker.store(seq.min(count - 1), Ordering::Relaxed);
                            }
                        }
                        this.status = if bulk > 0 {
                            i18n::format(
                                APP_T,
                                "{} 条消息（含 {} 条压测消息）",
                                &[&count, &bulk],
                            )
                            .into()
                        } else {
                            i18n::format(APP_T, "{} 条消息", &[&count]).into()
                        };
                        perf::mark_values(
                            "detail_messages_ready",
                            &[("messages", count as f64), ("bulk", bulk as f64)],
                        );
                        cx.notify();
                        if !this.demo_appended
                            && std::env::var_os("ACLIV_PROTO_DEMO").is_some()
                        {
                            this.demo_appended = true;
                            this.append_demo_message(cx);
                        }
                    }
                    Err(error) => {
                        this.error = Some(i18n::format(
                            APP_T,
                            "加载会话失败：{}",
                            &[&error],
                        ));
                        this.status = i18n::format(
                            APP_T,
                            "加载失败：{}",
                            &[&title],
                        )
                        .into();
                        cx.notify();
                    }
                }
                if std::mem::take(&mut this.pending_detail_refresh) && this.view == Screen::Detail {
                    this.refresh_detail(cx);
                }
            })
            .ok();
        }));
    }

    pub(crate) fn revert_selection(&mut self, cx: &mut Context<Self>) {
        if let Some(index) = self.selected_session {
            self.select_session(index, None, cx);
        }
    }

    pub(crate) fn launch_terminal(&mut self, target_id: String, remember: bool, cx: &mut Context<Self>) {
        if self.terminal_launching {
            return;
        }
        let Some(index) = self.selected_session else {
            return;
        };
        let Some(meta) = self.sessions.get(index).cloned() else {
            return;
        };
        let Some(command) = meta.resume_command.filter(|_| !meta.source_missing) else {
            self.show_toast(app_t("该会话没有恢复命令"), true, cx);
            return;
        };
        let Some(target) = self
            .resume_targets
            .iter()
            .find(|target| target.id() == target_id)
            .copied()
        else {
            return;
        };
        let target_name = target.name().to_string();
        let provider_id = meta.provider_id.clone();
        let source = meta.source_path.clone();
        let cwd = meta.cwd.or_else(|| (!meta.project.is_empty()).then_some(meta.project));
        self.terminal_launching = true;
        self.terminal_menu_open = false;
        self.status = i18n::format(
            APP_T,
            "正在通过 {} 打开终端…",
            &[&target_name],
        )
        .into();
        cx.notify();

        let provider_for_remember = provider_id;
        let target_for_remember = target_id.clone();
        let target_id_for_launch = target_id;
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn(async move {
                    terminal::launch(
                        &command,
                        Some(Path::new(&source)),
                        cwd.as_deref(),
                        &target_id_for_launch,
                    )
                })
                .await;
            this.update(cx, |this, cx| {
                this.terminal_launching = false;
                match result {
                    Ok(()) => {
                        this.resume_terminal = Some(target_for_remember.clone());
                        if remember {
                            this.resume_terminal_by_provider
                                .insert(provider_for_remember.clone(), target_for_remember.clone());
                        }
                        this.save_ui();
                        this.show_toast(
                            i18n::format(APP_T, "已在 {} 中打开", &[&target_name]),
                            false,
                            cx,
                        );
                    }
                    Err(error) => {
                        this.show_toast(
                            i18n::format(APP_T, "打开终端失败：{}", &[&error]),
                            true,
                            cx,
                        );
                    }
                }
                cx.notify();
            })
            .ok();
        }).detach();
    }

    pub(crate) fn copy_text(&mut self, text: impl Into<String>, toast: &str, cx: &mut Context<Self>) {
        let text = text.into();
        cx.write_to_clipboard(ClipboardItem::new_string(text));
        self.show_toast(toast.to_string(), false, cx);
    }

    pub(crate) fn open_folder(&mut self, path: String, cx: &mut Context<Self>) {
        match platform::open_in_file_explorer(&path) {
            Ok(()) => self.show_toast(
                i18n::format(
                    APP_T,
                    "已在{}中打开",
                    &[&platform::file_manager_name()],
                ),
                false,
                cx,
            ),
            Err(error) => self.show_toast(error, true, cx),
        }
    }

    pub(crate) fn toggle_theme(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.is_dark = !self.is_dark;
        let mode = if self.is_dark {
            ThemeMode::Dark
        } else {
            ThemeMode::Light
        };
        let _ = window;
        theme::apply(mode, cx);
        self.save_ui();
        cx.notify();
    }

    pub(crate) fn request_delete(&mut self, cx: &mut Context<Self>) {
        if self.deleting {
            return;
        }
        let Some(index) = self.selected_session else {
            return;
        };
        let Some(meta) = self.sessions.get(index) else {
            return;
        };
        if !can_delete_session(meta) {
            self.show_toast(app_t("该会话不支持删除"), true, cx);
            return;
        }
        self.confirm_action = Some(ConfirmAction::DeleteSession {
            target: SessionTarget::new(meta),
            title: session_display_title(meta),
            project: meta.project_name.clone(),
            index_only: meta.source_missing,
        });
        self.modal = Modal::Confirm;
        self.terminal_menu_open = false;
        cx.notify();
    }

    pub(crate) fn confirm_current_action(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(action) = self.confirm_action.take() else {
            return;
        };
        self.close_modal(window, cx);
        match action {
            ConfirmAction::DeleteSession { target, index_only, .. } => {
                self.execute_delete(target, index_only, cx);
            }
            ConfirmAction::Cleanup => self.execute_cleanup(cx),
        }
    }

    pub(crate) fn cancel_confirm(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.confirm_action = None;
        self.close_modal(window, cx);
    }

    fn execute_delete(&mut self, target: SessionTarget, index_only: bool, cx: &mut Context<Self>) {
        let current = self.selected_session.and_then(|i| self.sessions.get(i));
        if !current.is_some_and(|session| target.can_delete(session, index_only)) {
            self.show_toast(app_t("会话已发生变化，请重新选择"), true, cx);
            return;
        }
        self.deleting = true;
        self.status = app_t("正在删除会话…").into();
        cx.notify();
        cx.spawn(async move |this, cx| {
            let (target, result) = cx.background_spawn(async move {
                let result = target.delete(index_only);
                (target, result)
            }).await;
            let _ = this.update(cx, |this, cx| {
                this.deleting = false;
                match result {
                    Ok(true) => {
                        if this.selected_session.and_then(|i| this.sessions.get(i))
                            .is_some_and(|session| target.matches(session))
                        {
                            this.clear_selection();
                        }
                        this.show_toast(app_t("已删除会话"), false, cx);
                    }
                    Ok(false) => this.show_toast(app_t("会话已发生变化，请重新选择"), true, cx),
                    Err(error) => this.show_toast(
                        i18n::format(APP_T, "删除失败：{}", &[&error]), true, cx,
                    ),
                }
                this.rescan_sessions(cx);
            });
        }).detach();
    }

    pub(crate) fn open_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.modal = Modal::Search;
        self.source_menu_open = false;
        self.terminal_menu_open = false;
        self.search_gen += 1;
        self.search_query.clear();
        self.searched_query.clear();
        self.search_pending = false;
        self.search_range = SearchRange::All;
        self.search_sort = SearchSort::Relevance;
        self.search_all_providers = false;
        self.search_project_only = false;
        self.search_sort_menu_open = false;
        self.search_project_menu_open = false;
        self.search_entries = self.recent_search_entries();
        self.search_total_count = self.search_entries.len();
        self.search_selection = 0;
        self.search_input.update(cx, |state, cx| {
            state.set_value("", window, cx);
            state.focus(window, cx);
        });
        cx.notify();
    }

    pub(crate) fn close_modal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.modal = Modal::None;
        self.source_menu_open = false;
        self.terminal_menu_open = false;
        self.search_sort_menu_open = false;
        self.search_project_menu_open = false;
        self.settings_locale_menu_open = false;
        self.cleanup_picker = None;
        self.confirm_action = None;
        self.search_gen += 1;
        self.focus_handle.focus(window, cx);
        cx.notify();
    }

    pub(crate) fn open_settings(&mut self, cx: &mut Context<Self>) {
        self.modal = Modal::Settings;
        self.source_menu_open = false;
        self.terminal_menu_open = false;
        self.settings_tab = SettingsTab::General;
        self.cleanup_providers_open = false;
        self.cleanup_projects_open = false;
        self.overview_other_sources_expanded = false;
        self.provider_path_menu_open = None;
        self.provider_paths_other_expanded = false;
        self.library_provider_menu_open = false;
        self.library_project_menu_open = false;
        self.settings_locale_menu_open = false;
        self.cleanup_picker = None;
        self.cleanup_error = None;
        cx.notify();
    }

    pub(crate) fn set_settings_tab(&mut self, tab: SettingsTab, cx: &mut Context<Self>) {
        self.settings_tab = tab;
        self.confirm_mcp_reset = false;
        self.provider_path_menu_open = None;
        self.library_provider_menu_open = false;
        self.library_project_menu_open = false;
        self.settings_locale_menu_open = false;
        self.cleanup_picker = None;
        match tab {
            SettingsTab::Overview => self.load_overview(cx),
            SettingsTab::Mcp => match crate::mcp::auth::Auth::load() {
                Ok(auth) => self.mcp_auth = auth,
                Err(error) => {
                    self.mcp_auth = crate::mcp::auth::Auth::default();
                    self.show_toast(format!("MCP: {error}"), true, cx);
                }
            },
            SettingsTab::Sessions => {
                self.library_offset = 0;
                self.load_library(cx);
            }
            SettingsTab::Cleanup => {
                self.cleanup_error = None;
                if !self.cleanup_executing {
                    self.load_cleanup_projects(cx);
                }
            }
            _ => {}
        }
        cx.notify();
    }

    pub(crate) fn load_overview(&mut self, cx: &mut Context<Self>) {
        self.overview_gen += 1;
        let generation = self.overview_gen;
        self.overview_loading = true;
        self.overview_task = Some(cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn(async { search_index::get_index_status() })
                .await;
            this.update(cx, |this, cx| {
                if this.overview_gen != generation {
                    return;
                }
                this.overview_loading = false;
                this.index_status = Some(result);
                cx.notify();
            })
            .ok();
        }));
    }

    pub(crate) fn run_index_action(&mut self, kind: &'static str, cx: &mut Context<Self>) {
        if self.index_busy.is_some() {
            return;
        }
        self.index_busy = Some(match kind {
            "rebuild" => app_t("正在重建索引…").to_string(),
            _ => app_t("正在增量同步…").to_string(),
        });
        self.index_action_message = None;
        cx.notify();
        let selected_source = self.selected_source.clone();
        let list_generation = self.list_gen;
        self.rebuild_task = Some(cx.spawn(async move |this, cx| {
            let provider = selected_source.clone();
            let (result, status, snapshot, source_ids) = cx
                .background_spawn(async move {
                    let result = if kind == "rebuild" {
                        search_index::rebuild_index().map(|r| {
                            i18n::format(
                                APP_T,
                                "重建完成：{} 个会话，{} 条消息",
                                &[&r.indexed_sessions, &r.indexed_messages],
                            )
                        })
                    } else {
                        search_index::refresh_index().map(|r| {
                            i18n::format(
                                APP_T,
                                "同步完成：新增 {} · 更新 {} · 移除 {}",
                                &[&r.added_sessions, &r.updated_sessions, &r.removed_sessions],
                            )
                        })
                    };
                    let snapshot = provider
                        .as_deref()
                        .and_then(|provider| {
                            search_index::load_indexed_source_snapshot(provider)
                                .ok()
                                .flatten()
                        });
                    let status = search_index::get_index_status();
                    let source_ids = search_index::list_indexed_source_ids().unwrap_or_default();
                    (result, status, snapshot, source_ids)
                })
                .await;
            this.update(cx, |this, cx| {
                this.index_busy = None;
                let succeeded = result.is_ok();
                match result {
                    Ok(message) => {
                        this.index_action_message = Some((true, message.clone()));
                        this.show_toast(message, false, cx);
                    }
                    Err(error) => {
                        this.index_action_message = Some((false, error.clone()));
                        this.show_toast(
                            i18n::format(APP_T, "索引操作失败：{}", &[&error]),
                            true,
                            cx,
                        );
                    }
                }
                this.indexed_source_ids = source_ids;
                match status {
                    Ok(status) => {
                        this.sync_status = if status.ready {
                            i18n::format(
                                APP_T,
                                "索引就绪 · {} 个会话 · {} 条消息",
                                &[&status.sessions_count, &status.messages_count],
                            )
                        } else {
                            app_t("索引尚未建立").into()
                        };
                        this.index_status = Some(Ok(status));
                    }
                    Err(error) => {
                        this.index_status = Some(Err(error));
                    }
                }
                if this.list_loading && succeeded {
                    this.pending_list_reload = true;
                } else if this.list_gen == list_generation {
                    if let (Some(provider), Some(snapshot)) = (selected_source, snapshot) {
                        if this.selected_source.as_deref() == Some(provider.as_str()) {
                            this.list_error = None;
                            this.apply_source_snapshot(snapshot, cx);
                        }
                    }
                }
                if this.modal == Modal::Settings && this.settings_tab == SettingsTab::Sessions {
                    this.load_library(cx);
                }
                cx.notify();
            })
            .ok();
        }));
    }

    pub(crate) fn load_library(&mut self, cx: &mut Context<Self>) {
        self.library_gen += 1;
        let generation = self.library_gen;
        let provider = self.library_provider.clone();
        let project = self.library_project.clone();
        let offset = self.library_offset;
        self.library_loading = true;
        self.library_error = None;
        self.library_task = Some(cx.spawn(async move |this, cx| {
            let (page, projects) = cx
                .background_spawn(async move {
                    let page = search_index::list_indexed_sessions_page(
                        LIBRARY_PAGE_SIZE,
                        offset,
                        provider.as_deref(),
                        project.as_deref(),
                    );
                    let projects = search_index::list_indexed_projects(provider.as_deref());
                    (page, projects)
                })
                .await;
            this.update(cx, |this, cx| {
                if this.library_gen != generation {
                    return;
                }
                this.library_loading = false;
                match page {
                    Ok(page) => {
                        this.library_items = page.items;
                        this.library_total = page.total_count;
                        this.library_error = None;
                    }
                    Err(error) => {
                        this.library_items.clear();
                        this.library_total = 0;
                        this.library_error = Some(error);
                    }
                }
                match projects {
                    Ok(projects) => this.library_projects = projects,
                    Err(_) => {}
                }
                cx.notify();
            })
            .ok();
        }));
    }

    pub(crate) fn select_library_provider(
        &mut self,
        provider: Option<String>,
        cx: &mut Context<Self>,
    ) {
        self.library_provider = provider;
        self.library_project = None;
        self.library_offset = 0;
        self.library_provider_menu_open = false;
        self.library_project_menu_open = false;
        self.load_library(cx);
        cx.notify();
    }

    pub(crate) fn select_library_project(
        &mut self,
        project: Option<String>,
        cx: &mut Context<Self>,
    ) {
        self.library_project = project;
        self.library_offset = 0;
        self.library_provider_menu_open = false;
        self.library_project_menu_open = false;
        self.load_library(cx);
        cx.notify();
    }

    pub(crate) fn library_previous_page(&mut self, cx: &mut Context<Self>) {
        if !self.library_loading && self.library_offset >= LIBRARY_PAGE_SIZE {
            self.library_offset -= LIBRARY_PAGE_SIZE;
            self.load_library(cx);
        }
    }

    pub(crate) fn library_next_page(&mut self, cx: &mut Context<Self>) {
        if !self.library_loading
            && (self.library_offset + LIBRARY_PAGE_SIZE) < self.library_total as usize
        {
            self.library_offset += LIBRARY_PAGE_SIZE;
            self.load_library(cx);
        }
    }

    pub(crate) fn open_indexed_session(
        &mut self,
        item: IndexedSession,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let provider = item.provider_id.clone();
        self.selected_source = Some(provider.clone());
        self.selected_project = if item.project.trim().is_empty() {
            None
        } else {
            Some(item.project.clone())
        };
        let index = if let Some(index) = self.sessions.iter().position(|existing| {
            existing.provider_id == item.provider_id && existing.session_id == item.session_id
        }) {
            self.sessions[index] = item;
            index
        } else {
            self.sessions.push(item);
            self.sessions.len() - 1
        };
        self.close_modal(window, cx);
        self.open_conversation(index, cx);
        self.spawn_load_source(provider, false, cx);
    }

    pub(crate) fn open_provider_edit(
        &mut self,
        provider_id: String,
        name: String,
        path: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.edit_provider_id = Some(provider_id);
        self.edit_provider_name = name;
        self.edit_path_input.update(cx, |state, cx| {
            state.set_value(path, window, cx);
            state.focus(window, cx);
        });
        self.modal = Modal::ProviderEdit;
        cx.notify();
    }

    pub(crate) fn choose_provider_folder(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(folder) = platform::pick_folder() {
            self.edit_path_input.update(cx, |state, cx| {
                state.set_value(folder, window, cx);
                state.focus(window, cx);
            });
            cx.notify();
        }
    }

    pub(crate) fn save_provider_edit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(provider_id) = self.edit_provider_id.clone() else {
            return;
        };
        let path = self.edit_path_input.read(cx).value().trim().to_string();
        if path.is_empty() {
            self.show_toast(app_t("路径不能为空"), true, cx);
            return;
        }
        let provider_name = self.edit_provider_name.clone();
        let provider_for_refresh = provider_id.clone();
        self.close_modal(window, cx);
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn(async move { paths::set_provider_path(&provider_id, &path) })
                .await;
            this.update(cx, |this, cx| match result {
                Ok(_) => {
                    this.show_toast(
                        i18n::format(APP_T, "已保存 {} 的路径", &[&provider_name]),
                        false,
                        cx,
                    );
                    this.reload_provider_after_path_change(provider_for_refresh, cx);
                }
                Err(error) => {
                    this.show_toast(
                        i18n::format(APP_T, "保存路径失败：{}", &[&error]),
                        true,
                        cx,
                    );
                }
            })
            .ok();
        }).detach();
    }

    pub(crate) fn reset_provider_path(&mut self, provider_id: String, name: String, cx: &mut Context<Self>) {
        let provider_for_refresh = provider_id.clone();
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn(async move { paths::reset_provider_path(&provider_id) })
                .await;
            this.update(cx, |this, cx| match result {
                Ok(_) => {
                    this.show_toast(
                        i18n::format(APP_T, "已重置 {} 的路径", &[&name]),
                        false,
                        cx,
                    );
                    this.reload_provider_after_path_change(provider_for_refresh, cx);
                }
                Err(error) => {
                    this.show_toast(
                        i18n::format(APP_T, "重置路径失败：{}", &[&error]),
                        true,
                        cx,
                    );
                }
            })
            .ok();
        }).detach();
    }

    pub(crate) fn open_cleanup_calendar(
        &mut self,
        which: u8,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let raw = if which == 0 {
            self.cleanup_start_input.read(cx).value().to_string()
        } else {
            self.cleanup_end_input.read(cx).value().to_string()
        };
        let parsed = NaiveDate::parse_from_str(raw.trim(), "%Y-%m-%d").ok();
        let today = Local::now().date_naive();
        let initial = parsed.filter(|date| *date <= today).unwrap_or(today);
        self.cleanup_calendar_focus_date = Some(initial);
        self.cleanup_calendar_year = initial.year();
        self.cleanup_calendar_month = initial.month();
        self.cleanup_picker = Some(which);
        self.cleanup_calendar_focus.focus(window, cx);
        cx.notify();
    }

    pub(crate) fn close_cleanup_calendar(&mut self, cx: &mut Context<Self>) {
        self.cleanup_picker = None;
        self.cleanup_calendar_focus_date = None;
        cx.notify();
    }

    pub(crate) fn on_cleanup_calendar_key_down(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.cleanup_picker.is_none() {
            return;
        }
        let delta = match event.keystroke.key.as_str() {
            "left" => Some(-1),
            "right" => Some(1),
            "up" => Some(-7),
            "down" => Some(7),
            _ => None,
        };
        if let Some(delta) = delta {
            let today = Local::now().date_naive();
            let current = self
                .cleanup_calendar_focus_date
                .unwrap_or(today)
                .min(today);
            let next = current + chrono::Duration::days(delta);
            if next <= today {
                self.cleanup_calendar_focus_date = Some(next);
                self.cleanup_calendar_year = next.year();
                self.cleanup_calendar_month = next.month();
                cx.notify();
            }
            cx.stop_propagation();
        } else if matches!(event.keystroke.key.as_str(), "enter" | "space") {
            if let Some(date) = self.cleanup_calendar_focus_date {
                let today = Local::now().date_naive();
                if date <= today {
                    self.pick_cleanup_date(date, window, cx);
                }
            }
            cx.stop_propagation();
        } else if event.keystroke.key.as_str() == "escape" {
            self.close_cleanup_calendar(cx);
            self.focus_handle.focus(window, cx);
            cx.stop_propagation();
        }
    }

    pub(crate) fn step_cleanup_calendar(&mut self, delta: i32, cx: &mut Context<Self>) {
        let mut month = self.cleanup_calendar_month as i32 + delta;
        let mut year = self.cleanup_calendar_year;
        while month < 1 {
            month += 12;
            year -= 1;
        }
        while month > 12 {
            month -= 12;
            year += 1;
        }
        self.cleanup_calendar_year = year;
        self.cleanup_calendar_month = month as u32;
        cx.notify();
    }

    pub(crate) fn pick_cleanup_date(&mut self, date: NaiveDate, window: &mut Window, cx: &mut Context<Self>) {
        let Some(which) = self.cleanup_picker else {
            return;
        };
        let today = Local::now().date_naive();
        if date > today {
            return;
        }
        self.cleanup_calendar_focus_date = Some(date);
        let value = date.format("%Y-%m-%d").to_string();
        if which == 0 {
            let end = self.cleanup_end_input.read(cx).value().trim().to_string();
            let end_too_early = NaiveDate::parse_from_str(&end, "%Y-%m-%d")
                .ok()
                .is_some_and(|end| end < date);
            self.cleanup_start_input.update(cx, |state, cx| {
                state.set_value(value, window, cx);
            });
            if end_too_early {
                self.cleanup_end_input.update(cx, |state, cx| {
                    state.set_value(date.format("%Y-%m-%d").to_string(), window, cx);
                });
            }
        } else {
            let start = self.cleanup_start_input.read(cx).value().trim().to_string();
            let start_too_late = NaiveDate::parse_from_str(&start, "%Y-%m-%d")
                .ok()
                .is_some_and(|start| start > date);
            self.cleanup_end_input.update(cx, |state, cx| {
                state.set_value(value, window, cx);
            });
            if start_too_late {
                self.cleanup_start_input.update(cx, |state, cx| {
                    state.set_value(date.format("%Y-%m-%d").to_string(), window, cx);
                });
            }
        }
        self.cleanup_picker = None;
        self.cleanup_calendar_focus_date = None;
        self.reset_cleanup_preview();
        cx.notify();
    }

    pub(crate) fn clear_cleanup_date(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(which) = self.cleanup_picker else {
            return;
        };
        if which == 0 {
            self.cleanup_start_input.update(cx, |state, cx| {
                state.set_value("", window, cx);
            });
        } else {
            self.cleanup_end_input.update(cx, |state, cx| {
                state.set_value("", window, cx);
            });
        }
        self.reset_cleanup_preview();
        cx.notify();
    }

    pub(crate) fn reset_cleanup_preview(&mut self) {
        self.cleanup_gen += 1;
        self.cleanup_scan_task = None;
        self.cleanup_scanning = false;
        self.cleanup_scan = None;
        self.cleanup_selected.clear();
        self.cleanup_expanded.clear();
        self.cleanup_only_selected = false;
        self.cleanup_result = None;
        self.cleanup_error = None;
    }

    pub(crate) fn scan_cleanup(&mut self, cx: &mut Context<Self>) {
        if self.cleanup_scanning || self.cleanup_executing {
            return;
        }
        let preset = self.cleanup_preset.clone();
        let start_date = self.cleanup_start_input.read(cx).value().trim().to_string();
        let end_date = self.cleanup_end_input.read(cx).value().trim().to_string();
        if preset == "custom" {
            let today = Local::now().date_naive();
            let parsed_end = NaiveDate::parse_from_str(&end_date, "%Y-%m-%d").ok();
            if end_date.is_empty() || parsed_end.is_none() {
                self.cleanup_error = Some(app_t("请选择结束日期（YYYY-MM-DD）").into());
                cx.notify();
                return;
            }
            if parsed_end.is_some_and(|end| end > today) {
                self.cleanup_error = Some(app_t("结束日期不能晚于今天").into());
                cx.notify();
                return;
            }
        }
        let provider_ids: Vec<String> = self.cleanup_providers.iter().cloned().collect();
        let project_paths: Vec<String> = self.cleanup_projects.iter().cloned().collect();
        let request = HistoryCleanupScanRequest {
            preset: Some(preset.clone()),
            start_date: (preset == "custom").then_some(start_date),
            end_date: (preset == "custom").then_some(end_date),
            provider_ids,
            project_paths,
        };
        self.reset_cleanup_preview();
        let generation = self.cleanup_gen;
        self.cleanup_scanning = true;
        self.cleanup_picker = None;
        cx.notify();
        self.cleanup_scan_task = Some(cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn(async move { search_index::scan_history_cleanup(request) })
                .await;
            this.update(cx, |this, cx| {
                if this.cleanup_gen != generation {
                    return;
                }
                this.cleanup_scanning = false;
                match result {
                    Ok(scan) => {
                        this.cleanup_scan = Some(scan);
                        this.cleanup_only_selected = false;
                    }
                    Err(error) => {
                        this.cleanup_scan = None;
                        this.cleanup_error = Some(error);
                    }
                }
                cx.notify();
            })
            .ok();
        }));
    }

    pub(crate) fn toggle_cleanup_expanded(&mut self, id: String, cx: &mut Context<Self>) {
        if !self.cleanup_expanded.remove(&id) {
            self.cleanup_expanded.insert(id);
        }
        cx.notify();
    }

    pub(crate) fn toggle_cleanup_candidate(&mut self, id: String, cx: &mut Context<Self>) {
        let Some(scan) = &self.cleanup_scan else {
            return;
        };
        let Some(candidate) = scan.candidates.iter().find(|candidate| candidate.id == id) else {
            return;
        };
        if !cleanup_can_select(candidate, self.cleanup_delete_files) {
            return;
        }
        if !self.cleanup_selected.remove(&id) {
            self.cleanup_selected.insert(id);
        }
        cx.notify();
    }

    pub(crate) fn cleanup_select_all(&mut self, cx: &mut Context<Self>) {
        let Some(scan) = &self.cleanup_scan else {
            return;
        };
        let ids: Vec<String> = scan
            .candidates
            .iter()
            .filter(|candidate| {
                candidate.category != "local_only"
                    && cleanup_can_select(candidate, self.cleanup_delete_files)
            })
            .map(|candidate| candidate.id.clone())
            .collect();
        self.cleanup_selected.extend(ids);
        cx.notify();
    }

    pub(crate) fn cleanup_clear_selection(&mut self, cx: &mut Context<Self>) {
        self.cleanup_selected.clear();
        cx.notify();
    }

    pub(crate) fn request_cleanup_execute(&mut self, cx: &mut Context<Self>) {
        if self.cleanup_selected.is_empty() || self.cleanup_executing || self.cleanup_scanning {
            return;
        }
        let Some(scan) = &self.cleanup_scan else {
            return;
        };
        let selected: Vec<&HistoryCleanupCandidate> = scan
            .candidates
            .iter()
            .filter(|candidate| self.cleanup_selected.contains(&candidate.id))
            .collect();
        let dependencies_ready = cleanup_dependency_ready(&scan.candidates, &self.cleanup_selected);
        let files_supported = selected.iter().all(|candidate| {
            !self.cleanup_delete_files || !candidate.has_local || candidate.file_delete_supported
        });
        if !dependencies_ready || !files_supported {
            self.show_toast(
                app_t("所选会话不满足清理条件，请检查依赖与文件删除限制"),
                true,
                cx,
            );
            return;
        }
        self.confirm_action = Some(ConfirmAction::Cleanup);
        self.modal = Modal::Confirm;
        cx.notify();
    }

    pub(crate) fn execute_cleanup(&mut self, cx: &mut Context<Self>) {
        if self.cleanup_executing || self.cleanup_scanning {
            return;
        }
        let Some(scan) = &self.cleanup_scan else {
            return;
        };
        let selected_ids: Vec<String> = self
            .cleanup_selected
            .iter()
            .filter(|id| scan.candidates.iter().any(|candidate| &candidate.id == *id))
            .cloned()
            .collect();
        if selected_ids.is_empty() {
            return;
        }
        let request = HistoryCleanupExecuteRequest {
            scan_token: scan.scan_token.clone(),
            delete_files: self.cleanup_delete_files,
            selected_ids,
        };
        self.cleanup_executing = true;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn(async move { search_index::execute_history_cleanup(request) })
                .await;
            this.update(cx, |this, cx| {
                this.cleanup_executing = false;
                match result {
                    Ok(result) => {
                        let summary = i18n::format(
                            APP_T,
                            "清理完成：{} 项成功，{} 项失败，删除 {} 条消息，{} 个文件",
                            &[
                                &result.completed_items,
                                &result.failed_items,
                                &result.deleted_messages,
                                &result.deleted_files,
                            ],
                        );
                        this.cleanup_result = Some(result);
                        this.cleanup_scan = None;
                        this.cleanup_selected.clear();
                        this.cleanup_expanded.clear();
                        this.cleanup_only_selected = false;
                        this.show_toast(summary, false, cx);
                        this.rescan_sessions(cx);
                    }
                    Err(error) => {
                        this.cleanup_error = Some(error.clone());
                        this.show_toast(
                            i18n::format(APP_T, "清理失败：{}", &[&error]),
                            true,
                            cx,
                        );
                    }
                }
                cx.notify();
            })
            .ok();
        }).detach();
    }

    pub(crate) fn on_search_event(
        &mut self,
        _: &Entity<InputState>,
        event: &InputEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.modal != Modal::Search {
            return;
        }
        match event {
            InputEvent::Change => {
                let query = self.search_input.read(cx).value().to_string();
                self.update_search_query(query, cx);
            }
            InputEvent::PressEnter { .. } => {
                let selection = self.search_selection;
                self.activate_search_entry(selection, window, cx);
            }
            _ => {}
        }
    }

    pub(crate) fn search_since_ts(&self) -> Option<i64> {
        self.search_range.since_ts()
    }

    pub(crate) fn in_search_scope(&self, meta: &IndexedSession, since: Option<i64>) -> bool {
        if !self.search_all_providers {
            if let Some(source) = self.selected_source.as_deref() {
                if meta.provider_id != source {
                    return false;
                }
            }
        }
        if self.search_project_only {
            if let Some(project) = self.selected_project.as_deref() {
                if project_key(meta).as_deref() != Some(project) {
                    return false;
                }
            }
        }
        if let Some(since) = since {
            if meta.last_active_at.or(meta.created_at).unwrap_or(0) < since {
                return false;
            }
        }
        true
    }

    pub(crate) fn search_entry_from_session(&self, meta: &IndexedSession) -> SearchEntry {
        SearchEntry {
            provider_id: meta.provider_id.clone(),
            session_id: meta.session_id.clone(),
            source_path: meta.source_path.clone(),
            title: session_display_title(meta),
            project: project_key(meta).unwrap_or_default(),
            timestamp: meta.last_active_at.or(meta.created_at),
            snippet: if meta.provider_id == "hermes" {
                meta.summary
                    .as_deref()
                    .map(str::trim)
                    .filter(|value| !value.is_empty())
                    .map(str::to_string)
            } else {
                None
            },
            seq: None,
        }
    }

    pub(crate) fn recent_search_entries(&self) -> Vec<SearchEntry> {
        let since = self.search_since_ts();
        self.sessions
            .iter()
            .filter(|meta| self.in_search_scope(meta, since))
            .take(4)
            .map(|meta| self.search_entry_from_session(meta))
            .collect()
    }

    pub(crate) fn metadata_search_entries(&self, query: &str) -> Vec<SearchEntry> {
        let needle = query.to_lowercase();
        let contains = |field: &str| field.to_lowercase().contains(&needle);
        let since = self.search_since_ts();
        let mut entries: Vec<SearchEntry> = self
            .sessions
            .iter()
            .filter(|meta| {
                self.in_search_scope(meta, since)
                    && (contains(&meta.session_id)
                        || (meta.provider_id == "hermes"
                            && contains(&display_session_id(
                                &meta.provider_id,
                                &meta.session_id,
                                &meta.source_path,
                            )))
                        || contains(&session_display_title(meta))
                        || meta.summary.as_deref().is_some_and(contains)
                        || project_key(meta).as_deref().is_some_and(contains))
            })
            .map(|meta| self.search_entry_from_session(meta))
            .collect();
        if self.search_sort == SearchSort::Recent {
            entries.sort_by(|a, b| b.timestamp.unwrap_or(0).cmp(&a.timestamp.unwrap_or(0)));
        }
        entries.truncate(SEARCH_RESULT_LIMIT);
        entries
    }

    pub(crate) fn update_search_query(&mut self, query: String, cx: &mut Context<Self>) {
        self.search_query = query;
        let trimmed = self.search_query.trim().to_string();
        self.search_gen += 1;
        let generation = self.search_gen;
        self.search_selection = 0;

        if trimmed.is_empty() {
            self.search_entries = self.recent_search_entries();
            self.search_total_count = self.search_entries.len();
            self.search_pending = false;
            self.searched_query.clear();
            cx.notify();
            return;
        }

        self.search_entries.clear();
        self.search_total_count = 0;
        self.search_pending = true;
        self.searched_query = trimmed.clone();
        cx.notify();

        let provider = if self.search_all_providers {
            None
        } else {
            self.selected_source.clone()
        };
        let since = self.search_since_ts();
        let project = if self.search_project_only {
            self.selected_project.clone()
        } else {
            None
        };
        let sort = self.search_sort.api_value();
        let fallback = self.metadata_search_entries(&trimmed);
        let query_snapshot = trimmed.clone();

        self.search_task = Some(cx.spawn(async move |this, cx| {
            let (entries, total) = cx
                .background_spawn(async move {
                    std::thread::sleep(Duration::from_millis(180));
                    match search_index::search_content(
                        &query_snapshot,
                        SEARCH_RESULT_LIMIT,
                        provider.as_deref(),
                        since,
                        project.as_deref(),
                        Some(sort),
                    ) {
                        Ok(result) => {
                            let entries = result
                                .hits
                                .into_iter()
                                .map(search_entry_from_hit)
                                .collect::<Vec<_>>();
                            let total = result.total_count.max(0) as usize;
                            (entries, total)
                        }
                        Err(_) => {
                            let total = fallback.len();
                            (fallback, total)
                        }
                    }
                })
                .await;

            this.update(cx, |this, cx| {
                if this.search_gen != generation
                    || this.modal != Modal::Search
                    || this.search_query.trim() != trimmed
                {
                    return;
                }
                this.search_pending = false;
                this.search_entries = entries;
                this.search_total_count = total;
                this.search_selection = 0;
                cx.notify();
            })
            .ok();
        }));
    }

    pub(crate) fn refresh_search(
        &mut self,
        value: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let query = value.unwrap_or_else(|| self.search_input.read(cx).value().to_string());
        self.update_search_query(query, cx);
        self.search_input
            .update(cx, |state, cx| state.focus(window, cx));
    }

    pub(crate) fn set_search_range(
        &mut self,
        range: SearchRange,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.search_range = range;
        self.refresh_search(None, window, cx);
    }

    pub(crate) fn select_search_sort(
        &mut self,
        sort: SearchSort,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.search_sort_menu_open = false;
        self.search_project_menu_open = false;
        if self.search_sort != sort {
            self.search_sort = sort;
            self.refresh_search(None, window, cx);
        } else {
            self.search_input
                .update(cx, |state, cx| state.focus(window, cx));
            cx.notify();
        }
    }

    pub(crate) fn toggle_search_all_providers(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.search_sort_menu_open = false;
        self.search_project_menu_open = false;
        if self.selected_source.is_some() {
            self.search_all_providers = !self.search_all_providers;
            self.refresh_search(None, window, cx);
        } else {
            self.search_input
                .update(cx, |state, cx| state.focus(window, cx));
            cx.notify();
        }
    }

    pub(crate) fn select_search_project_only(
        &mut self,
        project_only: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.search_sort_menu_open = false;
        self.search_project_menu_open = false;
        if self.search_project_only != project_only {
            self.search_project_only = project_only;
            self.refresh_search(None, window, cx);
        } else {
            self.search_input
                .update(cx, |state, cx| state.focus(window, cx));
            cx.notify();
        }
    }

    pub(crate) fn move_search_selection(&mut self, delta: isize, cx: &mut Context<Self>) {
        if self.search_entries.is_empty() {
            return;
        }
        let len = self.search_entries.len() as isize;
        let current = self.search_selection as isize;
        self.search_selection = ((current + delta).rem_euclid(len)) as usize;
        cx.notify();
    }

    pub(crate) fn activate_search_entry(
        &mut self,
        selection: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(entry) = self.search_entries.get(selection).cloned() else {
            return;
        };
        self.close_modal(window, cx);
        self.selected_source = Some(entry.provider_id.clone());
        self.selected_project = (!entry.project.trim().is_empty()).then(|| entry.project.clone());
        if let Some(index) = entry.position(&self.sessions) {
            self.open_conversation_at(index, entry.seq, cx);
        } else {
            self.save_current_scroll();
            self.clear_selection();
            self.sessions.clear();
            self.list_view_limit = LIST_VIEW_PAGE_SIZE;
            self.load_source(entry.provider_id.clone(), true, Some(entry), cx);
            cx.notify();
        }
    }

    pub(crate) fn append_demo_message(&mut self, cx: &mut Context<Self>) {
        if self.selected_session.is_none() {
            return;
        }
        {
            let mut messages = self.messages.lock().unwrap();
            let index = messages.len();
            messages.push(SessionMessage::plain(
                "assistant".into(),
                format!(
                    "## 模拟追加消息 #{}\n\n- 用于验证 `追加消息` 与尾部跟随\n- 时间：{}\n\n```rust\nfn appended() {{\n    println!(\"message #{}\");\n}}\n```\n\n```mermaid\nflowchart LR\n  A[原始消息] --> B[Markdown 解析]\n  B --> C[虚拟列表]\n  C --> D[GPUI 原生渲染]\n```\n\n| 列 A | 列 B |\n| --- | --- |\n| 追加 | 动态高度 |",
                    index + 1,
                    Local::now().format("%H:%M:%S"),
                    index + 1
                ),
                Some(chrono::Utc::now().timestamp_millis()),
            ));
        }
        self.message_count += 1;
        self.rebuild_detail_transcript();
        self.scroller.resize(self.detail_rows.len());
        cx.notify();
    }

    pub(crate) fn on_open_search_action(
        &mut self,
        _: &OpenSearch,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open_search(window, cx);
    }

    pub(crate) fn on_open_settings_action(
        &mut self,
        _: &OpenSettings,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open_settings(cx);
    }

    pub(crate) fn on_close_modal_action(
        &mut self,
        _: &CloseModal,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.modal != Modal::None {
            if self.modal == Modal::Confirm {
                self.cancel_confirm(window, cx);
            } else {
                self.close_modal(window, cx);
            }
        }
    }

    pub(crate) fn on_select_previous(&mut self, _: &SelectPrevious, _: &mut Window, cx: &mut Context<Self>) {
        if self.modal == Modal::Search {
            self.move_search_selection(-1, cx);
        }
    }

    pub(crate) fn on_select_next(&mut self, _: &SelectNext, _: &mut Window, cx: &mut Context<Self>) {
        if self.modal == Modal::Search {
            self.move_search_selection(1, cx);
        }
    }

    pub(crate) fn on_toggle_sidebar_action(
        &mut self,
        _: &ToggleSidebar,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.toggle_sidebar(cx);
    }

    pub(crate) fn check_updates(&mut self, cx: &mut Context<Self>) {
        if matches!(
            self.update_state,
            UpdateUiState::Checking | UpdateUiState::Downloading(_, _) | UpdateUiState::Ready(_)
        ) {
            return;
        }
        self.update_state = UpdateUiState::Checking;
        cx.notify();
        self.update_task = Some(cx.spawn(async move |this, cx| {
            let result = cx
                .background_spawn(async move { update::check(env!("CARGO_PKG_VERSION")) })
                .await;
            this.update(cx, |this, cx| {
                this.update_state = match result {
                    Ok(update::CheckResult::UpToDate { latest, .. }) => {
                        UpdateUiState::Current(latest)
                    }
                    Ok(update::CheckResult::Available(info)) => UpdateUiState::Available(info),
                    Err(err) => UpdateUiState::Error {
                        stage: app_t("检查更新"),
                        message: err.to_string(),
                        retry: None,
                    },
                };
                cx.notify();
            })
            .ok();
        }));
    }

    pub(crate) fn install_update(&mut self, cx: &mut Context<Self>) {
        let info = match &self.update_state {
            UpdateUiState::Available(info) => Some(info.clone()),
            UpdateUiState::Error {
                retry: Some(info), ..
            } => Some(info.clone()),
            _ => None,
        };
        let Some(info) = info else {
            return;
        };
        self.begin_install_update(info, cx);
    }

    pub(crate) fn begin_install_update(&mut self, info: update::UpdateInfo, cx: &mut Context<Self>) {
        if matches!(self.update_state, UpdateUiState::Downloading(_, _)) {
            return;
        }
        let progress = Arc::new(AtomicU64::new(0));
        let done = Arc::new(AtomicBool::new(false));
        self.update_state = UpdateUiState::Downloading(info.clone(), 0);
        cx.notify();

        let poll_progress = Arc::clone(&progress);
        let poll_done = Arc::clone(&done);
        self.update_poll_task = Some(cx.spawn(async move |this, cx| loop {
            cx.background_spawn(async {
                std::thread::sleep(Duration::from_millis(150));
            })
            .await;
            if poll_done.load(Ordering::Relaxed) {
                break;
            }
            let downloaded = poll_progress.load(Ordering::Relaxed);
            if this
                .update(cx, |this, cx| {
                    if let UpdateUiState::Downloading(_, current) = &mut this.update_state {
                        if *current != downloaded {
                            *current = downloaded;
                            cx.notify();
                        }
                    }
                })
                .is_err()
            {
                break;
            }
        }));

        let task_progress = Arc::clone(&progress);
        let task_done = Arc::clone(&done);
        self.update_task = Some(cx.spawn(async move |this, cx| {
            let task_info = info.clone();
            let result = cx
                .background_spawn(async move {
                    let outcome = update::download_and_stage(&task_info, &task_progress);
                    task_done.store(true, Ordering::Relaxed);
                    outcome
                })
                .await;
            this.update(cx, |this, cx| {
                this.update_state = match result {
                    Ok(staged) => UpdateUiState::Ready(staged),
                    Err(err) => UpdateUiState::Error {
                        stage: app_t("下载/校验"),
                        message: err.to_string(),
                        retry: Some(info.clone()),
                    },
                };
                cx.notify();
            })
            .ok();
        }));
    }

    pub(crate) fn restart_for_update(&mut self, cx: &mut Context<Self>) {
        let UpdateUiState::Ready(staged) = self.update_state.clone() else {
            return;
        };
        match update::schedule_install_and_quit(&staged) {
            Ok(()) => cx.quit(),
            Err(err) => {
                self.update_state = UpdateUiState::Error {
                    stage: app_t("安装"),
                    message: err.to_string(),
                    retry: None,
                };
                cx.notify();
            }
        }
    }

    pub(crate) fn on_open_mermaid_action(
        &mut self,
        action: &OpenMermaid,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let viewport = window.viewport_size();
        let viewport_width = (viewport.width.as_f32() * 0.90).min(1400.0);
        let viewport_height = (viewport.height.as_f32() * 0.78).min(820.0);
        self.mermaid_zoom = Some(MermaidZoom {
            source: action.source.to_string(),
            scale: mermaid_fit_scale(
                &action.source,
                viewport_width,
                viewport_height,
            ),
        });
        self.modal = Modal::Mermaid;
        cx.notify();
    }

    pub(crate) fn on_root_key_down(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        if self.modal != Modal::None || self.view != Screen::List {
            return;
        }
        let keystroke = &event.keystroke;
        if keystroke.modifiers.platform || keystroke.modifiers.control || keystroke.modifiers.alt {
            return;
        }
        match keystroke.key.as_str() {
            "j" | "down" => {
                self.navigate_projects(1, cx);
                cx.stop_propagation();
            }
            "k" | "up" => {
                self.navigate_projects(-1, cx);
                cx.stop_propagation();
            }
            _ => {}
        }
    }

    pub(crate) fn on_modal_key_down(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event.keystroke.key.as_str() {
            "escape" => {
                if self.modal == Modal::Confirm {
                    self.cancel_confirm(window, cx);
                } else if self.modal != Modal::None {
                    self.close_modal(window, cx);
                }
                cx.stop_propagation();
            }
            "up" if self.modal == Modal::Search => {
                self.move_search_selection(-1, cx);
                cx.stop_propagation();
            }
            "down" if self.modal == Modal::Search => {
                self.move_search_selection(1, cx);
                cx.stop_propagation();
            }
            _ => {}
        }
    }
}


pub(crate) fn search_entry_from_hit(hit: SearchFragmentHit) -> SearchEntry {
    SearchEntry {
        provider_id: hit.provider_id,
        session_id: hit.session_id,
        source_path: hit.source_path,
        title: if hit.session_title.trim().is_empty() {
            app_t("未命名会话").into()
        } else {
            hit.session_title
        },
        project: hit.project,
        timestamp: hit.message_timestamp.or(hit.last_active_at),
        snippet: Some(hit.snippet),
        seq: usize::try_from(hit.seq).ok(),
    }
}

fn affects_detail(session: &IndexedSession, changed: &[IndexedSourceRef]) -> bool {
    changed.is_empty() || changed.iter().any(|source| {
        source.provider_id == session.provider_id && source.source_path == session.source_path
    })
}

impl SearchEntry {
    fn position(&self, sessions: &[IndexedSession]) -> Option<usize> {
        sessions.iter().position(|session| {
            session.provider_id == self.provider_id && session.session_id == self.session_id
                && session.source_path == self.source_path
        })
    }
}

fn cleanup_project_keys(
    options: &HashMap<String, HashSet<String>>,
    providers: &HashSet<String>,
    selected: &HashSet<String>,
) -> Vec<String> {
    // Keep prior choices removable. Dropping the last one would silently select all projects.
    options.iter()
        .filter(|(provider, _)| providers.is_empty() || providers.contains(*provider))
        .flat_map(|(_, paths)| paths)
        .chain(selected)
        .collect::<std::collections::BTreeSet<_>>()
        .into_iter().cloned().collect()
}

pub(crate) fn cleanup_can_select(
    candidate: &search_index::HistoryCleanupCandidate,
    delete_files: bool,
) -> bool {
    if candidate.category == "unconfirmed" || candidate.skip_reason.is_some() {
        return false;
    }
    if delete_files {
        if candidate.has_local {
            candidate.selectable_files && candidate.file_delete_supported
        } else {
            candidate.selectable_index
        }
    } else {
        candidate.selectable_index
    }
}

pub(crate) fn cleanup_dependency_ready(
    candidates: &[search_index::HistoryCleanupCandidate],
    selected: &HashSet<String>,
) -> bool {
    candidates
        .iter()
        .filter(|candidate| selected.contains(&candidate.id))
        .all(|candidate| {
            candidate
                .dependencies
                .iter()
                .all(|dependency| selected.contains(dependency))
        })
}

pub(crate) fn can_delete_session(meta: &IndexedSession) -> bool {
    if meta.source_missing {
        return true;
    }
    if meta.provider_id == "hermes" || meta.provider_id == "zcode" {
        return false;
    }
    let database_backed = (meta.provider_id == "opencode" || meta.provider_id == "openclaw")
        && meta.source_path.contains('#');
    !database_backed
}

pub(crate) fn project_key(meta: &IndexedSession) -> Option<String> {
    if meta.project.trim().is_empty() {
        meta.cwd.clone().filter(|value| !value.trim().is_empty())
    } else {
        Some(meta.project.clone())
    }
}

pub(crate) fn strip_mark_tags(value: &str) -> String {
    value
        .replace("<mark>", "")
        .replace("</mark>", "")
        .replace('\n', " ")
}

pub(crate) fn display_session_id<'a>(
    provider: &str,
    session_id: &'a str,
    source_path: &'a str,
) -> std::borrow::Cow<'a, str> {
    if provider == "hermes" {
        if let Some((_, suffix)) = source_path.rsplit_once('#') {
            return session_manager::providers::hermes::decode_id(suffix);
        }
    }
    std::borrow::Cow::Borrowed(session_id)
}

pub(crate) fn localize_sync_message(message: &str) -> String {
    let zh = match message {
        "Updating local index" => "正在同步本地索引…",
        "Scanning sessions" => "正在扫描会话…",
        "Detected session file changes" => "检测到会话文件变化…",
        "Sync complete" => "同步完成",
        other => return other.to_string(),
    };
    app_t(zh).to_string()
}

pub(crate) fn format_bytes(bytes: u64) -> String {
    if bytes < 1024 {
        return format!("{bytes} B");
    }
    let kb = bytes as f64 / 1024.0;
    if kb < 1024.0 {
        return format!("{kb:.1} KB");
    }
    let mb = kb / 1024.0;
    if mb < 1024.0 {
        return format!("{mb:.1} MB");
    }
    format!("{:.2} GB", mb / 1024.0)
}


pub(crate) fn session_display_title(meta: &IndexedSession) -> String {
    meta.title
        .as_deref()
        .map(str::trim)
        .filter(|title| !title.is_empty())
        .map(str::to_string)
        .or_else(|| {
            meta.summary
                .as_deref()
                .map(str::trim)
                .filter(|summary| !summary.is_empty())
                .map(str::to_string)
        })
        .or_else(|| {
            base_name(&meta.project)
                .or_else(|| meta.cwd.as_deref().and_then(base_name))
                .map(str::to_string)
        })
        .unwrap_or_else(|| meta.session_id.clone())
}

pub(crate) fn base_name(value: &str) -> Option<&str> {
    let trimmed = value.trim().trim_end_matches(['/', '\\']);
    if trimmed.is_empty() {
        None
    } else {
        trimmed.rsplit(['/', '\\']).find(|part| !part.is_empty())
    }
}

pub(crate) fn format_timestamp(ms: i64) -> String {
    Local
        .timestamp_millis_opt(ms)
        .single()
        .map(|value| value.format("%Y/%m/%d %H:%M:%S").to_string())
        .unwrap_or_default()
}

pub(crate) fn format_search_time(ms: Option<i64>) -> String {
    let Some(ms) = ms else {
        return String::new();
    };
    let Some(date) = Local.timestamp_millis_opt(ms).single() else {
        return String::new();
    };
    let now = Local::now();
    if date.date_naive() == now.date_naive() {
        date.format("%H:%M").to_string()
    } else if date.year() == now.year() {
        date.format("%m-%d %H:%M").to_string()
    } else {
        date.format("%Y-%m-%d %H:%M").to_string()
    }
}
