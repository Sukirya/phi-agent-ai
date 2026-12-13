use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use async_trait::async_trait;
use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;

use phi_contracts::plugin::{
    MAX_PROMPT_CHARS, PluginContextInput, PluginContextOutput, PluginPort, SkillContent,
    SkillSummary, ToolAfterHookInput, ToolAfterHookResult, ToolHookDecision, ToolHookInput,
};
use phi_contracts::ports::{ToolCall, ToolContext, ToolDefinition, ToolOutput, ToolPort};
use phi_contracts::util::truncate_chars;
use phi_domain::events::DomainEvent;
use phi_i18n as i18n;
use phi_kernel::event_bus::{EventRecord, EventSink};

use crate::connectors::ConnectorRuntime;
use crate::validation::tool_id_of;
use crate::{
    CONTEXT_HOOK_TIMEOUT, HOOK_TIMEOUT, MAX_TOOL_TIMEOUT, MAX_TOTAL_PROMPT_CHARS, PluginEntry,
    PluginManager, TOOL_TIMEOUT, skills,
};

#[async_trait]
impl PluginPort for PluginManager {
    fn skill_summaries(&self) -> Vec<SkillSummary> {
        let mut out: Vec<SkillSummary> = self
            .tool_entries()
            .into_iter()
            .flat_map(|entry| {
                entry
                    .skills
                    .iter()
                    .map(|meta| meta.summary.clone())
                    .collect::<Vec<_>>()
            })
            .collect();
        out.sort_by(|a, b| a.name.cmp(&b.name));
        out
    }

    fn read_skill(&self, name: &str, resource: Option<&str>) -> Result<SkillContent, String> {
        let (entry, meta) = self
            .find_skill(name)
            .ok_or_else(|| format!("Unknown skill `{name}`"))?;
        if let Some(resource) = resource {
            let body = skills::read_resource(&entry, &meta, resource)?;
            return Ok(SkillContent {
                name: meta.summary.name.clone(),
                body,
                resources: Vec::new(),
            });
        }
        skills::read(&entry, &meta)
    }

    async fn augment_context(
        &self,
        input: PluginContextInput,
        _cancel: CancellationToken,
    ) -> PluginContextOutput {
        let entries: Vec<Arc<PluginEntry>> = self
            .entries
            .read()
            .unwrap()
            .values()
            .filter(|entry| entry.enabled.load(Ordering::Relaxed))
            .cloned()
            .collect();
        if entries.is_empty() {
            return PluginContextOutput::default();
        }
        let mut output = PluginContextOutput::default();
        let mut total = 0usize;
        for entry in &entries {
            let trusted = entry.is_builtin() || entry.trusted.load(Ordering::Relaxed);
            if !trusted {
                continue;
            }
            if let Some(prompt) = &entry.prompt {
                let scope_all = entry.manifest.prompt_scope == "all";
                if (input.is_lead || scope_all) && total + prompt.len() <= MAX_TOTAL_PROMPT_CHARS {
                    output.append.push(prompt.clone());
                    total += prompt.len();
                }
            }
        }
        let skill_index = self.skill_index(false);
        if !skill_index.is_empty() {
            output.append.push(skill_index);
        }
        for entry in &entries {
            let trusted = entry.is_builtin() || entry.trusted.load(Ordering::Relaxed);
            if !trusted
                || !entry
                    .manifest
                    .hooks
                    .iter()
                    .any(|hook| hook == "context.assemble")
            {
                continue;
            }
            let params = json!({
                "event": "context.assemble",
                "payload": {
                    "sessionId": &input.session_id,
                    "runId": &input.run_id,
                    "agentId": &input.agent_id,
                    "workspace": input.workspace.to_string_lossy(),
                    "system": &input.system,
                },
                "config": entry.config_json(),
            });
            if let Ok(value) = self
                .call_plugin(entry.id(), "hook", params, CONTEXT_HOOK_TIMEOUT)
                .await
            {
                if let Some(fragment) = value.get("systemAppend").and_then(Value::as_str) {
                    let fragment = truncate_chars(fragment, MAX_PROMPT_CHARS);
                    if total + fragment.len() <= MAX_TOTAL_PROMPT_CHARS {
                        output.append.push(fragment.clone());
                        total += fragment.len();
                    }
                }
            }
        }
        if let Some(skill) = input.invoked_skill.as_deref() {
            match self.invoked_skill_body(skill) {
                Ok(Some(body)) => output.invoked_skill_body = Some(body),
                Ok(None) => {}
                Err(error) => self.log.warn(&format!("invoked skill failed: {error}")),
            }
        }
        output
    }

