use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};

const PROVIDERS: &[ProviderDefinition] = &[
    ProviderDefinition {
        id: "claude",
        name: "Claude Code",
        env_var: "ACLIV_CLAUDE_DIR",
        hidden_dir_name: ".claude",
        data_subdir: "projects",
        default_kind: ProviderDefaultKind::HomeHidden,
    },
    ProviderDefinition {
        id: "codex",
        name: "Codex",
        env_var: "ACLIV_CODEX_DIR",
        hidden_dir_name: ".codex",
        data_subdir: "sessions",
        default_kind: ProviderDefaultKind::HomeHidden,
    },
    ProviderDefinition {
        id: "gemini",
        name: "Gemini CLI",
        env_var: "ACLIV_GEMINI_DIR",
        hidden_dir_name: ".gemini",
        data_subdir: "tmp",
        default_kind: ProviderDefaultKind::HomeHidden,
    },
    ProviderDefinition {
        id: "openclaw",
        name: "OpenClaw",
        env_var: "ACLIV_OPENCLAW_DIR",
        hidden_dir_name: ".openclaw",
        data_subdir: "agents",
        default_kind: ProviderDefaultKind::HomeHidden,
    },
    ProviderDefinition {
        id: "opencode",
        name: "OpenCode",
        env_var: "ACLIV_OPENCODE_DIR",
        hidden_dir_name: "",
        data_subdir: "",
        default_kind: ProviderDefaultKind::OpenCode,
    },
    ProviderDefinition {
        id: "pi",
        name: "Pi",
        env_var: "ACLIV_PI_DIR",
        hidden_dir_name: ".pi",
        data_subdir: "agent/sessions",
        default_kind: ProviderDefaultKind::HomeHidden,
    },
    ProviderDefinition {
        id: "omp",
        name: "omp",
        env_var: "ACLIV_OMP_DIR",
        hidden_dir_name: ".omp",
        data_subdir: "agent/sessions",
        default_kind: ProviderDefaultKind::HomeHidden,
    },
    ProviderDefinition {
        id: "dsh",
        name: "DeepSeek Harness",
        env_var: "ACLIV_DSH_DIR",
        hidden_dir_name: ".dsh",
        data_subdir: "sessions",
        default_kind: ProviderDefaultKind::HomeHidden,
    },
    ProviderDefinition {
        id: "hermes",
        name: "Hermes Agent",
        env_var: "ACLIV_HERMES_DIR",
        hidden_dir_name: ".hermes",
        data_subdir: "",
        default_kind: ProviderDefaultKind::HomeHidden,
    },
    ProviderDefinition {
        id: "zcode",
        name: "ZCode",
        env_var: "ACLIV_ZCODE_DIR",
        hidden_dir_name: ".zcode",
        data_subdir: "",
        default_kind: ProviderDefaultKind::HomeHidden,
    },
];

#[derive(Debug, Clone, Copy)]
enum ProviderDefaultKind {
    HomeHidden,
    OpenCode,
}

#[derive(Debug, Clone, Copy)]
struct ProviderDefinition {
    id: &'static str,
    name: &'static str,
    env_var: &'static str,
    hidden_dir_name: &'static str,
    data_subdir: &'static str,
    default_kind: ProviderDefaultKind,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderPathInfo {
    pub provider_id: String,
    pub name: String,
    pub path: String,
    pub exists: bool,
    pub readable: bool,
    pub env_var: String,
    pub source: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub override_path: Option<String>,
}

#[derive(Debug, Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct PathConfig {
    #[serde(default)]
    provider_overrides: HashMap<String, String>,
}

fn env_dir(name: &str) -> Option<PathBuf> {
    let value = std::env::var_os(name)?;
    if value.is_empty() {
        return None;
    }
    Some(PathBuf::from(value))
}

fn home_dir() -> PathBuf {
    if let Some(override_home) = env_dir("ACLIV_HOME") {
        return override_home;
    }

    dirs::home_dir().unwrap_or_else(|| PathBuf::from("."))
}

