use std::collections::HashMap;

use phi_domain::agent::{AgentRole, AgentStatus, AgentView, MessageKind, WorkMode};
use phi_domain::events::DomainEvent;
use phi_domain::message::Role;
use phi_domain::view::{ContextUsageView, RunState, RunView, SessionSummary};
use phi_kernel::event_bus::EventRecord;

use super::MAIN_THREAD;

#[derive(Clone)]
pub(super) struct StoredMessage {
    pub(super) id: String,
    pub(super) turn_id: Option<String>,
    pub(super) role: Role,
    pub(super) ts: String,
    pub(super) content_ref: String,
    pub(super) thread_id: String,
    pub(super) agent_id: Option<String>,
    pub(super) to_agent_id: Option<String>,
    pub(super) kind: Option<MessageKind>,
}

#[derive(Clone)]
pub(super) struct RunRecord {
    pub(super) id: String,
    pub(super) turn_id: String,
    pub(super) state: RunState,
    pub(super) steps: u64,
    pub(super) input_tokens: u64,
    pub(super) output_tokens: u64,
    pub(super) cache_read_tokens: u64,
    pub(super) cache_write_tokens: u64,
    pub(super) last_prompt_tokens: u64,
    pub(super) call_ms_total: u64,
    pub(super) call_output_tokens_total: u64,
    pub(super) system_chars: u64,
    pub(super) tools_chars: u64,
    pub(super) history_chars: u64,
    pub(super) context_window: Option<u64>,
    pub(super) pending_approval_id: Option<String>,
    pub(super) retry_at: Option<String>,
    pub(super) retry_attempt: Option<u32>,
    pub(super) retry_error: Option<String>,
    pub(super) error: Option<String>,
    pub(super) stop_confirmation: Option<String>,
    pub(super) started_at: Option<String>,
    pub(super) updated_at: String,
    pub(super) agent_id: Option<String>,
    pub(super) thread_id: String,
    pub(super) parent_run_id: Option<String>,
}

#[derive(Clone)]
pub(super) struct AgentRecord {
    pub(super) id: String,
    pub(super) session_id: String,
    pub(super) turn_id: String,
    pub(super) role: AgentRole,
    pub(super) parent_agent_id: Option<String>,
    pub(super) root_agent_id: String,
    pub(super) model: String,
    pub(super) thinking: Option<String>,
    pub(super) thread_id: String,
    pub(super) work_mode: WorkMode,
    pub(super) status: AgentStatus,
    pub(super) report_to: Option<String>,
    pub(super) spawned_by_run_id: String,
    pub(super) report_message_id: Option<String>,
    pub(super) steps: u64,
    pub(super) input_tokens: u64,
    pub(super) output_tokens: u64,
    pub(super) created_at: String,
    pub(super) updated_at: String,
}

#[derive(Clone)]
pub(super) struct StoredSession {
    pub(super) id: String,
    pub(super) owner_node_id: String,
    pub(super) title: String,
    pub(super) created_at: String,
    pub(super) updated_at: String,
    pub(super) messages: Vec<StoredMessage>,
    pub(super) runs: HashMap<String, RunRecord>,
    pub(super) run_order: Vec<String>,
    pub(super) agents: HashMap<String, AgentRecord>,
    pub(super) turn_count: u64,
}

#[derive(Default)]
pub(super) struct Projection {
    pub(super) sessions: HashMap<String, StoredSession>,
    pub(super) run_sessions: HashMap<String, String>,
    pub(super) agent_sessions: HashMap<String, String>,
}

pub(super) fn summary_of(session: &StoredSession) -> SessionSummary {
    SessionSummary {
        id: session.id.clone(),
        title: session.title.clone(),
        created_at: session.created_at.clone(),
        updated_at: session.updated_at.clone(),
        message_count: session
            .messages
            .iter()
            .filter(|message| message.thread_id == MAIN_THREAD)
            .count(),
        last_run_state: session
            .run_order
            .iter()
            .rev()
            .filter_map(|id| session.runs.get(id))
            .find(|run| run.parent_run_id.is_none())
            .map(|r| r.state.clone()),
    }
}

