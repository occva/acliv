use super::{executable, resolve_cli, shell_command, spawn, Resume, Terminal};
use std::path::{Path, PathBuf};
use std::process::Command;

// Bundle names are not unique. Match the identifier before offering an app.
const APPS: &[(&str, &str, &str, &str)] = &[
    ("terminal", "Terminal", "Terminal", "com.apple.Terminal"),
    ("kooky", "Kooky", "Kooky", ""),
    (
        "claude-desktop",
        "Claude Desktop",
        "Claude",
        "com.anthropic.claudefordesktop",
    ),
    (
        "codex-desktop",
        "Codex Desktop",
        "Codex",
        "com.openai.codex",
    ),
    (
        "codex-desktop",
        "Codex Desktop",
        "ChatGPT",
        "com.openai.codex",
    ),
    ("iterm", "iTerm", "iTerm", "com.googlecode.iterm2"),
    ("warp", "Warp", "Warp", "dev.warp.Warp-Stable"),
    ("ghostty", "Ghostty", "Ghostty", "com.mitchellh.ghostty"),
    ("rex", "Rex", "Rex", "com.superlogical.rex"),
    ("tern", "Tern", "Tern", "so.stencil.tern"),
];

fn bundle_matches(app: &Path, bundle: &str) -> bool {
    if !app.is_dir() {
        return false;
    }
    let Ok(info) = plist::Value::from_file(app.join("Contents/Info.plist")) else {
        return false;
    };
    let Some(dict) = info.as_dictionary() else {
        return false;
    };
    let string = |key: &str| dict.get(key).and_then(plist::Value::as_string);
    (bundle.is_empty() || string("CFBundleIdentifier") == Some(bundle))
        && string("CFBundleExecutable").is_some_and(|bin| {
            (bundle != "so.stencil.tern" || bin == "tern")
                && executable(&app.join("Contents/MacOS").join(bin))
        })
}

fn find_apps(roots: &[PathBuf]) -> Vec<Terminal> {
    let mut found = Vec::new();
    for &(id, name, bundle_name, bundle) in APPS {
        if found.iter().any(|t: &Terminal| t.id == id) {
            continue;
        }
        let file = format!("{bundle_name}.app");
        let Some(path) = roots
            .iter()
            .map(|root| root.join(&file))
            .find(|app| bundle_matches(app, bundle))
        else {
            continue;
        };
        if id == "rex" && rex_cli(&path).is_none() {
            continue;
        }
        found.push(Terminal::new(id, name, path));
    }
    found
}

pub(super) fn discover() -> Vec<Terminal> {
    let mut roots = vec![
        PathBuf::from("/System/Applications/Utilities"),
        PathBuf::from("/Applications"),
    ];
    if let Some(home) = dirs::home_dir() {
        roots.push(home.join("Applications"));
    }
    find_apps(&roots)
}

// One AppKit process for all bundles. Only the downscaled PNGs stay in memory.
pub(super) fn load_icons(apps: &[Terminal]) {
    if apps.is_empty() {
        return;
    }
    let script = r#"ObjC.import('AppKit');
function run(paths) {
    const ws = $.NSWorkspace.sharedWorkspace;
    return JSON.stringify(paths.map(path => {
        try {
            const image = ws.iconForFile(path);
            const canvas = $.NSImage.alloc.initWithSize($.NSMakeSize(64, 64));
            canvas.lockFocus;
            image.drawInRectFromRectOperationFraction($.NSMakeRect(0,0,64,64), $.NSZeroRect, 2, 1);
            canvas.unlockFocus;
            const rep = $.NSBitmapImageRep.imageRepWithData(canvas.TIFFRepresentation);
            const png = rep.representationUsingTypeProperties(4, $.NSDictionary.dictionary);
            return ObjC.unwrap(png.base64EncodedStringWithOptions(0));
        } catch (_) { return null; }
    }));
}"#;
    let Ok(output) = Command::new("/usr/bin/osascript")
        .args(["-l", "JavaScript", "-e", script])
        .args(apps.iter().map(|t| &t.path))
        .output()
    else {
        return;
    };
    let Ok(icons) = serde_json::from_slice::<Vec<Option<String>>>(&output.stdout) else {
        return;
    };
    for (app, icon) in apps.iter().zip(icons) {
        if let Some(data) = icon {
            let _ = app.icon.set(format!("data:image/png;base64,{data}"));
        }
    }
}

fn support_binary(path: &str) -> Option<PathBuf> {
    let bin = dirs::home_dir()?
        .join("Library/Application Support")
        .join(path);
    executable(&bin).then_some(bin)
}

