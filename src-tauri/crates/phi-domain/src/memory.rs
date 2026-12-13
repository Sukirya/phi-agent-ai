use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
pub enum MemoryScope {
    User,
    Project,
    Agent,
    Run,
}

impl MemoryScope {
    pub fn as_str(self) -> &'static str {
        match self {
            MemoryScope::User => "user",
            MemoryScope::Project => "project",
            MemoryScope::Agent => "agent",
            MemoryScope::Run => "run",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
pub enum SourceTrust {
    User,
    System,
    Tool,
    Model,
    External,
}

impl SourceTrust {
    pub fn rank(self) -> u8 {
        match self {
            SourceTrust::User => 4,
            SourceTrust::System => 3,
            SourceTrust::Tool => 2,
            SourceTrust::Model => 1,
            SourceTrust::External => 0,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            SourceTrust::User => "user",
            SourceTrust::System => "system",
            SourceTrust::Tool => "tool",
            SourceTrust::Model => "model",
            SourceTrust::External => "external",
        }
    }

    pub fn caps_confidence(self, confidence: f64) -> f64 {
        match self {
            SourceTrust::External => confidence.min(0.5),
            SourceTrust::Model => confidence.min(0.8),
            _ => confidence,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
pub enum MemoryState {
    Active,
    Invalidated,
    Superseded,
}

impl MemoryState {
    pub fn as_str(self) -> &'static str {
        match self {
            MemoryState::Active => "active",
            MemoryState::Invalidated => "invalidated",
            MemoryState::Superseded => "superseded",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct MemoryRecord {
    pub id: String,
    pub fact: String,
    pub scope: MemoryScope,
    pub user_id: String,
    #[serde(default)]
    pub project_id: Option<String>,
    #[serde(default)]
    pub agent_id: Option<String>,
    #[serde(default)]
    pub run_id: Option<String>,
    pub source_trust: SourceTrust,
    pub confidence: f64,
    #[serde(default)]
    pub valid_from: Option<String>,
    #[serde(default)]
    pub valid_to: Option<String>,
    pub recorded_at: String,
    #[serde(default)]
    pub invalidated_at: Option<String>,
    #[serde(default)]
    pub superseded_by: Option<String>,
    #[serde(default)]
    pub reason: Option<String>,
    pub state: MemoryState,
    #[serde(default)]
    pub episode_id: Option<String>,
    #[serde(default)]
    pub redacted: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Episode {
    pub id: String,
    pub content: String,
    pub source: EpisodeSource,
    #[serde(default)]
    pub source_label: Option<String>,
    pub scope: MemoryScope,
    pub user_id: String,
    #[serde(default)]
    pub project_id: Option<String>,
    #[serde(default)]
    pub agent_id: Option<String>,
    #[serde(default)]
    pub run_id: Option<String>,
    #[serde(default)]
    pub session_id: Option<String>,
    pub created_at: String,
    #[serde(default)]
    pub redacted: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EpisodeSource {
    UserInput,
    ToolResult,
    ModelOutput,
    External,
}

impl EpisodeSource {
    pub fn as_str(self) -> &'static str {
        match self {
            EpisodeSource::UserInput => "user_input",
            EpisodeSource::ToolResult => "tool_result",
            EpisodeSource::ModelOutput => "model_output",
            EpisodeSource::External => "external",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum AdmissionRejection {
    Empty,
    TooLong,
    MissingScope,
    InvalidValidity,
    InvalidConfidence,
    Secret,
    Duplicate,
}

impl AdmissionRejection {
    pub fn as_str(self) -> &'static str {
        match self {
            AdmissionRejection::Empty => "empty",
            AdmissionRejection::TooLong => "too_long",
            AdmissionRejection::MissingScope => "missing_scope",
            AdmissionRejection::InvalidValidity => "invalid_validity",
            AdmissionRejection::InvalidConfidence => "invalid_confidence",
            AdmissionRejection::Secret => "secret",
            AdmissionRejection::Duplicate => "duplicate",
        }
    }
}

pub fn normalize_fact(fact: &str) -> String {
    let mut out = String::with_capacity(fact.len());
    let mut pending_space = false;
    for ch in fact.chars() {
        if ch.is_whitespace() {
            pending_space = !out.is_empty();
        } else {
            if pending_space {
                out.push(' ');
                pending_space = false;
            }
            for lower in ch.to_lowercase() {
                out.push(lower);
            }
        }
    }
    out
}

pub fn has_meaningful_content(fact: &str) -> bool {
    fact.chars().any(|ch| ch.is_alphanumeric())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_collapses_case_and_whitespace() {
        assert_eq!(
            normalize_fact("  User\tprefers   Dark   Mode "),
            "user prefers dark mode"
        );
        assert_eq!(normalize_fact("你好　世界"), "你好 世界");
    }

    #[test]
    fn confidence_is_capped_for_untrusted_sources() {
        assert_eq!(SourceTrust::External.caps_confidence(0.9), 0.5);
        assert_eq!(SourceTrust::Model.caps_confidence(0.95), 0.8);
        assert_eq!(SourceTrust::User.caps_confidence(0.9), 0.9);
    }

    #[test]
    fn punctuation_only_facts_are_not_meaningful() {
        assert!(!has_meaningful_content(" --- ... "));
        assert!(has_meaningful_content("uses pnpm"));
        assert!(has_meaningful_content("偏好深色主题"));
    }
}