pub(super) fn context_usage_of(session: &StoredSession) -> Option<ContextUsageView> {
    let run = session
        .run_order
        .iter()
        .rev()
        .filter_map(|id| session.runs.get(id))
        .find(|run| run.parent_run_id.is_none())?;

    let mut total_input = 0_u64;
    let mut total_output = 0_u64;
    let mut total_prompt = 0_u64;
    let mut total_cache_read = 0_u64;
    let mut call_ms = 0_u64;
    let mut call_output = 0_u64;
    for candidate in session.runs.values() {
        total_input = total_input.saturating_add(candidate.input_tokens);
        total_output = total_output.saturating_add(candidate.output_tokens);
        total_prompt = total_prompt.saturating_add(
            candidate
                .input_tokens
                .saturating_add(candidate.cache_read_tokens)
                .saturating_add(candidate.cache_write_tokens),
        );
        total_cache_read = total_cache_read.saturating_add(candidate.cache_read_tokens);
        call_ms = call_ms.saturating_add(candidate.call_ms_total);
        call_output = call_output.saturating_add(candidate.call_output_tokens_total);
    }

    let cache_hit = if total_prompt > 0 {
        total_cache_read as f64 / total_prompt as f64
    } else {
        0.0
    };
    let average_tps = if call_ms > 0 {
        call_output as f64 / (call_ms as f64 / 1000.0)
    } else {
        0.0
    };

    Some(ContextUsageView {
        context_window: run.context_window,
        used_tokens: run.last_prompt_tokens,
        system_chars: run.system_chars,
        tools_chars: run.tools_chars,
        history_chars: run.history_chars,
        turns: session.turn_count,
        steps: run.steps,
        total_tokens: total_input.saturating_add(total_output),
        average_tps,
        cache_hit,
    })
}

