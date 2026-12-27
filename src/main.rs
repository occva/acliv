mod actions;
mod app;
mod config;
mod i18n;
mod mcp;
mod platform;
mod perf;
mod services;
mod single_instance;
mod theme;
mod ui;

use gpui_kit::*;
use actions::*;
use app::PrototypeApp;

const MENU_EN: &[(&str, &str)] = &[
    ("搜索会话…", "Search Conversations…"),
    ("设置…", "Settings…"),
    ("服务", "Services"),
    ("退出 ACLIV", "Quit ACLIV"),
    ("编辑", "Edit"),
    ("撤销", "Undo"),
    ("重做", "Redo"),
    ("剪切", "Cut"),
    ("复制", "Copy"),
    ("粘贴", "Paste"),
    ("全选", "Select All"),
    ("视图", "View"),
    ("搜索", "Search"),
    ("设置", "Settings"),
    ("切换侧栏", "Toggle Sidebar"),
];

fn menu_text(zh: &'static str) -> &'static str {
    i18n::tr(MENU_EN, zh)
}

pub(crate) fn setup_menus(cx: &App) {
    cx.set_menus([
        Menu::new("ACLIV").items([
            MenuItem::action(menu_text("搜索会话…"), OpenSearch),
            MenuItem::action(menu_text("设置…"), OpenSettings),
            MenuItem::separator(),
            MenuItem::os_submenu(menu_text("服务"), SystemMenuType::Services),
            MenuItem::separator(),
            MenuItem::action(menu_text("退出 ACLIV"), QuitApp),
        ]),
        Menu::new(menu_text("编辑")).items([
            MenuItem::os_action(
                menu_text("撤销"),
                gpui_kit::NoAction,
                OsAction::Undo,
            ),
            MenuItem::os_action(
                menu_text("重做"),
                gpui_kit::NoAction,
                OsAction::Redo,
            ),
            MenuItem::separator(),
            MenuItem::os_action(
                menu_text("剪切"),
                gpui_kit::NoAction,
                OsAction::Cut,
            ),
            MenuItem::os_action(
                menu_text("复制"),
                gpui_kit::NoAction,
                OsAction::Copy,
            ),
            MenuItem::os_action(
                menu_text("粘贴"),
                gpui_kit::NoAction,
                OsAction::Paste,
            ),
            MenuItem::os_action(
                menu_text("全选"),
                gpui_kit::NoAction,
                OsAction::SelectAll,
            ),
        ]),
        Menu::new(menu_text("视图")).items([
            MenuItem::action(menu_text("搜索"), OpenSearch),
            MenuItem::action(menu_text("设置"), OpenSettings),
            MenuItem::action(menu_text("切换侧栏"), ToggleSidebar),
        ]),
    ]);
}

fn main() {
    // MCP clients may start while the GUI holds the single-instance lock.
    if std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new("mcp")) {
        if let Err(error) = mcp::run() {
            eprintln!("acliv mcp: {error}");
            std::process::exit(1);
        }
        return;
    }
    perf::init();
    let _instance_lock = match single_instance::acquire_app_data() {
        Ok(Some(lock)) => Some(lock),
        Ok(None) => {
            eprintln!("acliv: already running for this app data directory");
            return;
        }
        Err(error) => {
            eprintln!("acliv: warning: failed to acquire single-instance lock: {error}");
            None
        }
    };
    perf::mark("startup_lock_acquired");
    let ui = config::load();
    i18n::set_locale(i18n::Locale::from_code(&ui.locale));
    let (snapshot_tx, snapshot_rx) =
        std::sync::mpsc::channel::<Result<acliv_core::search_index::StartupIndexSnapshot, String>>();
    let preferred_source = ui.source.clone();
    std::thread::spawn(move || {
        perf::mark("snapshot_query_started");
        let result =
            acliv_core::search_index::load_startup_index_snapshot(preferred_source.as_deref());
        match &result {
            Ok(acliv_core::search_index::StartupIndexSnapshot::Ready(snapshot)) => {
                perf::mark_values(
                    "snapshot_query_done",
                    &[
                        ("sessions", snapshot.sessions.len() as f64),
                        ("sources", snapshot.source_ids.len() as f64),
                    ],
                );
            }
            Ok(_) => perf::mark("snapshot_query_done"),
            Err(_) => perf::mark("snapshot_query_failed"),
        }
        let _ = snapshot_tx.send(result);
    });
    let ui_for_app = ui;
    let application = gpui_kit::application()
        .with_assets(gpui_kit::assets::Assets)
        .with_quit_mode(QuitMode::LastWindowClosed);
    perf::mark("application_created");
    application.run(move |cx| {
            perf::mark("run_callback_start");
            gpui_kit::init(cx);
            perf::mark("gpui_kit_init_done");
            let confirm_update = services::update::prepare_update_on_startup();
            perf::mark("update_startup_done");
            i18n::set_locale(i18n::Locale::from_code(&ui_for_app.locale));
            setup_menus(cx);
            cx.on_action(|_: &QuitApp, cx| cx.quit());
            cx.bind_keys([
                KeyBinding::new("escape", CloseModal, None),
                KeyBinding::new("cmd-q", QuitApp, None),
            ]);
            #[cfg(target_os = "macos")]
            cx.bind_keys([
                KeyBinding::new("cmd-k", OpenSearch, None),
                KeyBinding::new("cmd-,", OpenSettings, None),
                KeyBinding::new("cmd-/", ToggleSidebar, None),
            ]);
            #[cfg(not(target_os = "macos"))]
            cx.bind_keys([
                KeyBinding::new("ctrl-k", OpenSearch, None),
                KeyBinding::new("ctrl-,", OpenSettings, None),
                KeyBinding::new("ctrl-/", ToggleSidebar, None),
            ]);
            let macos = cfg!(target_os = "macos");
            perf::mark("window_open_requested");
            let options = WindowOptions {
                titlebar: Some(TitlebarOptions {
                    title: Some("ACLIV".into()),
                    appears_transparent: macos,
                    traffic_light_position: macos.then(|| point(px(14.), px(16.))),
                }),
                window_bounds: Some(WindowBounds::centered(None, size(px(1200.), px(800.)), cx)),
                window_min_size: Some(size(px(800.), px(600.))),
                ..Default::default()
            };
            let opening = gpui_kit::open_window(options, cx, move |window, cx| {
                cx.new(|cx| PrototypeApp::new(window, ui_for_app, snapshot_rx, cx))
            });
            cx.spawn(async move |cx| {
                let result = opening.await.and_then(|(handle, _)| {
                    if let Some(confirm) = confirm_update {
                        handle.update(cx, |_, window, _| {
                            // GPUI draws during open, then runs frame callbacks before presenting.
                            // Wait one more tick so the first presentation can finish.
                            window.on_next_frame(move |window, _| {
                                window.on_next_frame(move |_, _| confirm());
                            });
                        })?;
                    }
                    Ok(())
                });
                if let Err(error) = result {
                    eprintln!("acliv: failed to open main window: {error:#}");
                    cx.update(|cx| cx.quit());
                }
            })
            .detach();
        });
}