fn rex_cli(app: &Path) -> Option<PathBuf> {
    support_binary(
        "com.superlogical.rex/RexServer/Versions/Current/Rex Server.app/Contents/MacOS/rex",
    )
    .or_else(|| {
        let bin = app.join("Contents/Helpers/Rex Server.rex/Contents/MacOS/rex");
        executable(&bin).then_some(bin)
    })
}

fn deep_link_agent(resume: &Resume, source: Option<&Path>) -> Option<&'static str> {
    let (agent, root) = match resume.bin {
        "claude" => ("claude-code", ".claude/projects"),
        "codex" => ("codex", ".codex"),
        "gemini" => ("gemini", ".gemini/tmp"),
        "omp" => ("omp", ".omp/agent/sessions"),
        "opencode" => ("opencode", ".local/share/opencode"),
        _ => return None,
    };
    source?
        .starts_with(dirs::home_dir()?.join(root))
        .then_some(agent)
}

fn is_uuid(id: &str) -> bool {
    id.len() == 36
        && id.bytes().enumerate().all(|(i, b)| match i {
            8 | 13 | 18 | 23 => b == b'-',
            _ => b.is_ascii_hexdigit(),
        })
}

pub(super) fn supports(resume: &Resume, t: &Terminal, source: Option<&Path>) -> bool {
    match t.id {
        "claude-desktop" => {
            is_uuid(resume.id) && deep_link_agent(resume, source) == Some("claude-code")
        }
        "codex-desktop" => is_uuid(resume.id) && deep_link_agent(resume, source) == Some("codex"),
        "kooky" => {
            deep_link_agent(resume, source).is_some()
                || support_binary("kooky/bin/kooky-cli").is_some()
        }
        _ => true,
    }
}

fn run(process: &mut Command) -> Result<(), String> {
    let output = process.output().map_err(|e| e.to_string())?;
    if output.status.success() {
        return Ok(());
    }
    let reason = String::from_utf8_lossy(&output.stderr);
    Err(if reason.trim().is_empty() {
        output.status.to_string()
    } else {
        reason.trim().to_owned()
    })
}

fn open_url(t: &Terminal, url: &str) -> Result<(), String> {
    run(Command::new("/usr/bin/open")
        .arg("-a")
        .arg(&t.path)
        .arg(url))
}

fn launch_warp(t: &Terminal, line: &str) -> Result<(), String> {
    let root = dirs::home_dir()
        .ok_or("Home directory unavailable")?
        .join(".warp/launch_configurations");
    std::fs::create_dir_all(&root).map_err(|e| e.to_string())?;
    let config = tempfile::Builder::new()
        .prefix("acliv-")
        .suffix(".yaml")
        .tempfile_in(&root)
        .map_err(|e| e.to_string())?;
    let name = config.path().file_stem().unwrap().to_string_lossy();
    let data = serde_json::json!({"name": name, "windows": [{"tabs": [{"layout": {"cwd": "/", "commands": [{"exec":line}]}}]}]});
    serde_json::to_writer(config.as_file(), &data).map_err(|e| e.to_string())?;
    open_url(t, &format!("warp://launch/{name}"))?;
    // Warp reads the launch configuration asynchronously after open returns.
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_secs(60));
        drop(config);
    });
    Ok(())
}

fn tern_command(app: &Path, cli: &Path, args: &str, cwd: Option<&str>) -> Command {
    let mut process = Command::new(app.join("Contents/MacOS/tern"));
    // Tern requires -e first and takes the new tab's directory from the process.
    process.arg("-e").arg(cli).args(args.split(' '));
    if let Some(dir) = cwd {
        process.current_dir(dir);
    }
    process
}