pub(super) fn apply_record(
    projection: &mut Projection,
    record: &EventRecord,
) -> Result<(), String> {
    let event: DomainEvent = serde_json::from_value(record.payload.clone())
        .map_err(|error| format!("event {}: {error}", record.event_id))?;

    match event {
        DomainEvent::SessionStarted {
            session_id,
            owner_node_id,
            title,
        } => {
            projection
                .sessions
                .entry(session_id.clone())
                .or_insert_with(|| StoredSession {
                    id: session_id,
                    owner_node_id,
                    title,
                    created_at: record.ts.clone(),
                    updated_at: record.ts.clone(),
                    messages: Vec::new(),
                    runs: HashMap::new(),
                    run_order: Vec::new(),
                    agents: HashMap::new(),
                    turn_count: 0,
                });
        }
        DomainEvent::SessionRenamed {
            session_id,
            title,
            source: _,
        } => {
            if let Some(session) = projection.sessions.get_mut(&session_id) {
                session.title = title;
                session.updated_at = record.ts.clone();
            }
        }
        DomainEvent::SessionArchived { session_id } => {
            projection.sessions.remove(&session_id);
            projection
                .run_sessions
                .retain(|_, owner| owner != &session_id);
            projection
                .agent_sessions
                .retain(|_, owner| owner != &session_id);
        }
        DomainEvent::TurnStarted {
            session_id, index, ..
        } => {
            if let Some(session) = projection.sessions.get_mut(&session_id) {
                session.turn_count = session.turn_count.max(index);
                session.updated_at = record.ts.clone();
            }
        }
        DomainEvent::MessageAppended {
            session_id,
            turn_id,
            message_id,
            role,
            content_ref,
            thread_id,
            agent_id,
            to_agent_id,
            kind,
        } => {
            if let Some(session) = projection.sessions.get_mut(&session_id) {
                session.messages.push(StoredMessage {
                    id: message_id,
                    turn_id,
                    role,
                    ts: record.ts.clone(),
                    content_ref,
                    thread_id: thread_id.unwrap_or_else(|| MAIN_THREAD.to_string()),
                    agent_id,
                    to_agent_id,
                    kind,
                });
                session.updated_at = record.ts.clone();
            }
        }
        DomainEvent::AgentCreated {
            agent_id,
            session_id,
            turn_id,
            role,
            parent_agent_id,
            root_agent_id,
            model,
            thinking,
            thread_id,
            work_mode,
            report_to,
            spawned_by_run_id,
        } => {
            projection
                .agent_sessions
                .insert(agent_id.clone(), session_id.clone());
            if let Some(session) = projection.sessions.get_mut(&session_id) {
                session.agents.insert(
                    agent_id.clone(),
                    AgentRecord {
                        id: agent_id,
                        session_id,
                        turn_id,
                        role,
                        parent_agent_id,
                        root_agent_id,
                        model,
                        thinking,
                        thread_id,
                        work_mode,
                        status: AgentStatus::Created,
                        report_to,
                        spawned_by_run_id,
                        report_message_id: None,
                        steps: 0,
                        input_tokens: 0,
                        output_tokens: 0,
                        created_at: record.ts.clone(),
                        updated_at: record.ts.clone(),
                    },
                );
                session.updated_at = record.ts.clone();
            }
        }
        DomainEvent::AgentStatusChanged {
            agent_id,
            session_id,
            status,
            note: _,
        } => {
            if let Some(session) = projection.sessions.get_mut(&session_id) {
                if let Some(agent) = session.agents.get_mut(&agent_id) {
                    agent.status = status;
                    agent.updated_at = record.ts.clone();
                }
                session.updated_at = record.ts.clone();
            }
        }
        DomainEvent::AgentReported {
            agent_id,
            session_id,
            status,
            report_message_id,
            ..
        } => {
            if let Some(session) = projection.sessions.get_mut(&session_id) {
                if let Some(agent) = session.agents.get_mut(&agent_id) {
                    agent.status = status;
                    agent.report_message_id = Some(report_message_id);
                    agent.updated_at = record.ts.clone();
                }
                session.updated_at = record.ts.clone();
            }
        }
        DomainEvent::RunScheduled {
            run_id,
            session_id,
            turn_id,
            agent_id,
            thread_id,
            parent_run_id,
        } => {
            projection
                .run_sessions
                .insert(run_id.clone(), session_id.clone());
            if let Some(session) = projection.sessions.get_mut(&session_id) {
                if !session.runs.contains_key(&run_id) {
                    session.run_order.push(run_id.clone());
                }
                session.runs.insert(
                    run_id.clone(),
                    RunRecord {
                        id: run_id,
                        turn_id,
                        state: RunState::Scheduled,
                        steps: 0,
                        input_tokens: 0,
                        output_tokens: 0,
                        cache_read_tokens: 0,
                        cache_write_tokens: 0,
                        last_prompt_tokens: 0,
                        call_ms_total: 0,
                        call_output_tokens_total: 0,
                        system_chars: 0,
                        tools_chars: 0,
                        history_chars: 0,
                        context_window: None,
                        pending_approval_id: None,
                        retry_at: None,
                        retry_attempt: None,
                        retry_error: None,
                        error: None,
                        stop_confirmation: None,
                        started_at: None,
                        updated_at: record.ts.clone(),
                        agent_id,
                        thread_id: thread_id.unwrap_or_else(|| MAIN_THREAD.to_string()),
                        parent_run_id,
                    },
                );
                session.updated_at = record.ts.clone();
            }
        }
        DomainEvent::RunStarted { run_id } => {
            update_run(projection, record, &run_id, |run| {
                run.state = RunState::Running;
                run.started_at = Some(record.ts.clone());
            });
            sync_agent_status(projection, &run_id, AgentStatus::Running, &record.ts);
        }
        DomainEvent::RunResumed { run_id, .. } => {
            update_run(projection, record, &run_id, |run| {
                run.state = RunState::Running;
                run.pending_approval_id = None;
            });
            sync_agent_status(projection, &run_id, AgentStatus::Running, &record.ts);
        }
        DomainEvent::StepCompleted { run_id, .. } => {
            update_run(projection, record, &run_id, |_| {});
        }
        DomainEvent::StepStarted { run_id, index, .. } => {
            update_run(projection, record, &run_id, |run| {
                run.steps = index;
                if run.state == RunState::Scheduled {
                    run.state = RunState::Running;
                }
            });
            update_agent_for_run(projection, &run_id, &record.ts, |agent, run| {
                agent.steps = agent.steps.max(run.steps);
            });
            sync_agent_status(projection, &run_id, AgentStatus::Running, &record.ts);
        }
        DomainEvent::RunWaitingApproval {
            run_id,
            approval_id,
        } => {
            update_run(projection, record, &run_id, |run| {
                run.state = RunState::WaitingApproval;
                run.pending_approval_id = Some(approval_id);
            });
            sync_agent_status(
                projection,
                &run_id,
                AgentStatus::WaitingApproval,
                &record.ts,
            );
        }
        DomainEvent::ModelCallIssued {
            run_id,
            system_chars,
            tools_chars,
            history_chars,
            context_window,
            ..
        } => {
            update_run(projection, record, &run_id, |run| {
                run.system_chars = system_chars;
                run.tools_chars = tools_chars;
                run.history_chars = history_chars;
                run.context_window = context_window;
            });
        }
        DomainEvent::ModelCallFailed {
            run_id,
            error,
            retry_at,
            retry_attempt,
            ..
        } => {
            update_run(projection, record, &run_id, |run| {
                run.retry_at = retry_at;
                run.retry_attempt = retry_attempt;
                run.retry_error = Some(error);
            });
        }
        DomainEvent::ModelCallReturned {
            run_id,
            input_tokens,
            output_tokens,
            cache_read_tokens,
            cache_write_tokens,
            duration_ms,
            ..
        } => {
            update_run(projection, record, &run_id, |run| {
                run.retry_at = None;
                run.retry_attempt = None;
                run.retry_error = None;
                run.input_tokens += input_tokens;
                run.output_tokens += output_tokens;
                run.cache_read_tokens += cache_read_tokens;
                run.cache_write_tokens += cache_write_tokens;
                run.last_prompt_tokens = input_tokens
                    .saturating_add(cache_read_tokens)
                    .saturating_add(cache_write_tokens);
                run.call_ms_total = run.call_ms_total.saturating_add(duration_ms);
                run.call_output_tokens_total =
                    run.call_output_tokens_total.saturating_add(output_tokens);
            });
            update_agent_for_run(projection, &run_id, &record.ts, |agent, _| {
                agent.input_tokens += input_tokens;
                agent.output_tokens += output_tokens;
            });
        }
        DomainEvent::RunSucceeded { run_id } => {
            update_run(projection, record, &run_id, |run| {
                run.state = RunState::Succeeded;
                run.pending_approval_id = None;
            });
            sync_agent_status(projection, &run_id, AgentStatus::Succeeded, &record.ts);
        }
        DomainEvent::RunFailed { run_id, error } => {
            update_run(projection, record, &run_id, |run| {
                run.state = RunState::Failed;
                run.error = Some(error);
                run.pending_approval_id = None;
            });
            sync_agent_status(projection, &run_id, AgentStatus::Failed, &record.ts);
        }
        DomainEvent::RunAborted {
            run_id,
            reason,
            stop_confirmation,
        } => {
            update_run(projection, record, &run_id, |run| {
                run.state = RunState::Aborted;
                run.error = Some(reason);
                run.stop_confirmation = Some(stop_confirmation);
                run.pending_approval_id = None;
            });
            sync_agent_status(projection, &run_id, AgentStatus::Cancelled, &record.ts);
        }
        DomainEvent::RunAwaitingReconciliation { run_id, note } => {
            update_run(projection, record, &run_id, |run| {
                run.state = RunState::AwaitingReconciliation;
                run.error = Some(note);
                run.pending_approval_id = None;
            });
            sync_agent_status(projection, &run_id, AgentStatus::Failed, &record.ts);
        }
        DomainEvent::RunInterrupted {
            run_id,
            session_id,
            note,
        } => {
            if let Some(session) = projection.sessions.get_mut(&session_id) {
                if let Some(run) = session.runs.get_mut(&run_id) {
                    run.state = RunState::AwaitingReconciliation;
                    run.error = Some(note);
                    run.pending_approval_id = None;
                    run.updated_at = record.ts.clone();
                }
                session.updated_at = record.ts.clone();
            }
            sync_agent_status(projection, &run_id, AgentStatus::Interrupted, &record.ts);
        }
        _ => {
            if let Some(session) = projection.sessions.get_mut(&record.aggregate_id) {
                session.updated_at = record.ts.clone();
            }
        }
    }
    Ok(())
}