pub fn app_data_dir() -> PathBuf {
    if let Some(path) = env_dir("ACLIV_APP_DATA_DIR") {
        return path;
    }

    if let Some(path) = env_dir("ACLIV_HOME") {
        return path;
    }

    if let Some(path) = dirs::data_local_dir() {
        return path.join("acliv");
    }

    home_dir().join(".acliv")
}

fn config_path() -> PathBuf {
    app_data_dir().join("config.json")
}

fn normalize_zcode_home(path: PathBuf) -> PathBuf {
    for rel in ["cli/db/db.sqlite", "cli/db", "cli"] {
        if path.ends_with(rel) {
            let depth = Path::new(rel).components().count();
            return path
                .ancestors()
                .nth(depth)
                .filter(|parent| !parent.as_os_str().is_empty())
                .map_or_else(|| path.clone(), Path::to_path_buf);
        }
    }
    path
}

fn normalize_provider_dir(provider_id: &str, path: PathBuf, leaf: &str) -> PathBuf {
    if provider_id == "zcode" {
        normalize_zcode_home(path)
    } else {
        normalize_data_dir(path, leaf)
    }
}

fn normalize_data_dir(path: PathBuf, leaf: &str) -> PathBuf {
    if leaf.is_empty() {
        return path;
    }
    if path
        .file_name()
        .map(|value| value == OsStr::new(leaf))
        .unwrap_or(false)
    {
        return path;
    }

    let nested = path.join(leaf);
    if nested.exists() {
        return nested;
    }

    path
}

fn resolve_tool_data_dir(hidden_dir_name: &str, data_subdir: &str) -> PathBuf {
    let home = home_dir();
    let hidden_dir = home.join(hidden_dir_name);
    let hidden_data_dir = hidden_dir.join(data_subdir);
    if hidden_data_dir.exists() {
        return hidden_data_dir;
    }

    hidden_data_dir
}

fn resolve_provider_dir(env_name: &str, hidden_dir_name: &str, data_subdir: &str) -> PathBuf {
    if let Some(path) = env_dir(env_name) {
        return normalize_data_dir(path, data_subdir);
    }

    resolve_tool_data_dir(hidden_dir_name, data_subdir)
}

pub(crate) fn provider_ids() -> impl Iterator<Item = &'static str> {
    PROVIDERS.iter().map(|definition| definition.id)
}

fn provider_definition(provider_id: &str) -> Option<&'static ProviderDefinition> {
    PROVIDERS.iter().find(|provider| provider.id == provider_id)
}

fn load_config() -> PathConfig {
    let path = config_path();
    let Ok(raw) = fs::read_to_string(path) else {
        return PathConfig::default();
    };

    serde_json::from_str(&raw).unwrap_or_default()
}

fn save_config(config: &PathConfig) -> Result<(), String> {
    let path = config_path();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("Failed to create ACLIV config directory: {e}"))?;
    }

    let raw = serde_json::to_string_pretty(config)
        .map_err(|e| format!("Failed to serialize ACLIV config: {e}"))?;
    fs::write(&path, format!("{raw}\n"))
        .map_err(|e| format!("Failed to write ACLIV config {}: {e}", path.display()))
}

