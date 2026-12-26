use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{LazyLock, OnceLock};

#[cfg(target_os = "macos")]
#[path = "macos.rs"]
mod platform;
#[cfg(windows)]
#[path = "windows.rs"]
mod platform;
#[cfg(not(any(windows, target_os = "macos")))]
#[path = "linux.rs"]
mod platform;

#[derive(serde::Serialize)]
pub struct Terminal {
    id: &'static str,
    name: &'static str,
    #[serde(skip)]
    icon: OnceLock<String>,
    #[serde(skip)]
    path: PathBuf,
}

impl Terminal {
    pub fn id(&self) -> &'static str {
        self.id
    }

    pub fn name(&self) -> &'static str {
        self.name
    }

    pub fn icon(&self) -> Option<&str> {
        self.icon.get().map(String::as_str)
    }

    fn new(id: &'static str, name: &'static str, path: PathBuf) -> Self {
        Self {
            id,
            name,
            path,
            icon: OnceLock::new(),
        }
    }
}

pub fn installed_terminals() -> &'static [Terminal] {
    static INSTALLED: LazyLock<Vec<Terminal>> = LazyLock::new(platform::discover);
    &INSTALLED
}

/// Populate terminal icons (slow AppKit/AppleScript work) off the UI thread.
/// Target discovery itself only checks installed bundles/paths.
pub fn ensure_icons_loaded() {
    #[cfg(target_os = "macos")]
    {
        static ICONS: std::sync::Once = std::sync::Once::new();
        ICONS.call_once(|| platform::load_icons(installed_terminals()));
    }
}

fn valid_id(id: &str) -> bool {
    id.len() <= 200
        && id.as_bytes().first().is_some_and(u8::is_ascii_alphanumeric)
        && id
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"-_.".contains(&c))
}

// Stored commands are derived from transcripts, including older indexed rows.
// Only accept the exact argument shapes emitted by ACLIV's providers.
struct Resume<'a> {
    bin: &'a str,
    args: &'a str,
    #[cfg(target_os = "macos")]
    id: &'a str,
}

impl<'a> Resume<'a> {
    fn parse(command: &'a str) -> Option<Self> {
        let (bin, args) = command.split_once(' ')?;
        let id = match bin {
            "claude" | "gemini" | "omp" => args.strip_prefix("--resume ")?,
            "codex" => args.strip_prefix("resume ")?,
            "opencode" | "opencode2" => args.strip_prefix("session resume ")?,
            "hermes" => {
                let (profile, id) = args.strip_prefix("--profile ")?.split_once(" --resume ")?;
                if !valid_id(profile) {
                    return None;
                }
                id
            }
            "npx" if args == "@deepseek-ai/dsh web" => "dsh",
            _ => return None,
        };
        valid_id(id).then_some(Self {
            bin,
            args,
            #[cfg(target_os = "macos")]
            id,
        })
    }

    fn supports(&self, terminal: &Terminal, source: Option<&Path>) -> bool {
        #[cfg(target_os = "macos")]
        return platform::supports(self, terminal, source);
        #[cfg(not(target_os = "macos"))]
        {
            let _ = (terminal, source);
            true
        }
    }
}

pub fn targets(command: &str, source: Option<&Path>) -> Vec<&'static Terminal> {
    let Some(resume) = Resume::parse(command) else {
        return Vec::new();
    };
    installed_terminals()
        .iter()
        .filter(|t| resume.supports(t, source))
        .collect()
}

pub fn launch(
    command: &str,
    source: Option<&Path>,
    cwd: Option<&str>,
    target: &str,
) -> Result<(), String> {
    let resume = Resume::parse(command).ok_or("Invalid resume command")?;
    let terminal = installed_terminals()
        .iter()
        .find(|t| t.id == target && resume.supports(t, source))
        .ok_or("Terminal unavailable for this session")?;
    let cwd = cwd.filter(|path| !path.trim().is_empty());
    if let Some(dir) = cwd {
        if dir.chars().any(char::is_control) || !Path::new(dir).is_dir() {
            return Err(format!("Invalid working directory: {dir}"));
        }
    }
    platform::launch(terminal, &resume, cwd, source)
}

