use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Clone, Debug, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", default)]
pub struct ImageConfigInput {
    pub enabled: bool,
    pub provider_id: Option<String>,
    pub model: String,
    pub size: Option<String>,
    pub quality: Option<String>,
    pub format: String,
    pub max_per_turn: u32,
    pub max_bytes: u64,
    pub egress_granted: bool,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ImageStatus {
    pub configured: bool,
    pub enabled: bool,
    pub ready: bool,
    pub provider_id: Option<String>,
    pub provider_name: String,
    pub model: String,
    pub size: Option<String>,
    pub quality: Option<String>,
    pub format: String,
    pub max_per_turn: u32,
    pub max_bytes: u64,
    pub egress_granted: bool,
    pub reason: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImageRequest {
    pub prompt: String,
    pub size: Option<String>,
    pub count: u32,
}

#[derive(Clone, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ImageAsset {
    pub asset_id: String,
    pub mime: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height: Option<u32>,
    pub model: String,
    pub prompt_preview: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session_id: Option<String>,
    pub created_at: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImageUsage {
    pub images: u32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImageResponse {
    pub assets: Vec<ImageAsset>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub usage: Option<ImageUsage>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", default)]
pub struct DecisionConfigInput {
    pub enabled: bool,
    pub provider_id: Option<String>,
    pub model: String,
    pub timeout_ms: u64,
    pub triage_enabled: bool,
    pub triage_threshold: f32,
    pub triage_tools: Vec<String>,
    pub compaction_enabled: bool,
    pub compaction_threshold: f32,
    pub compaction_min_chars: usize,
    pub egress_granted: bool,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct DecisionStatus {
    pub configured: bool,
    pub enabled: bool,
    pub ready: bool,
    pub provider_id: Option<String>,
    pub provider_name: String,
    pub endpoint: String,
    pub model: String,
    pub timeout_ms: u64,
    pub triage_enabled: bool,
    pub triage_threshold: f32,
    pub triage_tools: Vec<String>,
    pub compaction_enabled: bool,
    pub compaction_threshold: f32,
    pub compaction_min_chars: usize,
    pub egress_granted: bool,
    pub reason: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum DecisionQuestion {
    Noul {
        instructions: String,
    },
    Choice {
        instructions: String,
        criteria: BTreeMap<String, String>,
    },
    Score {
        instructions: String,
        criteria: Vec<String>,
    },
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DecisionRequest {
    pub point: String,
    pub state: String,
    pub questions: BTreeMap<String, DecisionQuestion>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run_id: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, TS)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum DecisionAnswer {
    Noul {
        probability: f32,
    },
    Choice {
        choice: String,
        probabilities: BTreeMap<String, f32>,
        confidence: f32,
    },
    Score {
        score: f32,
        distribution: Vec<f32>,
        confidence: f32,
    },
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct DecisionResponse {
    pub call_id: String,
    pub answers: BTreeMap<String, DecisionAnswer>,
    pub input_tokens: u64,
    pub output_tokens: u64,
}

#[derive(Clone, Debug)]
pub struct TriageConfig {
    pub enabled: bool,
    pub threshold: f32,
    pub tools: Vec<String>,
}

#[derive(Clone, Debug)]
pub struct CompactionConfig {
    pub enabled: bool,
    pub threshold: f32,
    pub min_chars: usize,
}

pub const AUX_SESSION_TITLE: &str = "session_title";
pub const AUX_MEMORY_MAINTENANCE: &str = "memory_maintenance";
pub const AUX_SUMMARIZER: &str = "summarizer";

pub const AUX_ROLES: &[&str] = &[AUX_SESSION_TITLE, AUX_MEMORY_MAINTENANCE, AUX_SUMMARIZER];

#[derive(Clone, Debug, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", default)]
pub struct AuxiliaryRoleInput {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider_id: Option<String>,
    pub model: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thinking: Option<String>,
    pub egress_granted: bool,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct AuxiliaryRoleView {
    pub role: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider_id: Option<String>,
    pub model: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thinking: Option<String>,
    pub egress_granted: bool,
    pub configured: bool,
    pub ready: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct MaintenanceProposalView {
    pub op: String,
    pub ids: Vec<String>,
    pub reason: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MaintenanceReport {
    pub trigger: String,
    pub dry_run: bool,
    pub proposals: u64,
    pub applied: u64,
    pub pending: Vec<MaintenanceProposalView>,
    #[serde(default)]
    pub skipped: Vec<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SettleReport {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub maintenance: Option<MaintenanceReport>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dream: Option<DreamReport>,
    #[serde(default)]
    pub warnings: Vec<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct DreamReport {
    pub dream_id: String,
    pub trigger: String,
    pub status: String,
    pub applied: bool,
    pub store_path: String,
    pub generation: u64,
    pub input_facts: u64,
    pub input_transcripts: u64,
    pub operations: u64,
    pub merged: u64,
    pub superseded: u64,
    pub corrected: u64,
    pub invalidated: u64,
    pub distilled: u64,
    pub promoted: u64,
    pub stubs: u64,
    pub swept: u64,
    pub applied_operations: u64,
    pub pending: Vec<MaintenanceProposalView>,
    #[serde(default)]
    pub skipped: Vec<String>,
    #[serde(default)]
    pub warnings: Vec<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct DreamStatusView {
    pub ready: bool,
    pub due: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_dream_at: Option<String>,
    pub last_generation: u64,
    pub last_status: String,
    pub last_fact_count: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_store_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}
