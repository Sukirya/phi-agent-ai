//! Lead ↔ subagent delegation tools.
//!
//! The lead agent creates persistent subagent instances, each with its own
//! message thread and child run. Subagents cannot delegate further; they can
//! send directed messages to sibling agents. The plugin only coordinates —
//! every subagent tool call still passes policy, approval and sandbox checks.

use std::sync::Arc;
use std::time::{Duration, Instant};

use async_trait::async_trait;
use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;

use phi_contracts::SLOT_TOOL_PROVIDER;
use phi_contracts::ports::{
    SideEffect, StartRunRequest, ThinkingEffort, ToolCall, ToolCapability, ToolContext,
    ToolDefinition, ToolOutput, ToolPort,
};
use phi_contracts::services::Services;
use phi_domain::agent::{AgentRole, AgentStatus, AgentView, MessageKind, WorkMode};
use phi_domain::events::DomainEvent;
use phi_domain::message::{ContentBlock, Role};
use phi_kernel::event_bus::EventBus;
use phi_kernel::lifecycle::{Plugin, PluginContext};
use phi_kernel::ports::{IdPort, LogPort};
use phi_kernel::registry::Contribution;

use crate::tools::tool_definition::tool;

const MAX_ACTIVE_SUBAGENTS: usize = 4;
const DEFAULT_WAIT_SECS: u64 = 180;

pub struct SubagentToolsPlugin {
    services: Arc<Services>,
    bus: Arc<EventBus>,
    ids: Arc<dyn IdPort>,
    log: Arc<dyn LogPort>,
}

impl SubagentToolsPlugin {
    pub fn new(
        services: Arc<Services>,
        bus: Arc<EventBus>,
        ids: Arc<dyn IdPort>,
        log: Arc<dyn LogPort>,
    ) -> Self {
        Self {
            services,
            bus,
            ids,
            log,
        }
    }

    fn bad(message: String) -> Result<ToolOutput, String> {
        Ok(ToolOutput {
            content: message,
            is_error: true,
            images: Vec::new(),
        })
    }

