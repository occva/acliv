use super::{find_binary, login_dirs, shell_command, spawn, Resume, Terminal};
use std::path::Path;
use std::process::Command;

pub(super) fn discover() -> Vec<Terminal> {
    let dirs = login_dirs();
    [
        ("gnome-terminal", "GNOME Terminal"),
        ("kgx", "Console"),
        ("konsole", "Konsole"),
        ("xfce4-terminal", "Xfce Terminal"),
        ("ghostty", "Ghostty"),
        ("kitty", "kitty"),
        ("alacritty", "Alacritty"),
        ("wezterm", "WezTerm"),
        ("xterm", "XTerm"),
    ]
    .into_iter()
    .filter_map(|(id, name)| find_binary(&dirs, id).map(|path| Terminal::new(id, name, path)))
    .collect()
}

pub(super) fn launch(
    t: &Terminal,
    resume: &Resume,
    cwd: Option<&str>,
    _source: Option<&Path>,
) -> Result<(), String> {
    let prefix: &[&str] = match t.id {
        "gnome-terminal" | "kgx" => &["--"],
        "wezterm" => &["start", "--"],
        "xfce4-terminal" => &["-x"],
        "kitty" => &[],
        _ => &["-e"],
    };
    let line = shell_command(resume, cwd)?;
    let script = format!("{line}; exec \"${{SHELL:-/bin/sh}}\"");
    spawn(
        Command::new(&t.path)
            .args(prefix)
            .args(["/bin/sh", "-c", &script]),
    )
}
