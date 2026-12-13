use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Clone, Debug, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", default)]
pub struct WebSearchConfigInput {
    pub enabled: bool,
    pub provider: String,
    pub endpoint: String,
    pub api_key: Option<String>,
    pub clear_api_key: bool,
    pub max_results: u32,
    pub max_per_turn: u32,
    pub egress_granted: bool,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", default)]
pub struct WebFetchConfigInput {
    pub enabled: bool,
    pub egress_granted: bool,
    pub max_bytes: u64,
    pub timeout_secs: u64,
    pub max_chars: usize,
    pub max_per_turn: u32,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", default)]
pub struct WebConfigInput {
    pub search: WebSearchConfigInput,
    pub fetch: WebFetchConfigInput,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct WebSearchStatus {
    pub enabled: bool,
    pub ready: bool,
    pub provider: String,
    pub endpoint: String,
    pub api_key_hint: Option<String>,
    pub keyless: bool,
    pub max_results: u32,
    pub max_per_turn: u32,
    pub egress_granted: bool,
    pub reason: Option<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct WebFetchStatus {
    pub enabled: bool,
    pub ready: bool,
    pub egress_granted: bool,
    pub max_bytes: u64,
    pub timeout_secs: u64,
    pub max_chars: usize,
    pub max_per_turn: u32,
    pub reason: Option<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct WebStatus {
    pub search: WebSearchStatus,
    pub fetch: WebFetchStatus,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct WebSearchRequest {
    pub query: String,
    pub max_results: Option<u32>,
}

#[derive(Clone, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct WebSearchResult {
    pub title: String,
    pub url: String,
    pub snippet: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub score: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub published: Option<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct WebSearchResponse {
    pub provider: String,
    pub query: String,
    pub results: Vec<WebSearchResult>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct WebFetchRequest {
    pub url: String,
    pub start_index: Option<usize>,
    pub max_chars: Option<usize>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct WebFetchResponse {
    pub url: String,
    pub final_url: String,
    pub status: u16,
    pub content_type: String,
    pub title: String,
    pub content: String,
    pub total_chars: usize,
    pub start_index: usize,
    pub truncated: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next_start_index: Option<usize>,
}
