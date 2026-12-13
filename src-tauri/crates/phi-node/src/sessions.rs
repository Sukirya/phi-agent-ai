use std::path::PathBuf;

use phi_adapters::control;
use phi_contracts::plugin::PluginPort;
use phi_contracts::ports::{RunStatus, StartRunRequest, ThinkingEffort};
use phi_domain::agent::{AgentView, WorkMode};
use phi_domain::message::{ChatMessage, ContentBlock, Role};
use phi_domain::view::{PendingApprovalView, SessionSummary, SessionView};
use phi_i18n as i18n;

use crate::node::Node;
use crate::types::{RunMode, SendOptions, SessionDetail};

impl Node {
    pub fn list_sessions(&self) -> Vec<SessionSummary> {
        self.session.list_sessions()
    }

    pub fn session_view(&self, session_id: &str) -> Option<SessionView> {
        self.session.get_session(session_id)
    }

    pub fn agents(&self, session_id: &str) -> Vec<AgentView> {
        self.session.agents(session_id)
    }

    pub fn agent(&self, agent_id: &str) -> Option<AgentView> {
        self.session.agent(agent_id)
    }

    pub fn agent_messages(&self, agent_id: &str) -> Option<Vec<ChatMessage>> {
        let agent = self.session.agent(agent_id)?;
        Some(
            self.session
                .messages_for_thread(&agent.session_id, &agent.thread_id),
        )
    }

    pub fn pending_approvals(&self, session_id: &str) -> Vec<PendingApprovalView> {
        self.approver.pending_for_session(session_id)
    }

    pub fn create_session(&self, title: Option<&str>) -> Result<SessionSummary, String> {
        self.require_writable()?;
        self.session
            .create_session(title.unwrap_or(&i18n::t("New session")))
    }

    pub fn delete_session(&self, session_id: &str) -> Result<bool, String> {
        self.require_writable()?;
        self.session.delete_session(session_id)
    }

    pub fn rename_session(&self, session_id: &str, title: &str) -> Result<(), String> {
        self.require_writable()?;
        self.session.rename_session(session_id, title, "user")
    }

    pub fn get_session(&self, session_id: &str) -> Result<SessionDetail, String> {
        let session = self.session_view(session_id).ok_or_else(|| {
            i18n::t_args("Unknown session: {id}", &[("id", session_id.to_string())])
        })?;
        let pending_approvals = self.pending_approvals(session_id);
        Ok(SessionDetail {
            session,
            pending_approvals,
        })
    }

    pub fn send_message(
        &self,
        session_id: &str,
        text: &str,
        options: SendOptions<'_>,
    ) -> Result<String, String> {
        let SendOptions {
            provider_id,
            model,
            thinking,
            attachment_ids,
            fusion,
            skill,
        } = options;
        let invoked_skill = match skill.map(str::trim).filter(|value| !value.is_empty()) {
            Some(name) => {
                if !self
                    .plugins
                    .skill_summaries()
                    .iter()
                    .any(|summary| summary.name == name)
                {
                    return Err(i18n::t_args(
                        "Unknown skill: {name}",
                        &[("name", name.to_string())],
                    ));
                }
                Some(name.to_string())
            }
            None => None,
        };
        self.require_writable()?;
        if self.mode != RunMode::Normal {
            return Err(i18n::t_args(
                "Node is in {mode} mode: {reason}",
                &[
                    ("mode", self.mode.as_str().to_string()),
                    ("reason", self.mode_reason.clone()),
                ],
            ));
        }
        let text = text.trim();
        let attachment_ids: Vec<&str> = attachment_ids
            .iter()
            .map(|id| id.trim())
            .filter(|id| !id.is_empty())
            .collect();
        if text.is_empty() && attachment_ids.is_empty() {
            return Err(i18n::t("Message is empty"));
        }
        let model = model
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_string);
        let thinking = match thinking {
            Some(value) if !value.trim().is_empty() => {
                Some(ThinkingEffort::parse(value).ok_or_else(|| {
                    i18n::t_args(
                        "Unknown thinking effort {effort}; expected off, low, medium, high, xhigh or max",
                        &[("effort", value.trim().to_string())],
                    )
                })?)
            }
            _ => None,
        };
        let workspace = self
            .config
            .snapshot()
            .workspace
            .ok_or_else(|| i18n::t("Set a workspace first"))?;
        let workspace = PathBuf::from(workspace);
        if !workspace.is_dir() {
            return Err(i18n::t("Workspace does not exist; set it again"));
        }
        if let Some(active) = self.session.active_run(session_id) {
            return Err(i18n::t_args(
                "This session still has a running task: {run_id}",
                &[("run_id", active)],
            ));
        }
        if let Some(provider_id) = provider_id {
            self.providers.set_active(provider_id)?;
        }
        let turn = self.session.start_turn(session_id)?;
        let mut blocks = Vec::new();
        if !text.is_empty() {
            blocks.push(ContentBlock::text(text));
        }
        if !attachment_ids.is_empty() {
            let image = self
                .image
                .as_ref()
                .ok_or_else(|| i18n::t("Image attachments are not available"))?;
            for asset_id in attachment_ids {
                let asset = image.asset(asset_id)?;
                blocks.push(ContentBlock::image(asset.asset_id, asset.mime));
            }
        }
        self.session
            .append_message(session_id, Some(&turn.turn_id), Role::User, blocks)?;
        self.runtime.start_run(StartRunRequest {
            fusion,
            session_id: session_id.to_string(),
            turn_id: turn.turn_id,
            workspace,
            model,
            thinking,
            parent_run_id: None,
            agent_id: None,
            thread_id: None,
            root_agent_id: None,
            report_to: None,
            work_mode: WorkMode::Shared,
            lead_scale: None,
            invoked_skill,
        })
    }

    pub fn approve(
        &self,
        approval_id: &str,
        approved: bool,
        note: Option<String>,
    ) -> Result<(), String> {
        self.require_writable()?;
        if self.approver.resolve(approval_id, approved, note) {
            Ok(())
        } else {
            Err(i18n::t("Approval does not exist or was already handled"))
        }
    }

    pub fn cancel_run(&self, run_id: &str) -> bool {
        if self.runtime.cancel(run_id, &i18n::t("Cancelled by user")) {
            return true;
        }
        self.writable && control::request_cancel(&self.data_dir, run_id).is_ok()
    }

    pub fn run_status(&self, run_id: &str) -> Option<RunStatus> {
        if let Some(status) = self.runtime.status(run_id) {
            return Some(status);
        }
        let (session_id, run) = self.session.find_run(run_id)?;
        Some(RunStatus {
            run_id: run.id,
            session_id,
            state: run.state,
            steps: run.steps,
            agent_id: run.agent_id,
            thread_id: run.thread_id,
            parent_run_id: run.parent_run_id,
        })
    }
}