fn executable(path: &Path) -> bool {
    let Ok(meta) = path.metadata() else {
        return false;
    };
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if meta.permissions().mode() & 0o111 == 0 {
            return false;
        }
    }
    meta.is_file()
}

fn path_dirs() -> Vec<PathBuf> {
    let path = std::env::var_os("PATH").unwrap_or_default();
    std::env::split_paths(&path)
        .filter(|dir| dir.is_absolute())
        .collect()
}

#[cfg(unix)]
fn login_dirs() -> Vec<PathBuf> {
    // A GUI process may not inherit the interactive shell's PATH.
    let shell = std::env::var_os("SHELL").unwrap_or_else(|| "/bin/sh".into());
    let mut dirs = path_dirs();
    if let Ok(output) = Command::new(shell).args(["-ilc", "printenv PATH"]).output() {
        if output.status.success() {
            if let Some(line) = String::from_utf8_lossy(&output.stdout).lines().last() {
                dirs.extend(std::env::split_paths(line).filter(|dir| dir.is_absolute()));
            }
        }
    }
    dirs
}

#[cfg(unix)]
fn find_binary(dirs: &[PathBuf], bin: &str) -> Option<PathBuf> {
    dirs.iter()
        .map(|dir| dir.join(bin))
        .find(|path| executable(path))
}

#[cfg(unix)]
fn quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', "'\"'\"'"))
}

#[cfg(unix)]
fn resolve_cli(resume: &Resume) -> Result<PathBuf, String> {
    find_binary(&path_dirs(), resume.bin)
        .or_else(|| find_binary(&login_dirs(), resume.bin))
        .ok_or_else(|| format!("Agent CLI '{}' was not found on PATH", resume.bin))
}

#[cfg(unix)]
fn shell_command(resume: &Resume, cwd: Option<&str>) -> Result<String, String> {
    let cli = resolve_cli(resume)?;
    let cli = cli
        .to_str()
        .filter(|s| !s.chars().any(char::is_control))
        .ok_or("Invalid CLI path")?;
    let invocation = format!("{} {}", quote(cli), resume.args);
    Ok(match cwd {
        Some(dir) => format!("cd -- {} && {invocation}", quote(dir)),
        None => invocation,
    })
}

fn spawn(process: &mut Command) -> Result<(), String> {
    let mut child = process.spawn().map_err(|e| e.to_string())?;
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    #[test]
    fn protects_working_directory_before_sending_to_shell() {
        assert_eq!(
            quote("/work/it's a project"),
            "'/work/it'\"'\"'s a project'"
        );
    }

    #[test]
    fn rejects_commands_outside_provider_grammar() {
        for command in [
            "claude --resume -option",
            "codex resume ",
            "omp --resume a;b",
            "omp --resume a\nx",
            "hermes --profile --other --resume 1",
            "sh -c echo",
        ] {
            assert!(Resume::parse(command).is_none(), "{command}");
        }
        assert!(valid_id(&"a".repeat(200)));
        assert!(!valid_id(&"a".repeat(201)));
        for command in [
            "omp --resume A-1.b_2",
            "codex resume 123",
            "hermes --profile work --resume 7",
            "opencode2 session resume ses_1",
            "npx @deepseek-ai/dsh web",
        ] {
            assert!(Resume::parse(command).is_some(), "{command}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn excludes_non_executable_paths() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let bin = dir.path().join("kitty");
        std::fs::write(&bin, "").unwrap();
        let dirs = [dir.path().to_owned()];
        assert!(find_binary(&dirs, "kitty").is_none());
        std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(find_binary(&dirs, "kitty"), Some(bin));
    }
}
