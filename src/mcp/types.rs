use acliv_core::search_index::MessageWindow;
use schemars::JsonSchema;
use serde::Deserialize;

#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct Search {
    #[schemars(length(min = 1))]
    pub query: String,
    pub provider_id: Option<String>,
    /// Exact project path returned by list_projects.
    pub project_path: Option<String>,
    /// Inclusive lower bound, in Unix milliseconds.
    pub since_ts: Option<i64>,
    #[serde(default)]
    pub sort_by: Sort,
    /// Maximum number of matching messages per page (default 10).
    #[schemars(range(min = 1, max = 50))]
    pub limit: Option<u32>,
    /// Number of matching messages to skip. Use nextOffset from the previous page.
    #[serde(default)]
    pub offset: u32,
}

#[derive(Default, Deserialize, serde::Serialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub(super) enum Sort {
    #[default]
    Relevance,
    Recent,
}

#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct Sessions {
    pub provider_id: Option<String>,
    /// Exact project path returned by list_projects.
    pub project_path: Option<String>,
    /// Page size (default 10).
    #[schemars(range(min = 1, max = 50))]
    pub limit: Option<u32>,
    #[serde(default)]
    pub offset: u32,
}

pub(super) fn limit(value: Option<u32>) -> Result<usize, String> {
    match value.unwrap_or(10) {
        n @ 1..=50 => Ok(n as usize),
        _ => Err("limit must be between 1 and 50".into()),
    }
}

#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct Projects {
    pub provider_id: Option<String>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct Messages {
    pub provider_id: String,
    /// Pass sourcePath from search or list_sessions unchanged.
    pub source_path: String,
    /// Include this message and nearby visible messages.
    pub around_seq: Option<i64>,
    /// Only with aroundSeq (default 5).
    #[schemars(range(max = 20))]
    pub before: Option<usize>,
    /// Only with aroundSeq (default 5).
    #[schemars(range(max = 20))]
    pub after: Option<usize>,
    /// Latest messages (default 10). Cannot be combined with aroundSeq, before or after.
    #[schemars(range(min = 1, max = 50))]
    pub tail: Option<usize>,
}

impl Messages {
    pub fn window(&self) -> Result<MessageWindow, String> {
        if self.provider_id.trim().is_empty() || self.source_path.trim().is_empty() {
            return Err("providerId and sourcePath are required".into());
        }
        match (self.around_seq, self.tail) {
            (Some(seq), None) => Ok(MessageWindow::Around {
                seq,
                before: self.before.unwrap_or(5),
                after: self.after.unwrap_or(5),
            }),
            (None, tail) if self.before.is_none() && self.after.is_none() => {
                Ok(MessageWindow::Tail(tail.unwrap_or(10)))
            }
            _ => Err("Use either tail or aroundSeq with optional before and after".into()),
        }
    }
}
