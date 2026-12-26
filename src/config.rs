use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;

use acliv_core::paths;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PaneLayout {
    #[default]
    Comfortable,
    Compact,
}

impl PaneLayout {
    pub fn code(self) -> &'static str {
        match self {
            Self::Comfortable => "comfortable",
            Self::Compact => "compact",
        }
    }
}

/// UI-only preferences stored in `acliv/ui-state.json`.
///
/// Core data (`acliv/config.json`, `acliv/search-index/search.db`) is owned by
/// `acliv-core` and is never written here.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct UiState {
    pub version: u32,
    pub theme: String,
    pub locale: String,
    pub pane_layout: PaneLayout,
    pub compact_project_paths: bool,
    pub show_session_ids: bool,
    pub show_process_details: bool,
    pub sidebar_collapsed: bool,
    pub sidebar_width: f32,
    pub source: Option<String>,
    pub project: Option<String>,
    pub resume_terminal: Option<String>,
    pub resume_terminal_by_provider: HashMap<String, String>,
}

impl Default for UiState {
    fn default() -> Self {
        Self {
            version: 1,
            theme: "dark".into(),
            locale: crate::i18n::Locale::system_default().code().into(),
            pane_layout: PaneLayout::Comfortable,
            compact_project_paths: true,
            show_session_ids: true,
            show_process_details: true,
            sidebar_collapsed: false,
            sidebar_width: 288.0,
            source: None,
            project: None,
            resume_terminal: None,
            resume_terminal_by_provider: HashMap::new(),
        }
    }
}

impl UiState {
    pub fn is_dark(&self) -> bool {
        self.theme != "light"
    }
}

pub fn path() -> PathBuf {
    paths::app_data_dir().join("ui-state.json")
}

pub fn load() -> UiState {
    let path = path();
    let Ok(raw) = fs::read_to_string(&path) else {
        return UiState::default();
    };
    match serde_json::from_str::<UiState>(&raw) {
        Ok(state) => state,
        Err(err) => {
            log::warn!("Ignoring invalid {}: {err}", path.display());
            UiState::default()
        }
    }
}

pub fn save(state: &UiState) {
    let path = path();
    if let Some(parent) = path.parent() {
        if let Err(err) = fs::create_dir_all(parent) {
            log::warn!("Failed to create {}: {err}", parent.display());
            return;
        }
    }
    let Ok(json) = serde_json::to_string_pretty(state) else {
        return;
    };
    let tmp = path.with_extension("json.tmp");
    if let Err(err) = fs::write(&tmp, json) {
        log::warn!("Failed to write {}: {err}", tmp.display());
        return;
    }
    if let Err(err) = fs::rename(&tmp, &path) {
        log::warn!("Failed to replace {}: {err}", path.display());
        let _ = fs::remove_file(tmp);
    }
}
