use serde_json::Value;

use crate::tools::api::{ToolCapability, ToolDefinition};
use phi_domain::agent::{AgentRole, AgentStatus, WorkMode};
use phi_domain::events::DomainEvent;
use phi_domain::view::RunState;

use super::RunContext;

pub(super) fn set_status(ctx: &RunContext, state: RunState) {
    let mut status = ctx.status.lock().unwrap();
    status.state = state;
}

pub(super) fn publish_agent_status(ctx: &RunContext, status: AgentStatus, note: Option<String>) {
    let _ = ctx.bus.publish(
        &ctx.session_id,
        "plugin-loop",
        &DomainEvent::AgentStatusChanged {
            agent_id: ctx.agent_id.clone(),
            session_id: ctx.session_id.clone(),
            status,
            note,
        },
    );
}

pub(super) fn set_status_progress(ctx: &RunContext, steps: u64) {
    let mut status = ctx.status.lock().unwrap();
    status.steps = steps;
    if status.state == RunState::Scheduled {
        status.state = RunState::Running;
    }
}

pub(super) fn env_u64(key: &str, default: u64) -> u64 {
    std::env::var(key)
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(default)
}

pub(super) fn env_bool(key: &str, default: bool) -> bool {
    std::env::var(key)
        .ok()
        .map(|value| {
            let value = value.trim().to_ascii_lowercase();
            !(value == "0" || value == "false" || value == "off" || value == "no")
        })
        .unwrap_or(default)
}

pub(super) fn env_f64(key: &str, default: f64) -> f64 {
    std::env::var(key)
        .ok()
        .and_then(|value| value.parse::<f64>().ok())
        .filter(|value| value.is_finite() && *value >= 0.0)
        .unwrap_or(default)
}

pub(super) fn image_ready(ctx: &RunContext) -> bool {
    ctx.deps
        .image
        .as_ref()
        .map(|image| image.status().ready)
        .unwrap_or(false)
}

pub(super) fn web_tool_ready(ctx: &RunContext, tool: &ToolDefinition) -> bool {
    let Some(web) = ctx.deps.web.as_ref() else {
        return false;
    };
    match tool.id.as_str() {
        "WebSearch" => web.search_ready(),
        "WebFetch" => web.fetch_ready(),
        _ => false,
    }
}

pub(super) fn tool_allowed(ctx: &RunContext, image_ready: bool, tool: &ToolDefinition) -> bool {
    if !ctx.fusion && tool.capabilities.contains(&ToolCapability::AgentControl) {
        return false;
    }
    if ctx.role == AgentRole::Subagent
        && tool.capabilities.iter().any(|capability| {
            matches!(
                capability,
                ToolCapability::AgentControl | ToolCapability::ExternalEgress
            )
        })
    {
        return false;
    }
    if ctx.work_mode == WorkMode::ReadOnly
        && tool.capabilities.iter().any(|capability| {
            matches!(
                capability,
                ToolCapability::WorkspaceWrite
                    | ToolCapability::Shell
                    | ToolCapability::ShellManage
            )
        })
    {
        return false;
    }
    if !image_ready && tool.capabilities.contains(&ToolCapability::ImageGeneration) {
        return false;
    }
    if tool.capabilities.contains(&ToolCapability::WebAccess) && !web_tool_ready(ctx, tool) {
        return false;
    }
    true
}

pub(super) fn resolve_tool_search(ctx: &RunContext, input: &Value) -> Vec<ToolDefinition> {
    let query = input
        .get("query")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let max_results = input
        .get("max_results")
        .and_then(Value::as_u64)
        .unwrap_or(crate::tools::builtins::search::default_max_results() as u64)
        as usize;
    let definitions = ctx.deps.tools.definitions();
    crate::tools::builtins::search::matches(&definitions, query, max_results)
        .into_iter()
        .filter(|definition| tool_allowed(ctx, image_ready(ctx), definition))
        .collect()
}