pub(super) fn launch(
    t: &Terminal,
    resume: &Resume,
    cwd: Option<&str>,
    source: Option<&Path>,
) -> Result<(), String> {
    match t.id {
        "tern" => {
            let cli = resolve_cli(resume)?;
            return spawn(&mut tern_command(&t.path, &cli, resume.args, cwd));
        }
        "claude-desktop" => return open_url(t, &format!("claude://resume?session={}", resume.id)),
        "codex-desktop" => return open_url(t, &format!("codex://threads/{}", resume.id)),
        "kooky" => {
            if let Some(agent) = deep_link_agent(resume, source) {
                let mut url = url::Url::parse("kooky://resume").map_err(|e| e.to_string())?;
                url.query_pairs_mut()
                    .append_pair("agent", agent)
                    .append_pair("id", resume.id);
                if let Some(dir) = cwd {
                    url.query_pairs_mut().append_pair("cwd", dir);
                }
                return open_url(t, url.as_str());
            }
            let cli = support_binary("kooky/bin/kooky-cli").ok_or("Kooky CLI unavailable")?;
            let mut process = Command::new(cli);
            process.arg("open");
            if let Some(dir) = cwd {
                process.args(["--cwd", dir]);
            }
            return run(process.arg("-e").arg(shell_command(resume, None)?));
        }
        _ => {}
    }
    let line = shell_command(resume, cwd)?;
    match t.id {
        "terminal" | "iterm" => {
            let body = if t.id == "terminal" {
                "tell application id \"com.apple.Terminal\"\nactivate\ndo script cmd\nend tell"
            } else {
                r#"tell application id "com.googlecode.iterm2"
    if (count of windows) = 0 then
        create window with default profile
    else
        tell current window to create tab with default profile
    end if
    tell current session of current window to write text cmd
    activate
end tell"#
            };
            let script = format!("on run argv\nset cmd to item 1 of argv\n{body}\nend run");
            run(Command::new("/usr/bin/osascript")
                .arg("-e")
                .arg(script)
                .arg(line))
        }
        "ghostty" => run(Command::new("/usr/bin/open").arg("-na").arg(&t.path).args([
            "--args",
            "--quit-after-last-window-closed=true",
            "-e",
            "/bin/zsh",
            "-lic",
            &line,
        ])),
        "warp" => launch_warp(t, &line),
        "rex" => {
            let cli = rex_cli(&t.path).ok_or("Rex CLI unavailable")?;
            run(Command::new("/usr/bin/open").arg(&t.path))?;
            run(Command::new(cli).args([
                "run",
                "--interactive",
                "--keep-open",
                "--",
                "/bin/sh",
                "-c",
                &line,
            ]))
        }
        _ => Err("Unsupported terminal".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_wrong_bundle_and_matches_only_native_agent_and_location() {
        let root = tempfile::tempdir().unwrap();
        std::fs::create_dir(root.path().join("ChatGPT.app")).unwrap();
        let apps = find_apps(&[root.path().into()]);
        assert!(apps.is_empty());
        let app = Terminal::new("codex-desktop", "Codex", PathBuf::new());
        let resume = Resume::parse("codex resume 01a29cd1-5180-7564-93de-a90bbb0a3480").unwrap();
        let path = dirs::home_dir().unwrap().join(".codex/sessions/a.jsonl");
        assert!(supports(&resume, &app, Some(&path)));
        assert!(!supports(&resume, &app, Some(root.path())));
        assert!(!supports(
            &Resume::parse("codex resume x").unwrap(),
            &app,
            Some(&path)
        ));
    }

    #[test]
    fn tern_preserves_project_and_cli_paths_as_separate_arguments() {
        let resume = Resume::parse("omp --resume abc-123").unwrap();
        let cli = Path::new("/Tools With Spaces/omp");
        let dir = "/work/agent's project";
        let process = tern_command(
            Path::new("/Applications/Tern.app"),
            cli,
            resume.args,
            Some(dir),
        );
        assert_eq!(process.get_current_dir(), Some(Path::new(dir)));
        assert_eq!(
            process.get_args().collect::<Vec<_>>(),
            ["-e", "/Tools With Spaces/omp", "--resume", "abc-123"]
        );
    }

    #[test]
    #[ignore = "requires Tern.app and a macOS desktop session"]
    fn installed_tern_is_available_for_omp_with_its_app_icon() {
        super::super::ensure_icons_loaded();
        let targets = super::super::targets("omp --resume abc-123", None);
        let tern = targets.iter().find(|t| t.id == "tern").expect("Tern.app");
        assert!(tern
            .icon()
            .is_some_and(|s| s.starts_with("data:image/png;base64,iVBOR")));
        let process = tern_command(
            &tern.path,
            Path::new("/tools/omp"),
            "--resume abc-123",
            None,
        );
        assert!(executable(Path::new(process.get_program())));
    }
    #[test]
    #[ignore = "requires a macOS desktop session with AppKit"]
    fn system_terminal_is_detected_with_an_icon() {
        super::super::ensure_icons_loaded();
        let apps = super::super::installed_terminals();
        assert_eq!(apps[0].id, "terminal");
        assert!(apps[0]
            .icon()
            .is_some_and(|s| s.starts_with("data:image/png;base64,iVBOR")));
    }
}
