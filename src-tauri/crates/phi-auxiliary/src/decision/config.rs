use serde::{Deserialize, Serialize};

use phi_contracts::auxiliary::{
    CompactionConfig, DecisionConfigInput, DecisionStatus, TriageConfig,
};
use phi_i18n as i18n;

use super::DecisionPlugin;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub(super) struct DecisionConfig {
    pub(super) enabled: bool,
    pub(super) provider_id: Option<String>,
    pub(super) model: String,
    pub(super) timeout_ms: u64,
    pub(super) triage_enabled: bool,
    pub(super) triage_threshold: f32,
    pub(super) triage_tools: Vec<String>,
    pub(super) compaction_enabled: bool,
    pub(super) compaction_threshold: f32,
    pub(super) compaction_min_chars: usize,
    pub(super) egress_granted: bool,
}

impl Default for DecisionConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            provider_id: None,
            model: String::new(),
            timeout_ms: 8_000,
            triage_enabled: false,
            triage_threshold: 0.92,
            triage_tools: vec!["Bash".to_string(), "Write".to_string()],
            compaction_enabled: false,
            compaction_threshold: 0.8,
            compaction_min_chars: 8_000,
            egress_granted: false,
        }
    }
}

impl DecisionPlugin {
    pub(super) fn reason(&self, config: &DecisionConfig) -> Option<String> {
        if !config.enabled {
            return Some(i18n::t("The decision model is disabled"));
        }
        if let Err(error) = self.endpoint(config) {
            return Some(error);
        }
        if !config.egress_granted {
            return Some(i18n::t("Decision state egress is not granted"));
        }
        None
    }

    pub(super) fn status_of(&self, config: &DecisionConfig) -> DecisionStatus {
        let reason = self.reason(config);
        let (provider_name, url) = match self.endpoint(config) {
            Ok(endpoint) => (endpoint.profile.name, endpoint.url),
            Err(_) => (String::new(), String::new()),
        };
        DecisionStatus {
            configured: !config.model.trim().is_empty(),
            enabled: config.enabled,
            ready: reason.is_none(),
            provider_id: config.provider_id.clone(),
            provider_name,
            endpoint: url,
            model: config.model.clone(),
            timeout_ms: config.timeout_ms,
            triage_enabled: config.triage_enabled,
            triage_threshold: config.triage_threshold,
            triage_tools: config.triage_tools.clone(),
            compaction_enabled: config.compaction_enabled,
            compaction_threshold: config.compaction_threshold,
            compaction_min_chars: config.compaction_min_chars,
            egress_granted: config.egress_granted,
            reason,
        }
    }

    pub(super) fn apply_input(&self, input: DecisionConfigInput) -> Result<DecisionConfig, String> {
        let provider_id = input
            .provider_id
            .map(|value| value.trim().to_string())
            .filter(|value| !value.is_empty());
        if let Some(id) = provider_id.as_deref() {
            if self.providers.view(id).is_none() {
                return Err(i18n::t_args(
                    "Unknown provider: {id}",
                    &[("id", id.to_string())],
                ));
            }
        }
        if !(0.0..=1.0).contains(&input.triage_threshold)
            || !(0.0..=1.0).contains(&input.compaction_threshold)
        {
            return Err(i18n::t("Decision thresholds must be between 0 and 1"));
        }
        let mut tools: Vec<String> = input
            .triage_tools
            .into_iter()
            .map(|tool| tool.trim().to_string())
            .filter(|tool| !tool.is_empty())
            .collect();
        if tools.is_empty() {
            tools.push("Write".to_string());
        }
        Ok(DecisionConfig {
            enabled: input.enabled,
            provider_id,
            model: input.model.trim().to_string(),
            timeout_ms: input.timeout_ms.clamp(1_000, 30_000),
            triage_enabled: input.triage_enabled,
            triage_threshold: input.triage_threshold,
            triage_tools: tools,
            compaction_enabled: input.compaction_enabled,
            compaction_threshold: input.compaction_threshold,
            compaction_min_chars: input.compaction_min_chars.clamp(1_000, 100_000),
            egress_granted: input.egress_granted,
        })
    }

    pub(super) fn triage_settings(&self) -> TriageConfig {
        let config = self.config.snapshot();
        let usable = self.reason(&config).is_none();
        TriageConfig {
            enabled: usable && config.triage_enabled,
            threshold: config.triage_threshold,
            tools: config.triage_tools,
        }
    }

    pub(super) fn compaction_settings(&self) -> CompactionConfig {
        let config = self.config.snapshot();
        let usable = self.reason(&config).is_none();
        CompactionConfig {
            enabled: usable && config.compaction_enabled,
            threshold: config.compaction_threshold,
            min_chars: config.compaction_min_chars,
        }
    }
}