fn resolve_provider_default(definition: &ProviderDefinition) -> PathBuf {
    if definition.id == "hermes" {
        return env_dir("HERMES_HOME")
            .filter(|home| home.join("state.db").is_file() || home.join("profiles").is_dir())
            .unwrap_or_else(|| home_dir().join(definition.hidden_dir_name));
    }
    if definition.id == "codex" {
        if let Some(home) = env_dir("CODEX_HOME") {
            let sessions = home.join("sessions");
            if sessions.is_dir() || home.join("archived_sessions").is_dir() {
                return sessions;
            }
        }
    }
    if definition.id == "zcode" {
        if let Some(dir) = env_dir("ZCODE_STORAGE_DIR") {
            let normalized = normalize_zcode_home(dir);
            if normalized.join("cli/db/db.sqlite").is_file() {
                return normalized;
            }
        }
        return home_dir().join(".zcode");
    }
    if definition.id == "openclaw" {
        if let Some(state) = env_dir("OPENCLAW_STATE_DIR") {
            let agents = state.join("agents");
            if agents.is_dir() {
                return agents;
            }
        }
        let home = home_dir();
        let current = home.join(".openclaw/agents");
        let legacy = home.join(".clawdbot/agents");
        if !current.exists() && legacy.exists() {
            return legacy;
        }
    }
    match definition.default_kind {
        ProviderDefaultKind::HomeHidden => {
            resolve_tool_data_dir(definition.hidden_dir_name, definition.data_subdir)
        }
        ProviderDefaultKind::OpenCode => {
            if let Ok(xdg) = std::env::var("XDG_DATA_HOME") {
                if !xdg.trim().is_empty() {
                    return Path::new(&xdg).join("opencode");
                }
            }

            dirs::home_dir()
                .map(|home| home.join(".local/share/opencode"))
                .unwrap_or_else(|| PathBuf::from(".local/share/opencode"))
        }
    }
}

fn resolve_provider_path(definition: &ProviderDefinition) -> (PathBuf, String, Option<PathBuf>) {
    if let Some(path) = env_dir(definition.env_var) {
        return (
            normalize_provider_dir(definition.id, path, definition.data_subdir),
            "env".to_string(),
            None,
        );
    }

    let config = load_config();
    if let Some(path) = config
        .provider_overrides
        .get(definition.id)
        .map(|value| value.trim())
        .filter(|value| !value.is_empty())
    {
        let override_path =
            normalize_provider_dir(definition.id, PathBuf::from(path), definition.data_subdir);
        return (
            override_path.clone(),
            "override".to_string(),
            Some(override_path),
        );
    }

    (
        resolve_provider_default(definition),
        "default".to_string(),
        None,
    )
}

pub fn list_provider_paths() -> Vec<ProviderPathInfo> {
    PROVIDERS
        .iter()
        .map(|definition| {
            let (path, source, override_path) = resolve_provider_path(definition);
            let exists = path.exists();
            let readable = if definition.id == "hermes" && path.is_file() {
                fs::File::open(&path).is_ok()
            } else {
                path.read_dir().is_ok()
            };
            ProviderPathInfo {
                provider_id: definition.id.to_string(),
                name: definition.name.to_string(),
                path: path.to_string_lossy().to_string(),
                exists,
                readable,
                env_var: definition.env_var.to_string(),
                source,
                override_path: override_path.map(|path| path.to_string_lossy().to_string()),
            }
        })
        .collect()
}

pub fn set_provider_path(provider_id: &str, path: &str) -> Result<ProviderPathInfo, String> {
    let definition = provider_definition(provider_id)
        .ok_or_else(|| format!("Unsupported provider: {provider_id}"))?;
    if env_dir(definition.env_var).is_some() {
        return Err(format!(
            "{} is set and takes precedence over saved provider paths",
            definition.env_var
        ));
    }

    let trimmed = path.trim();
    if trimmed.is_empty() {
        return Err("Path is required".to_string());
    }

    let normalized = normalize_provider_dir(
        definition.id,
        PathBuf::from(trimmed),
        definition.data_subdir,
    );
    if !normalized.exists() {
        return Err(format!("Path not found: {}", normalized.display()));
    }
    let hermes_db = provider_id == "hermes"
        && normalized.file_name() == Some(OsStr::new("state.db"))
        && normalized.is_file();
    if !normalized.is_dir() && !hermes_db {
        return Err(format!("Path is not a directory: {}", normalized.display()));
    }

    let mut config = load_config();
    config.provider_overrides.insert(
        definition.id.to_string(),
        normalized.to_string_lossy().to_string(),
    );
    save_config(&config)?;

    Ok(list_provider_paths()
        .into_iter()
        .find(|info| info.provider_id == definition.id)
        .expect("saved provider should be listed"))
}

