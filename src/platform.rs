use std::process::Command;

/// Single application icon source for both in-app rendering and the macOS Dock.
pub(crate) const APP_ICON_PNG: &[u8] = include_bytes!("../resources/icons/icon.png");

pub(crate) const PLATFORM_T: &[(&str, &str)] = &[
    ("路径不存在：{}", "Path does not exist: {}"),
    ("打开访达失败：{}", "Failed to open Finder: {}"),
    ("打开资源管理器失败：{}", "Failed to open Explorer: {}"),
    (
        "当前平台不支持文件管理器集成",
        "File manager integration is not supported on this platform",
    ),
    ("访达", "Finder"),
    ("资源管理器", "Explorer"),
    ("文件管理器", "File Manager"),
];

fn t(zh: &'static str) -> &'static str {
    crate::i18n::tr(PLATFORM_T, zh)
}

/// Opens `path` in Finder (macOS) or Explorer (Windows). Selection of a file
/// highlights it; directories open directly.
pub fn open_in_file_explorer(path: &str) -> Result<(), String> {
    let target = std::path::Path::new(path);
    if !target.exists() {
        return Err(crate::i18n::format(PLATFORM_T, "路径不存在：{}", &[&path]));
    }

    #[cfg(target_os = "macos")]
    {
        let mut command = Command::new("open");
        if target.is_file() {
            command.args(["-R", path]);
        } else {
            command.arg(path);
        }
        command
            .spawn()
            .map_err(|e| crate::i18n::format(PLATFORM_T, "打开访达失败：{}", &[&e]))?;
        return Ok(());
    }

    #[cfg(target_os = "windows")]
    {
        let mut command = Command::new("explorer.exe");
        if target.is_file() {
            command.arg(format!("/select,{path}"));
        } else {
            command.arg(path);
        }
        command
            .spawn()
            .map_err(|e| {
                crate::i18n::format(PLATFORM_T, "打开资源管理器失败：{}", &[&e])
            })?;
        return Ok(());
    }

    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        let _ = target;
        Err(t("当前平台不支持文件管理器集成").to_string())
    }
}

/// Native folder picker used by Provider path editing.
pub fn pick_folder() -> Option<String> {
    rfd::FileDialog::new()
        .pick_folder()
        .map(|path| path.to_string_lossy().to_string())
}

/// Bring this launch to the foreground without relying on the deprecated
/// `activateIgnoringOtherApps:` API that recent macOS versions ignore.
pub fn activate_app() {
    #[cfg(target_os = "macos")]
    {
        use objc2::MainThreadMarker;
        use objc2_app_kit::NSApplication;
        if let Some(main_thread) = MainThreadMarker::new() {
            NSApplication::sharedApplication(main_thread).activate();
        }
    }
}

/// Installs the application icon on the native macOS application object.
///
/// Packaged bundles pick up `CFBundleIconFile` from Info.plist, but direct
/// development binaries have no bundle icon; setting `NSApplication`'s icon
/// makes the Dock match the packaged app in both cases.
pub fn install_app_icon() {
    #[cfg(target_os = "macos")]
    {
        use objc2::{AnyThread as _, MainThreadMarker};
        use objc2_app_kit::{NSApplication, NSImage};
        use objc2_foundation::NSData;

        if std::env::current_exe().ok().is_some_and(|path| {
            path.components()
                .any(|component| component.as_os_str().to_string_lossy().ends_with(".app"))
        }) {
            // Packaged bundles already declare CFBundleIconFile in Info.plist.
            return;
        }
        let Some(main_thread) = MainThreadMarker::new() else {
            return;
        };
        crate::perf::mark("app_icon_data");
        let data = NSData::with_bytes(APP_ICON_PNG);
        let Some(image) = NSImage::initWithData(NSImage::alloc(), &data) else {
            return;
        };
        crate::perf::mark("app_icon_decoded");
        let app = NSApplication::sharedApplication(main_thread);
        // SAFETY: AppKit is accessed on the main thread and `image` stays valid
        // while the application retains it.
        unsafe {
            app.setApplicationIconImage(Some(&image));
        }
        crate::perf::mark("app_icon_set");
    }
}

pub fn file_manager_name() -> &'static str {
    if cfg!(target_os = "macos") {
        t("访达")
    } else if cfg!(target_os = "windows") {
        t("资源管理器")
    } else {
        t("文件管理器")
    }
}
