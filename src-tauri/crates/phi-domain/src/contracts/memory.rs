use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::memory::{
    AdmissionRejection, EpisodeSource, MemoryRecord, MemoryScope, MemoryState, SourceTrust,
};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Principal {
    pub user_id: String,
    #[serde(default)]
    pub project_id: Option<String>,
    #[serde(default)]
    pub agent_id: Option<String>,
    #[serde(default)]
    pub run_id: Option<String>,
}

impl Principal {
    pub fn local(user_id: impl Into<String>, project_id: Option<String>) -> Self {
        Self {
            user_id: user_id.into(),
            project_id,
            agent_id: Some("main".to_string()),
            run_id: None,
        }
    }
}

#[derive(Clone, Debug)]
pub struct MemoryQuery {
    pub text: String,
    pub limit: usize,
    pub scopes: Vec<MemoryScope>,
    pub min_score: f64,
    pub include_inactive: bool,
}

impl Default for MemoryQuery {
    fn default() -> Self {
        Self {
            text: String::new(),
            limit: 5,
            scopes: Vec::new(),
            min_score: 0.0,
            include_inactive: false,
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct MemoryListFilter {
    pub user_id: String,
    pub text: Option<String>,
    pub scopes: Vec<MemoryScope>,
    pub states: Vec<MemoryState>,
    pub project_id: Option<String>,
    pub run_id: Option<String>,
    pub limit: usize,
    pub offset: usize,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct MemoryStats {
    pub total: u64,
    pub active: u64,
    pub invalidated: u64,
    pub superseded: u64,
    pub user_scope: u64,
    pub project_scope: u64,
    pub agent_scope: u64,
    pub run_scope: u64,
    pub episodes: u64,
    pub redacted: u64,
}

#[derive(Clone, Debug)]
pub struct MemoryEpisodeInput {
    pub content: String,
    pub source: EpisodeSource,
    pub source_label: Option<String>,
    pub session_id: Option<String>,
}

#[derive(Clone, Debug)]
pub struct MemoryAddRequest {
    pub fact: String,
    pub scope: MemoryScope,
    pub source_trust: SourceTrust,
    pub confidence: Option<f64>,
    pub valid_from: Option<String>,
    pub valid_to: Option<String>,
    pub episode: Option<MemoryEpisodeInput>,
    pub reason: Option<String>,
}

impl MemoryAddRequest {
    pub fn new(fact: impl Into<String>, scope: MemoryScope, source_trust: SourceTrust) -> Self {
        Self {
            fact: fact.into(),
            scope,
            source_trust,
            confidence: None,
            valid_from: None,
            valid_to: None,
            episode: None,
            reason: None,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, TS)]
#[serde(
    tag = "status",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum MemoryAddOutcome {
    Admitted {
        record_id: String,
        redacted: bool,
    },
    Duplicate {
        record_id: String,
    },
    Rejected {
        candidate_id: String,
        reason: AdmissionRejection,
        message: String,
    },
}

#[derive(Clone, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct MemoryHit {
    pub record: MemoryRecord,
    pub score: f64,
    #[serde(default)]
    pub matched_terms: Vec<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ForgetSelector {
    #[serde(default)]
    pub all: bool,
    pub ids: Vec<String>,
    pub scopes: Vec<MemoryScope>,
    pub project_id: Option<String>,
    pub run_id: Option<String>,
}

impl ForgetSelector {
    pub fn ids(ids: Vec<String>) -> Self {
        Self {
            ids,
            ..Default::default()
        }
    }

    pub fn all() -> Self {
        Self {
            all: true,
            ..Default::default()
        }
    }

    pub fn has_selector(&self) -> bool {
        !self.ids.is_empty()
            || !self.scopes.is_empty()
            || self.project_id.is_some()
            || self.run_id.is_some()
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ForgetReport {
    pub records: u64,
    pub episodes: u64,
}

#[derive(Clone, Debug)]
pub struct MemoryFilter {
    pub user_id: String,
    pub project_id: Option<String>,
    pub agent_id: Option<String>,
    pub run_id: Option<String>,
    pub scopes: Vec<MemoryScope>,
    pub include_inactive: bool,
}