pub fn reset_provider_path(provider_id: &str) -> Result<ProviderPathInfo, String> {
    let definition = provider_definition(provider_id)
        .ok_or_else(|| format!("Unsupported provider: {provider_id}"))?;
    let mut config = load_config();
    config.provider_overrides.remove(definition.id);
    save_config(&config)?;

    Ok(list_provider_paths()
        .into_iter()
        .find(|info| info.provider_id == definition.id)
        .expect("reset provider should be listed"))
}

pub fn get_claude_projects_dir() -> PathBuf {
    get_provider_base_dir("claude")
        .unwrap_or_else(|_| resolve_provider_dir("ACLIV_CLAUDE_DIR", ".claude", "projects"))
}

pub fn get_codex_sessions_dir() -> PathBuf {
    get_provider_base_dir("codex")
        .unwrap_or_else(|_| resolve_provider_dir("ACLIV_CODEX_DIR", ".codex", "sessions"))
}

pub fn get_gemini_tmp_dir() -> PathBuf {
    get_provider_base_dir("gemini")
        .unwrap_or_else(|_| resolve_provider_dir("ACLIV_GEMINI_DIR", ".gemini", "tmp"))
}

pub fn get_openclaw_agents_dir() -> PathBuf {
    get_provider_base_dir("openclaw")
        .unwrap_or_else(|_| resolve_provider_dir("ACLIV_OPENCLAW_DIR", ".openclaw", "agents"))
}

pub fn get_opencode_storage_dir() -> PathBuf {
    get_provider_base_dir("opencode").unwrap_or_else(|_| {
        resolve_provider_default(provider_definition("opencode").expect("opencode provider"))
    })
}

pub fn get_pi_sessions_dir() -> PathBuf {
    get_provider_base_dir("pi")
        .unwrap_or_else(|_| resolve_provider_dir("ACLIV_PI_DIR", ".pi", "agent/sessions"))
}

pub fn get_omp_sessions_dir() -> PathBuf {
    get_provider_base_dir("omp")
        .unwrap_or_else(|_| resolve_provider_dir("ACLIV_OMP_DIR", ".omp", "agent/sessions"))
}

pub fn get_dsh_sessions_dir() -> PathBuf {
    get_provider_base_dir("dsh")
        .unwrap_or_else(|_| resolve_provider_dir("ACLIV_DSH_DIR", ".dsh", "sessions"))
}

pub fn get_zcode_home_dir() -> PathBuf {
    get_provider_base_dir("zcode").unwrap_or_else(|_| {
        resolve_provider_default(provider_definition("zcode").expect("zcode provider"))
    })
}

pub fn get_provider_base_dir(provider_id: &str) -> Result<PathBuf, String> {
    let definition = provider_definition(provider_id)
        .ok_or_else(|| format!("Unsupported provider: {provider_id}"))?;
    Ok(resolve_provider_path(definition).0)
}

pub fn get_search_index_dir() -> PathBuf {
    if let Some(path) = env_dir("ACLIV_INDEX_DIR") {
        return path;
    }

    app_data_dir().join("search-index")
}

pub fn get_search_db_path() -> PathBuf {
    get_search_index_dir().join("search.db")
}

#[cfg(test)]
mod tests {
    use super::normalize_zcode_home;
    use std::path::PathBuf;

    #[test]
    fn normalizes_zcode_nested_data_paths_to_home() {
        let home = PathBuf::from("/Users/demo/.zcode");
        assert_eq!(normalize_zcode_home(home.join("cli/db/db.sqlite")), home);
        assert_eq!(normalize_zcode_home(home.join("cli/db")), home);
        assert_eq!(normalize_zcode_home(home.join("cli")), home);
        assert_eq!(normalize_zcode_home(home.clone()), home);
        let isolated = PathBuf::from("/tmp/zcode-copy/data.sqlite");
        assert_eq!(normalize_zcode_home(isolated.clone()), isolated);
        assert_eq!(
            normalize_zcode_home(PathBuf::from("cli/db")),
            PathBuf::from("cli/db")
        );
    }
}