    async fn before_tool(
        &self,
        input: ToolHookInput,
        _cancel: CancellationToken,
    ) -> ToolHookDecision {
        let mut current = input.input.clone();
        for (_entry, value) in self
            .run_hook_chain(
                "tool.beforeInvoke",
                json!({
                    "sessionId": &input.session_id,
                    "runId": &input.run_id,
                    "toolId": &input.tool_id,
                    "input": current.clone(),
                }),
                HOOK_TIMEOUT,
            )
            .await
        {
            match value.get("decision").and_then(Value::as_str) {
                Some("deny") => {
                    return ToolHookDecision::Deny(
                        value
                            .get("reason")
                            .and_then(Value::as_str)
                            .unwrap_or("Denied by a plugin hook")
                            .to_string(),
                    );
                }
                Some("modify") => {
                    if let Some(replacement) = value.get("input") {
                        current = replacement.clone();
                    }
                }
                _ => {}
            }
        }
        if current == input.input {
            ToolHookDecision::Allow
        } else {
            ToolHookDecision::Modify(current)
        }
    }

    async fn after_tool(
        &self,
        input: ToolAfterHookInput,
        _cancel: CancellationToken,
    ) -> Option<ToolAfterHookResult> {
        let mut content = input.content.clone();
        let mut is_error = input.is_error;
        let mut changed = false;
        for (_entry, value) in self
            .run_hook_chain(
                "tool.afterInvoke",
                json!({
                    "sessionId": &input.session_id,
                    "runId": &input.run_id,
                    "toolId": &input.tool_id,
                    "input": input.input.clone(),
                    "output": { "content": &content, "isError": is_error },
                }),
                HOOK_TIMEOUT,
            )
            .await
        {
            if let Some(output) = value.get("output") {
                if let Some(next) = output.get("content").and_then(Value::as_str) {
                    content = next.to_string();
                    changed = true;
                }
                if let Some(next) = output.get("isError").and_then(Value::as_bool) {
                    is_error = next;
                    changed = true;
                }
            }
        }
        changed.then_some(ToolAfterHookResult {
            content: Some(content),
            is_error: Some(is_error),
        })
    }
}

#[async_trait]
impl ToolPort for PluginManager {
    fn definitions(&self) -> Vec<ToolDefinition> {
        let mut out = Vec::new();
        for entry in self.tool_entries() {
            for tool in &entry.manifest.tools {
                if !self.tool_visible(&entry, tool) {
                    continue;
                }
                out.push(self.build_tool_definition(&entry, tool));
            }
        }
        if self.has_model_skills() {
            out.push(Self::skill_tool_definition());
        }
        out
    }

    fn supports(&self, tool_id: &str) -> bool {
        tool_id == "Skill" && self.has_model_skills()
            || self.tool_entries().iter().any(|entry| {
                entry.manifest.tools.iter().any(|tool| {
                    self.tool_visible(entry, tool) && tool_id == tool_id_of(entry.id(), &tool.name)
                })
            })
    }