fn update_run(
    projection: &mut Projection,
    record: &EventRecord,
    run_id: &str,
    mutate: impl FnOnce(&mut RunRecord),
) {
    if let Some(session) = projection.sessions.get_mut(&record.aggregate_id) {
        if let Some(run) = session.runs.get_mut(run_id) {
            mutate(run);
            run.updated_at = record.ts.clone();
        }
        session.updated_at = record.ts.clone();
    }
}

fn update_agent_for_run(
    projection: &mut Projection,
    run_id: &str,
    ts: &str,
    mutate: impl FnOnce(&mut AgentRecord, &RunRecord),
) {
    let Some(session_id) = projection.run_sessions.get(run_id).cloned() else {
        return;
    };
    let Some(session) = projection.sessions.get_mut(&session_id) else {
        return;
    };
    let Some(run) = session.runs.get(run_id) else {
        return;
    };
    let Some(agent_id) = run.agent_id.clone() else {
        return;
    };
    if let Some(agent) = session.agents.get_mut(&agent_id) {
        mutate(agent, run);
        agent.updated_at = ts.to_string();
    }
}

fn sync_agent_status(projection: &mut Projection, run_id: &str, status: AgentStatus, ts: &str) {
    update_agent_for_run(projection, run_id, ts, |agent, _| {
        agent.status = status;
    });
}