    fn required_str<'a>(input: &'a Value, key: &str) -> Result<&'a str, String> {
        input
            .get(key)
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .ok_or_else(|| format!("Missing required argument: {key}"))
    }

    async fn delegate(
        &self,
        call: &ToolCall,
        ctx: &ToolContext,
        cancel: CancellationToken,
    ) -> Result<ToolOutput, String> {
        if ctx.role != AgentRole::Lead {
            return Self::bad("Only the lead agent can delegate to a subagent".to_string());
        }
        let Some(session) = self.services.session() else {
            return Self::bad("Session store is not available".to_string());
        };
        let Some(model) = self.services.model() else {
            return Self::bad("Model gateway is not available".to_string());
        };
        let Some(runtime) = self.services.runtime() else {
            return Self::bad("Runtime is not available".to_string());
        };

        let model_id = match &ctx.sidekick {
            Some(pick) => pick.model_id.as_str(),
            None => Self::required_str(&call.input, "model")?,
        };
        let description = call
            .input
            .get("description")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .unwrap_or("Subagent task");
        // Claude Code's Agent tool carries a free-form prompt. The legacy
        // structured `brief` object remains accepted as a fallback.
        let prompt = call
            .input
            .get("prompt")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty());
        let brief = call.input.get("brief");
        let objective = match prompt {
            Some(prompt) => prompt,
            None => brief
                .and_then(|brief| brief.get("objective"))
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .ok_or_else(|| "Missing required argument: prompt".to_string())?,
        };
        let constraints = brief
            .and_then(|brief| brief.get("constraints"))
            .and_then(Value::as_str)
            .unwrap_or_default()
            .trim();
        let acceptance = brief
            .and_then(|brief| brief.get("acceptance"))
            .and_then(Value::as_str)
            .unwrap_or_default()
            .trim();
        let context = brief
            .and_then(|brief| brief.get("context"))
            .and_then(Value::as_str)
            .unwrap_or_default()
            .trim();
        let thinking = if let Some(pick) = &ctx.sidekick {
            Some(pick.thinking)
        } else {
            match call.input.get("thinking").and_then(Value::as_str) {
                Some(value) if !value.trim().is_empty() => match ThinkingEffort::parse(value) {
                    Some(thinking) => Some(thinking),
                    None => {
                        return Self::bad(format!(
                            "Unknown thinking effort {value}; expected off, low, medium, high, xhigh or max"
                        ));
                    }
                },
                _ => None,
            }
        };
        let work_mode = match call.input.get("work_mode").and_then(Value::as_str) {
            Some(value) if !value.trim().is_empty() => match WorkMode::parse(value) {
                Some(mode) => mode,
                None => {
                    return Self::bad(format!(
                        "Unknown work mode {value}; expected shared or read_only"
                    ));
                }
            },
            _ => WorkMode::ReadOnly,
        };
        let wait = call
            .input
            .get("wait")
            .and_then(Value::as_bool)
            .unwrap_or(false);

        let agents = session.agents(&ctx.session_id);
        let active = agents
            .iter()
            .filter(|agent| agent.role == AgentRole::Subagent && agent.status.is_active())
            .count();
        if active >= MAX_ACTIVE_SUBAGENTS {
            return Self::bad(format!(
                "Too many active subagents ({active}); wait for one to finish or cancel it first"
            ));
        }

        let provider_id = ctx
            .sidekick
            .as_ref()
            .map(|pick| &pick.provider_id)
            .or(ctx.provider_id.as_ref())
            .cloned();
        let roster = model.roster_on(provider_id.as_deref());
        let resolved_model = model.resolve_model_on(provider_id.as_deref(), model_id);
        let Some(spec) = roster
            .iter()
            .find(|candidate| candidate.id.eq_ignore_ascii_case(&resolved_model))
        else {
            let available = roster
                .iter()
                .map(|candidate| candidate.id.as_str())
                .collect::<Vec<_>>()
                .join(", ");
            return Self::bad(format!(
                "Unknown subagent model: {resolved_model}. Available models: {available}"
            ));
        };
        if spec.scale > ctx.lead_scale {
            return Self::bad(format!(
                "Subagent model {resolved_model} (scale {}) is more capable than the lead model (scale {}); choose a smaller or equal model",
                spec.scale, ctx.lead_scale
            ));
        }
        let agent_id = self.ids.new_id("agent");
        let thread_id = format!("agent:{agent_id}");
        if let Err(error) = self.bus.publish(
            &ctx.session_id,
            "plugin-subagent",
            &DomainEvent::AgentCreated {
                agent_id: agent_id.clone(),
                session_id: ctx.session_id.clone(),
                turn_id: ctx.turn_id.clone(),
                role: AgentRole::Subagent,
                parent_agent_id: Some(ctx.agent_id.clone()),
                root_agent_id: ctx.root_agent_id.clone(),
                model: resolved_model.clone(),
                thinking: thinking.map(|thinking| thinking.as_str().to_string()),
                thread_id: thread_id.clone(),
                work_mode,
                report_to: Some(ctx.agent_id.clone()),
                spawned_by_run_id: ctx.run_id.clone(),
            },
        ) {
            return Self::bad(format!("Failed to record the subagent: {error}"));
        }

        let brief_text = format!(
            "Brief from the lead agent: {description}\n\nObjective:\n{objective}\n\nConstraints:\n{}\n\nAcceptance criteria:\n{}\n\nContext:\n{}\n\nYou are a subagent: work only on this brief, do not address the user, and reply with a concise report (what you did, files changed, verification results, open questions). This final text is delivered to the lead.",
            if constraints.is_empty() {
                "(none)"
            } else {
                constraints
            },
            if acceptance.is_empty() {
                "(none)"
            } else {
                acceptance
            },
            if context.is_empty() {
                "(none)"
            } else {
                context
            },
        );
        if let Err(error) = session.append_message_in_thread(
            &ctx.session_id,
            Some(&ctx.turn_id),
            &thread_id,
            Some(&ctx.agent_id),
            Some(&agent_id),
            Some(MessageKind::Brief),
            Role::User,
            vec![ContentBlock::text(brief_text)],
        ) {
            let _ = self.bus.publish(
                &ctx.session_id,
                "plugin-subagent",
                &DomainEvent::AgentStatusChanged {
                    agent_id: agent_id.clone(),
                    session_id: ctx.session_id.clone(),
                    status: AgentStatus::Failed,
                    note: Some(error.clone()),
                },
            );
            return Self::bad(format!("Failed to save the subagent brief: {error}"));
        }

        let request = StartRunRequest {
            fusion: false,
            provider_id: provider_id.clone(),
            sidekick: ctx.sidekick.clone(),
            session_id: ctx.session_id.clone(),
            turn_id: ctx.turn_id.clone(),
            workspace: ctx.workspace.clone(),
            model: Some(resolved_model.clone()),
            thinking,
            parent_run_id: Some(ctx.run_id.clone()),
            agent_id: Some(agent_id.clone()),
            thread_id: Some(thread_id.clone()),
            root_agent_id: Some(ctx.root_agent_id.clone()),
            report_to: Some(ctx.agent_id.clone()),
            work_mode,
            lead_scale: Some(ctx.lead_scale),
        };
        let child_run_id = match runtime.start_run(request) {
            Ok(run_id) => run_id,
            Err(error) => {
                let _ = self.bus.publish(
                    &ctx.session_id,
                    "plugin-subagent",
                    &DomainEvent::AgentStatusChanged {
                        agent_id: agent_id.clone(),
                        session_id: ctx.session_id.clone(),
                        status: AgentStatus::Failed,
                        note: Some(error.clone()),
                    },
                );
                return Self::bad(format!("Failed to start the subagent: {error}"));
            }
        };
        self.log.info(&format!(
            "subagent {agent_id} started by {}: run {child_run_id}",
            ctx.agent_id
        ));

        if wait {
            return self
                .wait_for(&[agent_id], true, DEFAULT_WAIT_SECS, cancel)
                .await;
        }
        Ok(ToolOutput {
            content: json!({
                "agentId": agent_id,
                "threadId": thread_id,
                "runId": child_run_id,
                "status": "running"
            })
            .to_string(),
            is_error: false,
            images: Vec::new(),
        })
    }

    async fn wait_for(
        &self,
        ids: &[String],
        mode_all: bool,
        timeout_secs: u64,
        cancel: CancellationToken,
    ) -> Result<ToolOutput, String> {
        let Some(session) = self.services.session() else {
            return Self::bad("Session store is not available".to_string());
        };
        let deadline = Instant::now() + Duration::from_secs(timeout_secs);
        loop {
            let views: Vec<Option<AgentView>> = ids.iter().map(|id| session.agent(id)).collect();
            let finished: Vec<bool> = views
                .iter()
                .map(|view| match view {
                    Some(agent) => agent.status.is_terminal(),
                    None => true,
                })
                .collect();
            let done = if mode_all {
                finished.iter().all(|done| *done)
            } else {
                finished.iter().any(|done| *done)
            };
            if done {
                return Ok(ToolOutput {
                    content: json!({ "timedOut": false, "agents": agent_statuses(ids, &views) })
                        .to_string(),
                    is_error: false,
                    images: Vec::new(),
                });
            }
            if Instant::now() >= deadline {
                return Ok(ToolOutput {
                    content: json!({ "timedOut": true, "agents": agent_statuses(ids, &views) })
                        .to_string(),
                    is_error: false,
                    images: Vec::new(),
                });
            }
            tokio::select! {
                _ = tokio::time::sleep(Duration::from_millis(100)) => {}
                _ = cancel.cancelled() => return Err("cancelled".to_string()),
            }
        }
    }

    fn send_message(&self, call: &ToolCall, ctx: &ToolContext) -> Result<ToolOutput, String> {
        let Some(session) = self.services.session() else {
            return Self::bad("Session store is not available".to_string());
        };
        let to_agent_id = call
            .input
            .get("to")
            .or_else(|| call.input.get("to_agent_id"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .ok_or_else(|| "Missing required argument: to".to_string())?;
        let message = Self::required_str(&call.input, "message")?;
        let Some(sender) = session.agent(&ctx.agent_id) else {
            return Self::bad("The sending agent is not known".to_string());
        };
        let Some(recipient) = session.agent(to_agent_id) else {
            return Self::bad(format!("Unknown agent: {to_agent_id}"));
        };
        if recipient.id == sender.id {
            return Self::bad("An agent cannot send a message to itself".to_string());
        }
        if recipient.session_id != sender.session_id
            || recipient.root_agent_id != sender.root_agent_id
        {
            return Self::bad("The recipient is not part of this delegation family".to_string());
        }
        let thread_id = recipient.thread_id.clone();
        if let Err(error) = session.append_message_in_thread(
            &ctx.session_id,
            Some(&ctx.turn_id),
            &thread_id,
            Some(&sender.id),
            Some(&recipient.id),
            Some(MessageKind::Message),
            Role::User,
            vec![ContentBlock::text(format!(
                "Message from {sender_role} {sender_id}:\n{message}",
                sender_role = sender.role.as_str(),
                sender_id = sender.id
            ))],
        ) {
            return Self::bad(format!("Failed to deliver the message: {error}"));
        }

        let running = session.active_run_for_agent(&recipient.id).is_some();
        if running {
            return Ok(ToolOutput {
                content: json!({
                    "agentId": recipient.id,
                    "status": "running"
                })
                .to_string(),
                is_error: false,
                images: Vec::new(),
            });
        }
        if recipient.role == AgentRole::Lead {
            return Self::bad(
                "The lead is not running; start a new turn to talk to it".to_string(),
            );
        }
        let Some(runtime) = self.services.runtime() else {
            return Self::bad("Runtime is not available".to_string());
        };
        if session.active_root_run(&recipient.session_id).is_none() {
            return Self::bad(
                "The turn is already closed; start a new turn to wake this subagent".to_string(),
            );
        }
        let thinking = recipient
            .thinking
            .as_deref()
            .and_then(ThinkingEffort::parse);
        let request = StartRunRequest {
            fusion: false,
            provider_id: ctx
                .sidekick
                .as_ref()
                .map(|pick| pick.provider_id.clone())
                .or_else(|| ctx.provider_id.clone()),
            sidekick: ctx.sidekick.clone(),
            session_id: recipient.session_id.clone(),
            turn_id: recipient.turn_id.clone(),
            workspace: ctx.workspace.clone(),
            model: Some(recipient.model.clone()),
            thinking,
            parent_run_id: Some(recipient.spawned_by_run_id.clone()),
            agent_id: Some(recipient.id.clone()),
            thread_id: Some(recipient.thread_id.clone()),
            root_agent_id: Some(recipient.root_agent_id.clone()),
            report_to: recipient.report_to.clone(),
            work_mode: recipient.work_mode,
            lead_scale: Some(ctx.lead_scale),
        };
        match runtime.start_run(request) {
            Ok(run_id) => Ok(ToolOutput {
                content: json!({
                    "agentId": recipient.id,
                    "runId": run_id,
                    "status": "running"
                })
                .to_string(),
                is_error: false,
                images: Vec::new(),
            }),
            Err(error) => Self::bad(format!("Failed to wake the subagent: {error}")),
        }
    }

    fn cancel_agent(&self, call: &ToolCall, ctx: &ToolContext) -> Result<ToolOutput, String> {
        if ctx.role != AgentRole::Lead {
            return Self::bad("Only the lead agent can cancel a subagent".to_string());
        }
        let Some(session) = self.services.session() else {
            return Self::bad("Session store is not available".to_string());
        };
        let agent_id = call
            .input
            .get("task_id")
            .or_else(|| call.input.get("agent_id"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .ok_or_else(|| "Missing required argument: task_id".to_string())?;
        let Some(agent) = session.agent(agent_id) else {
            return Self::bad(format!("Unknown agent: {agent_id}"));
        };
        if agent.role != AgentRole::Subagent {
            return Self::bad("Only subagents can be cancelled".to_string());
        }
        if agent.root_agent_id != ctx.root_agent_id {
            return Self::bad("The subagent is not part of this delegation family".to_string());
        }
        let reason = call
            .input
            .get("reason")
            .and_then(Value::as_str)
            .unwrap_or("cancelled by the lead");
        let cancelled = self
            .services
            .runtime()
            .map(|runtime| {
                session
                    .active_run_for_agent(&agent.id)
                    .map(|run_id| runtime.cancel(&run_id, reason))
                    .unwrap_or(false)
            })
            .unwrap_or(false);
        if !cancelled {
            let _ = self.bus.publish(
                &ctx.session_id,
                "plugin-subagent",
                &DomainEvent::AgentStatusChanged {
                    agent_id: agent.id.clone(),
                    session_id: agent.session_id.clone(),
                    status: AgentStatus::Cancelled,
                    note: Some(reason.to_string()),
                },
            );
        }
        Ok(ToolOutput {
            content: json!({ "agentId": agent.id, "cancelled": true }).to_string(),
            is_error: false,
            images: Vec::new(),
        })
    }
}

fn agent_statuses(ids: &[String], views: &[Option<AgentView>]) -> Vec<Value> {
    ids.iter()
        .zip(views.iter())
        .map(|(id, view)| match view {
            Some(agent) => json!({
                "agentId": agent.id,
                "status": agent.status.as_str(),
                "reportMessageId": agent.report_message_id,
                "steps": agent.steps,
                "inputTokens": agent.input_tokens,
                "outputTokens": agent.output_tokens,
            }),
            None => json!({ "agentId": id, "status": "missing" }),
        })
        .collect()
}

#[async_trait]
impl ToolPort for SubagentToolsPlugin {
    fn definitions(&self) -> Vec<ToolDefinition> {
        vec![
            tool(
                "Agent",
                "Launch a subagent for a separable piece of work. The subagent runs in its own message thread; you receive a report, not its full trajectory. Choose a model whose scale is no larger than yours. Subagents cannot delegate further. Use wait=true to block until the subagent reaches a terminal state and returns its status and report id; the report text is delivered as a separate message. Without wait, stopping while subagents are active keeps the run waiting for their reports instead of finishing. Delegations default to work_mode=\"read_only\" (write and shell tools hidden); pass work_mode=\"shared\" for tasks that must modify the workspace.",
                json!({
                    "description": { "type": "string", "description": "A short (3-5 word) description of the task" },
                    "prompt": { "type": "string", "description": "The task for the subagent: objective, constraints, acceptance criteria and any context it needs" },
                    "model": { "type": "string", "description": "Model id from the available roster" },
                    "thinking": { "type": "string", "enum": ["off", "low", "medium", "high", "xhigh", "max"] },
                    "work_mode": { "type": "string", "enum": ["read_only", "shared"], "description": "read_only (default) hides write tools; shared permits parallel edits within the assigned scope" },
                    "wait": { "type": "boolean", "description": "Block until the subagent finishes and return its status; the report arrives as a separate message" }
                }),
                vec!["description", "prompt", "model"],
                SideEffect::None,
                vec![ToolCapability::AgentControl],
            ),
            tool(
                "SendMessage",
                "Send a directed message to another agent in this delegation family. There is no broadcast. The recipient sees it in its own thread; if it is idle and the turn is still open, it is woken for a new run.",
                json!({
                    "to": { "type": "string", "description": "Agent id of the recipient" },
                    "message": { "type": "string" }
                }),
                vec!["to", "message"],
                SideEffect::None,
                vec![ToolCapability::AgentMessaging],
            ),
            tool(
                "TaskStop",
                "Cancel a subagent's active run. Only the lead agent may cancel.",
                json!({
                    "task_id": { "type": "string", "description": "Agent id to cancel" },
                    "reason": { "type": "string" }
                }),
                vec!["task_id"],
                SideEffect::None,
                vec![ToolCapability::AgentControl],
            ),
        ]
    }

    async fn invoke(
        &self,
        call: &ToolCall,
        ctx: &ToolContext,
        cancel: CancellationToken,
    ) -> Result<ToolOutput, String> {
        match call.tool_id.as_str() {
            "Agent" => self.delegate(call, ctx, cancel).await,
            "SendMessage" => self.send_message(call, ctx),
            "TaskStop" => self.cancel_agent(call, ctx),
            other => Self::bad(format!("Unknown agent tool: {other}")),
        }
    }
}

impl Plugin for SubagentToolsPlugin {
    fn id(&self) -> &'static str {
        "plugin-subagent"
    }

    fn activate(&self, _ctx: &PluginContext) -> Result<Vec<Contribution>, String> {
        Ok(vec![Contribution {
            plugin_id: self.id().to_string(),
            slot: SLOT_TOOL_PROVIDER.to_string(),
            id: "subagent".to_string(),
        }])
    }
}