    async fn invoke(
        &self,
        call: &ToolCall,
        ctx: &ToolContext,
        cancel: CancellationToken,
    ) -> Result<ToolOutput, String> {
        if call.tool_id == "Skill" {
            return self.invoke_skill(&call.input);
        }
        let mut found = None;
        for entry in self.tool_entries() {
            for tool in &entry.manifest.tools {
                if tool_id_of(entry.id(), &tool.name) == call.tool_id
                    && self.tool_visible(&entry, tool)
                {
                    found = Some((entry.clone(), tool.clone()));
                    break;
                }
            }
            if found.is_some() {
                break;
            }
        }
        let Some((entry, tool)) = found else {
            return Ok(ToolOutput {
                content: format!("Unknown tool: {}", call.tool_id),
                is_error: true,
                images: Vec::new(),
            });
        };
        if cancel.is_cancelled() {
            return Err("cancelled".to_string());
        }
        let context = ctx.clone();
        let sidecar = self.sidecar_for(&entry).await?;
        let connection = match &tool.connector {
            None => Value::Null,
            Some(connector) => self
                .connectors
                .credentials(entry.id(), connector)
                .await?
                .ok_or_else(|| {
                    i18n::t_args(
                        "The {connector} connector is not connected. Connect it in Settings > Connectors.",
                        &[("connector", connector.clone())],
                    )
                })?,
        };
        if let Some(progress) = &context.progress {
            self.progress
                .lock()
                .unwrap()
                .insert(call.id.clone(), progress.clone());
        }
        let timeout = tool
            .timeout_ms
            .or(entry
                .manifest
                .runtime
                .as_ref()
                .and_then(|runtime| runtime.timeout_ms))
            .map(Duration::from_millis)
            .unwrap_or(TOOL_TIMEOUT)
            .min(MAX_TOOL_TIMEOUT);
        let params = json!({
            "tool": tool.name,
            "callId": call.id,
            "input": call.input,
            "context": {
                "sessionId": context.session_id,
                "turnId": context.turn_id,
                "runId": context.run_id,
                "agentId": context.agent_id,
                "threadId": context.thread_id,
                "workspace": context.workspace.to_string_lossy(),
                "role": format!("{:?}", context.role).to_lowercase(),
                "workMode": format!("{:?}", context.work_mode).to_lowercase(),
            },
            "connection": connection,
            "config": entry.config_json(),
        });
        let result = tokio::select! {
            _ = cancel.cancelled() => {
                sidecar.notify("$/cancel", json!({ "callId": call.id })).await;
                Err("cancelled".to_string())
            }
            result = sidecar.request("tool.invoke", params, timeout) => result,
        };
        self.progress.lock().unwrap().remove(&call.id);
        let value = result.map_err(|error| {
            entry.note_error(&self.log, error.clone());
            error
        })?;
        self.tool_output(value, ctx)
    }
}

#[async_trait]
impl ConnectorRuntime for PluginManager {
    async fn call(
        &self,
        plugin_id: &str,
        method: &str,
        params: Value,
        timeout: Duration,
    ) -> Result<Value, String> {
        self.call_plugin(plugin_id, method, params, timeout).await
    }
}

impl EventSink for PluginManager {
    fn on_event(&self, record: &EventRecord) {
        let Ok(event) = serde_json::from_value::<DomainEvent>(record.payload.clone()) else {
            return;
        };
        match event {
            DomainEvent::RunStarted { run_id } => self.dispatch_event(
                "run.started",
                json!({ "runId": run_id, "sessionId": record.aggregate_id }),
            ),
            DomainEvent::RunSucceeded { run_id } => self.dispatch_event(
                "run.finished",
                json!({ "runId": run_id, "sessionId": record.aggregate_id, "status": "succeeded" }),
            ),
            DomainEvent::RunFailed { run_id, error } => self.dispatch_event(
                "run.finished",
                json!({ "runId": run_id, "sessionId": record.aggregate_id, "status": "failed", "error": error }),
            ),
            DomainEvent::RunAborted {
                run_id,
                reason,
                stop_confirmation,
            } => self.dispatch_event(
                "run.finished",
                json!({
                    "runId": run_id,
                    "sessionId": record.aggregate_id,
                    "status": "cancelled",
                    "reason": reason,
                    "stopConfirmation": stop_confirmation,
                }),
            ),
            DomainEvent::SessionStarted {
                session_id, title, ..
            } => self.dispatch_event(
                "session.created",
                json!({ "sessionId": session_id, "title": title }),
            ),
            DomainEvent::SessionArchived { session_id } => {
                self.dispatch_event("session.ended", json!({ "sessionId": session_id }))
            }
            DomainEvent::MessageAppended {
                session_id,
                message_id,
                role,
                content_ref,
                ..
            } => {
                if matches!(role, phi_domain::message::Role::User) {
                    self.dispatch_event(
                        "message.submitted",
                        json!({
                            "sessionId": session_id,
                            "messageId": message_id,
                            "contentRef": content_ref,
                        }),
                    );
                }
            }
            DomainEvent::AgentCreated {
                agent_id,
                session_id,
                role,
                ..
            } => self.dispatch_event(
                "agent.started",
                json!({ "agentId": agent_id, "sessionId": session_id, "role": format!("{role:?}") }),
            ),
            DomainEvent::AgentReported {
                agent_id,
                session_id,
                status,
                ..
            } => self.dispatch_event(
                "agent.finished",
                json!({ "agentId": agent_id, "sessionId": session_id, "status": format!("{status:?}") }),
            ),
            DomainEvent::ContextCompacted {
                run_id,
                before_chars,
                after_chars,
                ..
            } => self.dispatch_event(
                "context.compacted",
                json!({ "runId": run_id, "beforeChars": before_chars, "afterChars": after_chars }),
            ),
            _ => {}
        }
    }
}
