use super::{executable, installed_terminals, path_dirs, spawn, Resume, Terminal};
use std::path::{Path, PathBuf};
use std::process::Command;

pub(super) fn discover() -> Vec<Terminal> {
    let dirs = path_dirs();
    let mut apps: Vec<_> = [
        ("wt", "Windows Terminal"),
        ("pwsh", "PowerShell"),
        ("powershell", "Windows PowerShell"),
        ("cmd", "Command Prompt"),
        ("alacritty", "Alacritty"),
        ("wezterm", "WezTerm"),
    ]
    .into_iter()
    .filter_map(|(id, name)| {
        let exe = format!("{id}.exe");
        let path = dirs
            .iter()
            .map(|dir| dir.join(&exe))
            .find(|p| executable(p))?;
        Some(Terminal::new(id, name, path))
    })
    .collect();
    if powershell(&apps).is_none() {
        apps.retain(|t| t.id == "cmd");
    }
    apps
}

fn powershell(apps: &[Terminal]) -> Option<&Path> {
    apps.iter()
        .find(|t| matches!(t.id, "pwsh" | "powershell"))
        .map(|t| t.path.as_path())
}

fn find_cli(bin: &str) -> Option<PathBuf> {
    let extensions = std::env::var("PATHEXT").unwrap_or_else(|_| ".COM;.EXE;.BAT;.CMD".into());
    for dir in path_dirs() {
        for ext in extensions.split(';').filter(|ext| ext.starts_with('.')) {
            let path = dir.join(format!("{bin}{ext}"));
            if executable(&path) {
                return Some(path);
            }
        }
    }
    None
}

pub(super) fn launch(
    t: &Terminal,
    resume: &Resume,
    cwd: Option<&str>,
    _source: Option<&Path>,
) -> Result<(), String> {
    let cli = find_cli(resume.bin)
        .ok_or_else(|| format!("Agent CLI '{}' was not found on PATH", resume.bin))?;
    let mut process = Command::new(&t.path);
    if let Some(dir) = cwd {
        process.current_dir(dir);
    }
    // Keep user paths outside the shell's command text, including wt's ';' separator.
    process.env("ACLIV_RESUME_CLI", cli);
    if t.id == "cmd" {
        use std::os::windows::process::CommandExt;
        process.raw_arg(format!(
            "/D /V:OFF /S /K \"\"%ACLIV_RESUME_CLI%\" {}\"",
            resume.args
        ));
    } else {
        let prefix: &[&str] = match t.id {
            "wt" => &[
                "new-tab",
                "--inheritEnvironment",
                "--startingDirectory",
                ".",
            ],
            "alacritty" => &["-e"],
            "wezterm" => &["start", "--always-new-process", "--"],
            _ => &[],
        };
        if !prefix.is_empty() {
            process
                .args(prefix)
                .arg(powershell(installed_terminals()).ok_or("PowerShell not found")?);
        }
        let args = resume
            .args
            .split(' ')
            .map(|arg| format!("'{arg}'"))
            .collect::<Vec<_>>()
            .join(" ");
        process.args([
            "-NoLogo",
            "-NoExit",
            "-Command",
            &format!("& $env:ACLIV_RESUME_CLI {args}"),
        ]);
    }
    spawn(&mut process)
}
