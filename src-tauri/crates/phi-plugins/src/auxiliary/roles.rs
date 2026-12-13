use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

use phi_contracts::auxiliary::{
    AUX_ROLES, AUX_SESSION_TITLE, AUX_SUMMARIZER, AuxiliaryRoleInput, AuxiliaryRoleView,
};
use phi_contracts::ports::{ModelPort, ModelRequest, SessionPort, ThinkingEffort};
use phi_domain::message::{ChatMessage, ContentBlock, Role};
use phi_i18n as i18n;
use serde::{Deserialize, Serialize};
use tokio_util::sync::CancellationToken;

use super::AuxiliaryPlugin;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct RoleConfig {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    provider_id: Option<String>,
    model: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    thinking: Option<String>,
    egress_granted: bool,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub(super) struct AuxiliaryConfig {
    roles: BTreeMap<String, RoleConfig>,
}

impl AuxiliaryPlugin {
    fn role(&self, role: &str) -> Option<RoleConfig> {
        self.config
            .snapshot()
            .roles
            .get(role)
            .cloned()
            .filter(|config| !config.model.trim().is_empty())
    }

    pub(super) fn role_view(&self, role: &str) -> AuxiliaryRoleView {
        let config = self.role(role);
        let (configured, egress, provider_id, model, thinking) = match &config {
            Some(config) => (
                true,
                config.egress_granted,
                config.provider_id.clone(),
                config.model.clone(),
                config.thinking.clone(),
            ),
            None => (false, false, None, String::new(), None),
        };
        let ready = configured && egress;
        let reason = if !configured {
            Some(i18n::t("This auxiliary role is not configured"))
        } else if !egress {
            Some(i18n::t("Auxiliary egress is not granted for this role"))
        } else {
            None
        };
        AuxiliaryRoleView {
            role: role.to_string(),
            provider_id,
            model,
            thinking,
            egress_granted: egress,
            configured,
            ready,
            reason,
        }
    }

    pub(super) fn role_ready(&self, role: &str) -> bool {
        self.role_view(role).ready
    }

    pub(super) fn configure_role(
        &self,
        role: &str,
        input: AuxiliaryRoleInput,
    ) -> Result<AuxiliaryRoleView, String> {
        let role = role.trim();
        if !AUX_ROLES.contains(&role) {
            return Err(i18n::t_args(
                "Unknown auxiliary role {role}; expected one of {roles}",
                &[("role", role.to_string()), ("roles", AUX_ROLES.join(", "))],
            ));
        }
        let model = input.model.trim();
        if model.is_empty() {
            return Err(i18n::t("Auxiliary model is empty"));
        }
        let thinking = match input.thinking.as_deref() {
            Some(value) if !value.trim().is_empty() => {
                Some(ThinkingEffort::parse(value).ok_or_else(|| {
                    i18n::t_args(
                        "Unknown thinking effort {effort}; expected off, low, medium, high, xhigh or max",
                        &[("effort", value.to_string())],
                    )
                })?
                .map(|effort| effort.as_str().to_string())
            }
            _ => None,
        };
        let provider_id = input
            .provider_id
            .map(|value| value.trim().to_string())
            .filter(|value| !value.is_empty());
        self.config.update(|config| {
            config.roles.insert(
                role.to_string(),
                RoleConfig {
                    provider_id,
                    model: model.to_string(),
                    thinking,
                    egress_granted: input.egress_granted,
                },
            );
        })?;
        Ok(self.role_view(role))
    }

    pub(super) fn remove_role(&self, role: &str) -> Result<bool, String> {
        let removed = self
            .config
            .update(|config| config.roles.remove(role).is_some())?;
        Ok(removed)
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) async fn call_role(
        &self,
        role: &str,
        purpose: &str,
        system: &str,
        user: &str,
        max_tokens: u32,
        timeout: Duration,
        session_id: Option<&str>,
        cancel: CancellationToken,
    ) -> Result<String, String> {
        let config = self.role(role).ok_or_else(|| {
            i18n::t_args(
                "Auxiliary role is not configured: {role}",
                &[("role", role.to_string())],
            )
        })?;
        if !config.egress_granted {
            return Err(i18n::t_args(
                "Auxiliary egress is not granted for {role}",
                &[("role", role.to_string())],
            ));
        }
        let model = self.deps.model.clone();
        let resolved = model.resolve_model_on(config.provider_id.as_deref(), &config.model);
        let call_id = self.ids.new_id("aux");
        let aggregate = session_id.unwrap_or("node");
        let _ = self.bus.publish(
            aggregate,
            "plugin-auxiliary",
            &phi_domain::events::DomainEvent::AuxiliaryCallIssued {
                call_id: call_id.clone(),
                role: role.to_string(),
                provider_id: config.provider_id.clone(),
                model: resolved.clone(),
                purpose: purpose.to_string(),
                session_id: session_id.map(str::to_string),
            },
        );
        let thinking = config.thinking.as_deref().and_then(ThinkingEffort::parse);
        let request = ModelRequest {
            model: resolved,
            system: system.to_string(),
            messages: vec![ChatMessage::user_text(user)],
            tools: Vec::new(),
            max_output_tokens: max_tokens,
            thinking,
            call_id: call_id.clone(),
            run_id: String::new(),
            stream: false,
            images: Arc::new(Default::default()),
        };
        let call = model.invoke_on(config.provider_id.as_deref(), request, cancel.clone());
        let result = match tokio::time::timeout(timeout, call).await {
            Ok(result) => result,
            Err(_) => {
                let message = i18n::t_args(
                    "Auxiliary call for {role} timed out",
                    &[("role", role.to_string())],
                );
                let _ = self.bus.publish(
                    aggregate,
                    "plugin-auxiliary",
                    &phi_domain::events::DomainEvent::AuxiliaryCallFailed {
                        call_id,
                        role: role.to_string(),
                        error: message.clone(),
                    },
                );
                return Err(message);
            }
        };
        match result {
            Ok(response) => {
                let text = response
                    .blocks
                    .iter()
                    .filter_map(|block| match block {
                        ContentBlock::Text { text } => Some(text.as_str()),
                        _ => None,
                    })
                    .collect::<Vec<_>>()
                    .join("\n");
                let _ = self.bus.publish(
                    aggregate,
                    "plugin-auxiliary",
                    &phi_domain::events::DomainEvent::AuxiliaryCallReturned {
                        call_id,
                        role: role.to_string(),
                        input_tokens: response.input_tokens,
                        output_tokens: response.output_tokens,
                    },
                );
                Ok(text)
            }
            Err(error) => {
                let message = error.message;
                let _ = self.bus.publish(
                    aggregate,
                    "plugin-auxiliary",
                    &phi_domain::events::DomainEvent::AuxiliaryCallFailed {
                        call_id,
                        role: role.to_string(),
                        error: message.clone(),
                    },
                );
                Err(message)
            }
        }
    }

    pub(super) async fn suggest_session_title(
        &self,
        session_id: &str,
        cancel: CancellationToken,
    ) -> Result<Option<String>, String> {
        if !self.role_ready(AUX_SESSION_TITLE) {
            return Ok(None);
        }
        let session = self.deps.session.clone();
        let Some(view) = session.get_session(session_id) else {
            return Ok(None);
        };
        if view.title != i18n::t("New session") {
            return Ok(None);
        }
        let mut user = String::new();
        let mut assistant = String::new();
        for message in &view.messages {
            let text = message
                .blocks
                .iter()
                .filter_map(|block| match block {
                    ContentBlock::Text { text } => Some(text.as_str()),
                    _ => None,
                })
                .collect::<Vec<_>>()
                .join("\n");
            if text.trim().is_empty() {
                continue;
            }
            match message.role {
                Role::User if user.is_empty() => user = text,
                Role::Assistant if assistant.is_empty() => assistant = text,
                _ => {}
            }
            if !user.is_empty() && !assistant.is_empty() {
                break;
            }
        }
        if user.is_empty() || assistant.is_empty() {
            return Ok(None);
        }
        let user: String = user.chars().take(2_000).collect();
        let assistant: String = assistant.chars().take(2_000).collect();
        let text = self
            .call_role(
                AUX_SESSION_TITLE,
                "session_title",
                "You name conversations. Reply with exactly one short title line, no quotes, no markdown, at most 60 characters.",
                &format!("User: {user}\nAssistant: {assistant}"),
                64,
                Duration::from_secs(20),
                Some(session_id),
                cancel,
            )
            .await?;
        let title = text
            .lines()
            .next()
            .unwrap_or_default()
            .trim()
            .trim_matches(|ch| matches!(ch, '"' | '\'' | '`' | '“' | '”' | '‘' | '’'))
            .trim()
            .to_string();
        if title.is_empty() || title.chars().count() > 60 {
            return Ok(None);
        }
        session.rename_session(session_id, &title, "auxiliary")?;
        Ok(Some(title))
    }

    pub(super) async fn summarize_text(
        &self,
        text: &str,
        max_chars: usize,
        cancel: CancellationToken,
    ) -> Result<Option<String>, String> {
        if !self.role_ready(AUX_SUMMARIZER) || text.trim().is_empty() {
            return Ok(None);
        }
        let input: String = text.chars().take(60_000).collect();
        let system = format!(
            "Summarize the tool output below for another agent. Keep exact paths, commands, error messages and numbers. Return plain text, at most {max_chars} characters.",
        );
        let summary = self
            .call_role(
                AUX_SUMMARIZER,
                "tool_output_summary",
                &system,
                &input,
                2_048,
                Duration::from_secs(45),
                None,
                cancel,
            )
            .await?;
        let summary = summary.trim();
        if summary.is_empty() {
            return Ok(None);
        }
        Ok(Some(summary.chars().take(max_chars).collect()))
    }
}