pub(super) fn agent_view(agent: &AgentRecord) -> AgentView {
    AgentView {
        id: agent.id.clone(),
        session_id: agent.session_id.clone(),
        turn_id: agent.turn_id.clone(),
        role: agent.role,
        parent_agent_id: agent.parent_agent_id.clone(),
        root_agent_id: agent.root_agent_id.clone(),
        model: agent.model.clone(),
        thinking: agent.thinking.clone(),
        thread_id: agent.thread_id.clone(),
        work_mode: agent.work_mode,
        status: agent.status,
        report_to: agent.report_to.clone(),
        spawned_by_run_id: agent.spawned_by_run_id.clone(),
        report_message_id: agent.report_message_id.clone(),
        steps: agent.steps,
        input_tokens: agent.input_tokens,
        output_tokens: agent.output_tokens,
        created_at: agent.created_at.clone(),
        updated_at: agent.updated_at.clone(),
    }
}

pub(super) fn run_view(r: &RunRecord) -> RunView {
    RunView {
        id: r.id.clone(),
        turn_id: r.turn_id.clone(),
        state: r.state.clone(),
        steps: r.steps,
        input_tokens: r.input_tokens,
        output_tokens: r.output_tokens,
        cache_read_tokens: r.cache_read_tokens,
        cache_write_tokens: r.cache_write_tokens,
        pending_approval_id: r.pending_approval_id.clone(),
        retry_at: r.state.is_active().then(|| r.retry_at.clone()).flatten(),
        retry_attempt: r.state.is_active().then_some(r.retry_attempt).flatten(),
        retry_error: r.state.is_active().then(|| r.retry_error.clone()).flatten(),
        error: r.error.clone(),
        stop_confirmation: r.stop_confirmation.clone(),
        started_at: r.started_at.clone(),
        updated_at: r.updated_at.clone(),
        agent_id: r.agent_id.clone(),
        thread_id: Some(r.thread_id.clone()),
        parent_run_id: r.parent_run_id.clone(),
    }
}
