use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::{Arc, Mutex, RwLock};

use phi_contracts::SLOT_SESSION_STORE;
use phi_contracts::ports::{SessionPort, TurnInfo};
use phi_domain::agent::{AgentRole, AgentStatus, AgentView, MessageKind, WorkMode};
use phi_domain::events::DomainEvent;
use phi_domain::message::{ChatMessage, ContentBlock, Role};
use phi_domain::view::{
    ContextUsageView, MessageView, RunState, RunView, SessionSummary, SessionView,
};
use phi_i18n as i18n;
use phi_kernel::event_bus::{EventBus, EventRecord, EventSink};
use phi_kernel::lifecycle::{Plugin, PluginContext};
use phi_kernel::ports::{BlobPort, IdPort};
use phi_kernel::registry::Contribution;

#[derive(Clone)]
struct StoredMessage {
    id: String,
    turn_id: Option<String>,
    role: Role,
    ts: String,
    content_ref: String,
    thread_id: String,
    agent_id: Option<String>,
    to_agent_id: Option<String>,
    kind: Option<MessageKind>,
}

const MAIN_THREAD: &str = "main";
/// Bound the resolved-block cache. A long-lived process can otherwise retain
/// every message body it has ever displayed. Oldest entries are evicted first;
/// an evicted entry is simply re-read from the blob store on demand.
const BLOCK_CACHE_LIMIT: usize = 4096;

fn thread_of(message: &StoredMessage) -> &str {
    &message.thread_id
}

#[derive(Clone)]
struct RunRecord {
    live_call: Option<String>,
    live_text: String,
    live_sequence: u32,
    id: String,
    turn_id: String,
    state: RunState,
    steps: u64,
    input_tokens: u64,
    output_tokens: u64,
    cache_read_tokens: u64,
    cache_write_tokens: u64,
    /// Prompt size of the most recent model call (input + cache read/write).
    last_prompt_tokens: u64,
    /// Sum of model call durations and the output they produced, used for the
    /// session's average throughput.
    call_ms_total: u64,
    call_output_tokens_total: u64,
    system_chars: u64,
    tools_chars: u64,
    history_chars: u64,
    context_window: Option<u64>,
    pending_approval_id: Option<String>,
    retry_at: Option<String>,
    retry_attempt: Option<u32>,
    retry_error: Option<String>,
    error: Option<String>,
    stop_confirmation: Option<String>,
    started_at: Option<String>,
    updated_at: String,
    agent_id: Option<String>,
    thread_id: String,
    parent_run_id: Option<String>,
}

#[derive(Clone)]
struct AgentRecord {
    id: String,
    session_id: String,
    turn_id: String,
    role: AgentRole,
    parent_agent_id: Option<String>,
    root_agent_id: String,
    model: String,
    thinking: Option<String>,
    thread_id: String,
    work_mode: WorkMode,
    status: AgentStatus,
    report_to: Option<String>,
    spawned_by_run_id: String,
    report_message_id: Option<String>,
    steps: u64,
    input_tokens: u64,
    output_tokens: u64,
    created_at: String,
    updated_at: String,
}

impl RunRecord {
    fn is_active(&self) -> bool {
        self.state.is_active()
    }

    fn is_terminal(&self) -> bool {
        self.state.is_terminal()
    }
}

#[derive(Clone)]
struct StoredSession {
    id: String,
    owner_node_id: String,
    title: String,
    title_source: String,
    created_at: String,
    updated_at: String,
    messages: Vec<StoredMessage>,
    runs: HashMap<String, RunRecord>,
    run_order: Vec<String>,
    agents: HashMap<String, AgentRecord>,
    turn_count: u64,
}

#[derive(Default)]
struct Projection {
    sessions: HashMap<String, StoredSession>,
    /// Secondary indexes so run/agent lookups do not scan every session.
    run_sessions: HashMap<String, String>,
    agent_sessions: HashMap<String, String>,
}

/// Session read model, rebuilt by folding the journal.
///
/// Session is the consistency boundary for v1 (ADR-0011): run/tool/approval
/// events on a session line all use the session id as aggregate id.
pub struct SessionPlugin {
    bus: Arc<EventBus>,
    ids: Arc<dyn IdPort>,
    blob: Arc<dyn BlobPort>,
    node_id: String,
    state: RwLock<Projection>,
    /// Resolved message content, keyed by blob ref. The webview pulls a full
    /// session snapshot on every event; without this cache each pull would
    /// re-read every message file from disk.
    blocks: RwLock<HashMap<String, Vec<ContentBlock>>>,
    /// Insertion order for bounded eviction of `blocks`.
    block_order: Mutex<VecDeque<String>>,
}

impl SessionPlugin {
    pub fn new(
        bus: Arc<EventBus>,
        ids: Arc<dyn IdPort>,
        blob: Arc<dyn BlobPort>,
        node_id: String,
    ) -> Self {
        Self {
            bus,
            ids,
            blob,
            node_id,
            state: RwLock::new(Projection::default()),
            blocks: RwLock::new(HashMap::new()),
            block_order: Mutex::new(VecDeque::new()),
        }
    }

    pub fn load(&self, records: &[EventRecord]) {
        let mut projection = self.state.write().unwrap();
        for record in records {
            if let Err(error) = apply_record(&mut projection, record) {
                self.bus.log().warn(&format!(
                    "skipping unprojectable event {}: {error}",
                    record.event_id
                ));
            }
        }
    }

    /// On startup, a run without a terminal event means we crashed mid-flight.
    /// Never auto-retry: mark it for human reconciliation (I-5-4 / I-3-8).
    pub fn recover_interrupted(&self) -> usize {
        let mut pending: Vec<(String, String, RunState)> = Vec::new();
        {
            let projection = self.state.read().unwrap();
            for session in projection.sessions.values() {
                for run_id in &session.run_order {
                    if let Some(run) = session.runs.get(run_id) {
                        if !run.is_terminal() {
                            pending.push((session.id.clone(), run.id.clone(), run.state.clone()));
                        }
                    }
                }
            }
        }

        for (session_id, run_id, state) in &pending {
            let note = if *state == RunState::WaitingApproval {
                i18n::t(
                    "The process restarted while an approval was pending; the action was not executed. Review it and send the request again.",
                )
            } else {
                i18n::t(
                    "The process restarted before the run finished; side effects are unknown. Inspect the workspace before retrying.",
                )
            };
            let _ = self.bus.publish(
                session_id,
                "plugin-session",
                &DomainEvent::RunInterrupted {
                    run_id: run_id.clone(),
                    session_id: session_id.clone(),
                    note: note.to_string(),
                },
            );
        }

        // An agent can be left in an active state if the process died before
        // its run started, or between a terminal run event and the status
        // sync.
        let stranded: Vec<(String, String)> = {
            let projection = self.state.read().unwrap();
            let mut out = Vec::new();
            for session in projection.sessions.values() {
                for agent in session.agents.values() {
                    if agent.status.is_active()
                        && !session.runs.values().any(|run| {
                            run.agent_id.as_deref() == Some(agent.id.as_str()) && run.is_active()
                        })
                    {
                        out.push((session.id.clone(), agent.id.clone()));
                    }
                }
            }
            out
        };
        for (session_id, agent_id) in stranded {
            let _ = self.bus.publish(
                &session_id,
                "plugin-session",
                &DomainEvent::AgentStatusChanged {
                    agent_id,
                    session_id: session_id.clone(),
                    status: AgentStatus::Interrupted,
                    note: Some(i18n::t(
                        "The process restarted while this agent was active; it was not resumed.",
                    )),
                },
            );
        }

        // A crash or a failed result append can leave an unpaired tool_use.
        // Repair every session, not only the ones with a still-active run: the
        // append may have failed after the run was already marked terminal,
        // and the provider would reject the next model call. The repair is
        // idempotent.
        let all_sessions: Vec<String> = {
            let projection = self.state.read().unwrap();
            projection.sessions.keys().cloned().collect()
        };
        for session_id in &all_sessions {
            let _ = self.repair_unpaired_tool_uses(session_id);
        }
        pending.len()
    }

    fn repair_unpaired_tool_uses(&self, session_id: &str) -> Result<usize, String> {
        let stored = {
            let projection = self.state.read().unwrap();
            match projection.sessions.get(session_id) {
                Some(session) => session.messages.clone(),
                None => return Ok(0),
            }
        };

        let mut resolved: HashSet<String> = HashSet::new();
        for message in &stored {
            for block in self.resolve_blocks(&message.content_ref) {
                if let ContentBlock::ToolResult { tool_use_id, .. } = block {
                    resolved.insert(tool_use_id);
                }
            }
        }

        let mut missing: HashMap<String, Vec<String>> = HashMap::new();
        for message in &stored {
            for block in self.resolve_blocks(&message.content_ref) {
                if let ContentBlock::ToolUse { id, .. } = block {
                    if !resolved.contains(&id) {
                        let thread = message.thread_id.clone();
                        let entries = missing.entry(thread).or_default();
                        if !entries.contains(&id) {
                            entries.push(id);
                        }
                    }
                }
            }
        }
        if missing.is_empty() {
            return Ok(0);
        }

        let mut repaired = 0usize;
        for (thread_id, ids) in missing {
            let blocks = ids
                .iter()
                .map(|tool_use_id| {
                    ContentBlock::tool_result(
                        tool_use_id.clone(),
                        i18n::t("Run interrupted before the tool result was recorded; the action may have executed. The run needs manual reconciliation and will not be retried automatically."),
                        true,
                    )
                })
                .collect();
            self.append_message_in_thread(
                session_id,
                None,
                &thread_id,
                None,
                None,
                Some(MessageKind::Tool),
                Role::User,
                blocks,
            )?;
            repaired += ids.len();
        }
        Ok(repaired)
    }

    fn summary_of(session: &StoredSession) -> SessionSummary {
        SessionSummary {
            id: session.id.clone(),
            title: session.title.clone(),
            created_at: session.created_at.clone(),
            updated_at: session.updated_at.clone(),
            message_count: session
                .messages
                .iter()
                .filter(|message| thread_of(message) == MAIN_THREAD)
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

    /// Latest lead-run prompt composition plus session-wide throughput.
    /// Composition is exposed as character counts; the UI estimates the token
    /// split. `used_tokens` comes from the provider's own usage report.
    fn context_usage_of(session: &StoredSession) -> Option<ContextUsageView> {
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
}

impl SessionPort for SessionPlugin {
    fn node_id(&self) -> String {
        self.node_id.clone()
    }

    fn create_session(&self, title: &str) -> Result<SessionSummary, String> {
        let session_id = self.ids.new_id("sess");
        let title = title.trim();
        let title = if title.is_empty() {
            i18n::t("New session")
        } else {
            title.to_string()
        };
        self.bus.publish(
            &session_id,
            "plugin-session",
            &DomainEvent::SessionStarted {
                session_id: session_id.clone(),
                owner_node_id: self.node_id.clone(),
                title,
            },
        )?;
        self.list_sessions()
            .into_iter()
            .find(|s| s.id == session_id)
            .ok_or_else(|| i18n::t("Session projection did not materialize"))
    }

    fn list_sessions(&self) -> Vec<SessionSummary> {
        let projection = self.state.read().unwrap();
        let mut sessions: Vec<SessionSummary> =
            projection.sessions.values().map(Self::summary_of).collect();
        sessions.sort_by(|a, b| b.updated_at.cmp(&a.updated_at));
        sessions
    }

    fn rename_session(&self, session_id: &str, title: &str, source: &str) -> Result<(), String> {
        let title = title.trim();
        if title.is_empty() {
            return Err(i18n::t("Session title is empty"));
        }
        self.bus.publish(
            session_id,
            "plugin-session",
            &DomainEvent::SessionRenamed {
                session_id: session_id.to_string(),
                title: title.to_string(),
                source: source.to_string(),
            },
        )?;
        Ok(())
    }

    fn delete_session(&self, session_id: &str) -> Result<bool, String> {
        let exists = {
            let projection = self.state.read().unwrap();
            projection.sessions.contains_key(session_id)
        };
        if !exists {
            return Err(i18n::t_args(
                "Unknown session: {id}",
                &[("id", session_id.to_string())],
            ));
        }
        if self.active_run(session_id).is_some() {
            return Err(i18n::t(
                "The session has an active run; cancel it before deleting",
            ));
        }
        self.bus.publish(
            session_id,
            "plugin-session",
            &DomainEvent::SessionArchived {
                session_id: session_id.to_string(),
            },
        )?;
        Ok(true)
    }

    fn get_session(&self, session_id: &str) -> Option<SessionView> {
        let stored = {
            let projection = self.state.read().unwrap();
            projection.sessions.get(session_id)?.clone()
        };

        let messages = stored
            .messages
            .iter()
            .filter(|message| thread_of(message) == MAIN_THREAD)
            .map(|m| MessageView {
                id: m.id.clone(),
                turn_id: m.turn_id.clone(),
                role: m.role,
                ts: m.ts.clone(),
                blocks: self.resolve_blocks(&m.content_ref),
                thread_id: Some(m.thread_id.clone()),
                agent_id: m.agent_id.clone(),
                to_agent_id: m.to_agent_id.clone(),
                kind: m.kind,
            })
            .collect();

        let runs = stored
            .run_order
            .iter()
            .filter_map(|id| stored.runs.get(id))
            .map(run_view)
            .collect();

        let mut agents: Vec<AgentView> = stored.agents.values().map(agent_view).collect();
        agents.sort_by(|a, b| a.created_at.cmp(&b.created_at));

        Some(SessionView {
            id: stored.id.clone(),
            owner_node_id: stored.owner_node_id.clone(),
            title: stored.title.clone(),
            created_at: stored.created_at.clone(),
            updated_at: stored.updated_at.clone(),
            messages,
            runs,
            agents,
            context_usage: Self::context_usage_of(&stored),
        })
    }

    fn start_turn(&self, session_id: &str) -> Result<TurnInfo, String> {
        let index = {
            let projection = self.state.read().unwrap();
            let session = projection.sessions.get(session_id).ok_or_else(|| {
                i18n::t_args("Unknown session: {id}", &[("id", session_id.to_string())])
            })?;
            session.turn_count + 1
        };
        let turn_id = self.ids.new_id("turn");
        self.bus.publish(
            session_id,
            "plugin-session",
            &DomainEvent::TurnStarted {
                session_id: session_id.to_string(),
                turn_id: turn_id.clone(),
                index,
            },
        )?;
        Ok(TurnInfo { turn_id, index })
    }

    fn append_message(
        &self,
        session_id: &str,
        turn_id: Option<&str>,
        role: Role,
        blocks: Vec<ContentBlock>,
    ) -> Result<String, String> {
        self.append_message_in_thread(
            session_id,
            turn_id,
            MAIN_THREAD,
            None,
            None,
            None,
            role,
            blocks,
        )
    }

    fn append_message_in_thread(
        &self,
        session_id: &str,
        turn_id: Option<&str>,
        thread_id: &str,
        agent_id: Option<&str>,
        to_agent_id: Option<&str>,
        kind: Option<MessageKind>,
        role: Role,
        blocks: Vec<ContentBlock>,
    ) -> Result<String, String> {
        {
            let projection = self.state.read().unwrap();
            if !projection.sessions.contains_key(session_id) {
                return Err(i18n::t_args(
                    "Unknown session: {id}",
                    &[("id", session_id.to_string())],
                ));
            }
        }
        let raw = serde_json::to_vec(&blocks).map_err(|e| e.to_string())?;
        let content_ref = self.blob.put(&raw)?;
        self.cache_blocks(content_ref.clone(), blocks);
        let message_id = self.ids.new_id("msg");
        self.bus.publish(
            session_id,
            "plugin-session",
            &DomainEvent::MessageAppended {
                session_id: session_id.to_string(),
                turn_id: turn_id.map(|s| s.to_string()),
                message_id: message_id.clone(),
                role,
                content_ref,
                thread_id: Some(thread_id.to_string()),
                agent_id: agent_id.map(str::to_string),
                to_agent_id: to_agent_id.map(str::to_string),
                kind,
            },
        )?;
        Ok(message_id)
    }

    fn messages_for_thread(&self, session_id: &str, thread_id: &str) -> Vec<ChatMessage> {
        let stored = {
            let projection = self.state.read().unwrap();
            match projection.sessions.get(session_id) {
                Some(session) => session.messages.clone(),
                None => return Vec::new(),
            }
        };
        stored
            .iter()
            .filter(|m| thread_of(m) == thread_id)
            .map(|m| ChatMessage {
                role: m.role,
                blocks: self.resolve_blocks(&m.content_ref),
            })
            .collect()
    }

    fn active_run(&self, session_id: &str) -> Option<String> {
        let projection = self.state.read().unwrap();
        let session = projection.sessions.get(session_id)?;
        session
            .run_order
            .iter()
            .filter_map(|id| session.runs.get(id))
            .find(|r| r.is_active())
            .map(|r| r.id.clone())
    }

    fn active_root_run(&self, session_id: &str) -> Option<String> {
        let projection = self.state.read().unwrap();
        let session = projection.sessions.get(session_id)?;
        session
            .run_order
            .iter()
            .filter_map(|id| session.runs.get(id))
            .find(|r| r.is_active() && r.parent_run_id.is_none())
            .map(|r| r.id.clone())
    }

    fn active_run_for_agent(&self, agent_id: &str) -> Option<String> {
        let projection = self.state.read().unwrap();
        let session_id = projection.agent_sessions.get(agent_id)?;
        let session = projection.sessions.get(session_id)?;
        session
            .run_order
            .iter()
            .filter_map(|id| session.runs.get(id))
            .find(|run| run.agent_id.as_deref() == Some(agent_id) && run.is_active())
            .map(|run| run.id.clone())
    }

    fn agents(&self, session_id: &str) -> Vec<AgentView> {
        let projection = self.state.read().unwrap();
        projection
            .sessions
            .get(session_id)
            .map(|session| session.agents.values().map(agent_view).collect())
            .unwrap_or_default()
    }

    fn agent(&self, agent_id: &str) -> Option<AgentView> {
        let projection = self.state.read().unwrap();
        let session_id = projection.agent_sessions.get(agent_id)?;
        projection
            .sessions
            .get(session_id)?
            .agents
            .get(agent_id)
            .map(agent_view)
    }

    fn find_run(&self, run_id: &str) -> Option<(String, RunView)> {
        let projection = self.state.read().unwrap();
        let session_id = projection.run_sessions.get(run_id)?;
        let session = projection.sessions.get(session_id)?;
        let run = session.runs.get(run_id)?;
        Some((session.id.clone(), run_view(run)))
    }
}

impl SessionPlugin {
    fn cache_blocks(&self, content_ref: String, blocks: Vec<ContentBlock>) {
        let mut cache = self.blocks.write().unwrap();
        let mut order = self.block_order.lock().unwrap();
        if cache.insert(content_ref.clone(), blocks).is_none() {
            order.push_back(content_ref);
        }
        while cache.len() > BLOCK_CACHE_LIMIT {
            let Some(oldest) = order.pop_front() else {
                break;
            };
            cache.remove(&oldest);
        }
    }

    fn resolve_blocks(&self, content_ref: &str) -> Vec<ContentBlock> {
        if let Some(cached) = self.blocks.read().unwrap().get(content_ref).cloned() {
            return cached;
        }
        let resolved = match self.blob.get(content_ref) {
            Ok(raw) => serde_json::from_slice::<Vec<ContentBlock>>(&raw).unwrap_or_else(|_| {
                vec![ContentBlock::text(i18n::t("(content could not be parsed)"))]
            }),
            Err(_) => vec![ContentBlock::text(i18n::t("(content is not readable)"))],
        };
        self.cache_blocks(content_ref.to_string(), resolved.clone());
        resolved
    }
}

impl phi_contracts::stream::StreamPort for SessionPlugin {
    fn on_model_event(&self, event: &phi_contracts::stream::ModelStreamEvent) {
        if event.kind != phi_contracts::stream::StreamKind::Text {
            return;
        }
        let mut projection = self.state.write().unwrap();
        let Projection {
            sessions,
            run_sessions,
            ..
        } = &mut *projection;
        if let Some(run) = run_sessions
            .get(&event.run_id)
            .and_then(|id| sessions.get_mut(id))
            .and_then(|s| s.runs.get_mut(&event.run_id))
        {
            if run.live_call.as_deref() == Some(event.call_id.as_str())
                && event.sequence == run.live_sequence + 1
            {
                run.live_text.push_str(&event.text);
                run.live_sequence = event.sequence;
            }
        }
    }
}

impl EventSink for SessionPlugin {
    fn on_event(&self, record: &EventRecord) {
        let mut projection = self.state.write().unwrap();
        if let Err(error) = apply_record(&mut projection, record) {
            self.bus.log().warn(&format!(
                "skipping unprojectable event {}: {error}",
                record.event_id
            ));
        }
    }
}

impl Plugin for SessionPlugin {
    fn id(&self) -> &'static str {
        "plugin-session"
    }

    fn activate(&self, _ctx: &PluginContext) -> Result<Vec<Contribution>, String> {
        Ok(vec![Contribution {
            plugin_id: self.id().to_string(),
            slot: SLOT_SESSION_STORE.to_string(),
            id: "default".to_string(),
        }])
    }
}

fn apply_record(projection: &mut Projection, record: &EventRecord) -> Result<(), String> {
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
                    title_source: "system".to_string(),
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
            source,
        } => {
            if let Some(session) = projection.sessions.get_mut(&session_id) {
                session.title = title;
                session.title_source = source;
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
                // Promote the transient response to durable blocks under the same lock.
                if role == Role::Assistant {
                    let thread = thread_id.as_deref().unwrap_or(MAIN_THREAD);
                    for run in session.runs.values_mut().filter(|run| {
                        run.live_call.is_some()
                            && run.thread_id == thread
                            && Some(&run.turn_id) == turn_id.as_ref()
                    }) {
                        run.live_call = None;
                        run.live_text = String::new();
                        run.live_sequence = 0;
                    }
                }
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
                        live_call: None,
                        live_text: String::new(),
                        live_sequence: 0,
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
            sync_agent_progress(projection, &run_id, &record.ts);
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
            call_id,
            run_id,
            system_chars,
            tools_chars,
            history_chars,
            context_window,
            ..
        } => {
            update_run(projection, record, &run_id, |run| {
                run.live_call = Some(call_id);
                run.live_sequence = 0;
                run.live_text.clear();
                run.retry_at = None;
                run.retry_attempt = None;
                run.retry_error = None;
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
            add_agent_tokens(projection, &run_id, input_tokens, output_tokens, &record.ts);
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
            // Tool/model/approval leaf events only bump activity timestamps.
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
            if run.is_terminal() {
                run.live_call = None;
                run.live_text = String::new();
                run.live_sequence = 0;
            }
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

fn sync_agent_progress(projection: &mut Projection, run_id: &str, ts: &str) {
    update_agent_for_run(projection, run_id, ts, |agent, run| {
        agent.steps = agent.steps.max(run.steps);
    });
}

fn add_agent_tokens(
    projection: &mut Projection,
    run_id: &str,
    input_tokens: u64,
    output_tokens: u64,
    ts: &str,
) {
    update_agent_for_run(projection, run_id, ts, |agent, _| {
        agent.input_tokens += input_tokens;
        agent.output_tokens += output_tokens;
    });
}

fn agent_view(agent: &AgentRecord) -> AgentView {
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

fn run_view(r: &RunRecord) -> RunView {
    RunView {
        live_call: r.live_call.clone(),
        live_text: r.live_text.clone(),
        live_sequence: r.live_sequence,
        id: r.id.clone(),
        turn_id: r.turn_id.clone(),
        state: r.state.clone(),
        steps: r.steps,
        input_tokens: r.input_tokens,
        output_tokens: r.output_tokens,
        cache_read_tokens: r.cache_read_tokens,
        cache_write_tokens: r.cache_write_tokens,
        pending_approval_id: r.pending_approval_id.clone(),
        retry_at: r.is_active().then(|| r.retry_at.clone()).flatten(),
        retry_attempt: r.is_active().then_some(r.retry_attempt).flatten(),
        retry_error: r.is_active().then(|| r.retry_error.clone()).flatten(),
        error: r.error.clone(),
        stop_confirmation: r.stop_confirmation.clone(),
        started_at: r.started_at.clone(),
        updated_at: r.updated_at.clone(),
        agent_id: r.agent_id.clone(),
        thread_id: Some(r.thread_id.clone()),
        parent_run_id: r.parent_run_id.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use phi_adapters::fs_blob::FsBlobStore;
    use phi_adapters::fs_journal::JsonlJournal;
    use phi_adapters::system::{StderrLog, SystemClock, UuidIds};
    use serde_json::json;
    use std::path::PathBuf;

    fn temp_dir(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!("phi-test-{name}-{}", uuid::Uuid::new_v4()))
    }

    #[test]
    fn folds_session_and_run_state() {
        let dir = temp_dir("session");
        let bus = Arc::new(EventBus::new(
            Arc::new(JsonlJournal::new(dir.join("events.jsonl"))),
            Arc::new(SystemClock::new()),
            Arc::new(UuidIds),
            Arc::new(StderrLog),
        ));
        let plugin = Arc::new(SessionPlugin::new(
            bus.clone(),
            Arc::new(UuidIds),
            Arc::new(FsBlobStore::new(dir.join("blobs"))),
            "node-test".to_string(),
        ));
        bus.subscribe(plugin.clone());

        let session = plugin.create_session("t").unwrap();
        let turn = plugin.start_turn(&session.id).unwrap();
        plugin
            .append_message(
                &session.id,
                Some(&turn.turn_id),
                Role::User,
                vec![ContentBlock::text("hi")],
            )
            .unwrap();
        bus.publish(
            &session.id,
            "test",
            &json!({
                "type": "RunScheduled",
                "runId": "run-1",
                "sessionId": session.id,
                "turnId": turn.turn_id
            }),
        )
        .unwrap();
        bus.publish(
            &session.id,
            "test",
            &json!({ "type": "RunSucceeded", "runId": "run-1" }),
        )
        .unwrap();

        let view = plugin.get_session(&session.id).unwrap();
        assert_eq!(view.messages.len(), 1);
        assert_eq!(view.messages[0].blocks.len(), 1);
        assert_eq!(view.runs[0].state, RunState::Succeeded);
    }

    #[test]
    fn delete_session_hides_it_from_the_projection() {
        let dir = temp_dir("session-delete");
        let bus = Arc::new(EventBus::new(
            Arc::new(JsonlJournal::new(dir.join("events.jsonl"))),
            Arc::new(SystemClock::new()),
            Arc::new(UuidIds),
            Arc::new(StderrLog),
        ));
        let plugin = Arc::new(SessionPlugin::new(
            bus.clone(),
            Arc::new(UuidIds),
            Arc::new(FsBlobStore::new(dir.join("blobs"))),
            "node-test".to_string(),
        ));
        bus.subscribe(plugin.clone());

        let session = plugin.create_session("t").unwrap();
        assert_eq!(plugin.list_sessions().len(), 1);

        assert!(plugin.delete_session(&session.id).unwrap());
        assert!(plugin.list_sessions().is_empty());
        assert!(plugin.get_session(&session.id).is_none());
        // A second delete reports the unknown session instead of silently
        // succeeding.
        assert!(plugin.delete_session(&session.id).is_err());
    }

    #[test]
    fn repairs_unpaired_tool_use_for_a_terminal_run() {
        let dir = temp_dir("session-repair-terminal");
        let bus = Arc::new(EventBus::new(
            Arc::new(JsonlJournal::new(dir.join("events.jsonl"))),
            Arc::new(SystemClock::new()),
            Arc::new(UuidIds),
            Arc::new(StderrLog),
        ));
        let plugin = Arc::new(SessionPlugin::new(
            bus.clone(),
            Arc::new(UuidIds),
            Arc::new(FsBlobStore::new(dir.join("blobs"))),
            "node-test".to_string(),
        ));
        bus.subscribe(plugin.clone());

        let session = plugin.create_session("t").unwrap();
        let turn = plugin.start_turn(&session.id).unwrap();
        bus.publish(
            &session.id,
            "test",
            &json!({
                "type": "RunScheduled",
                "runId": "run-1",
                "sessionId": session.id,
                "turnId": turn.turn_id
            }),
        )
        .unwrap();
        plugin
            .append_message(
                &session.id,
                None,
                Role::Assistant,
                vec![ContentBlock::ToolUse {
                    id: "call-1".to_string(),
                    name: "Glob".to_string(),
                    input: json!({ "path": "." }),
                    signature: String::new(),
                }],
            )
            .unwrap();
        // The result append failed, so the run is already terminal. Startup
        // recovery must still repair the dangling tool_use.
        bus.publish(
            &session.id,
            "test",
            &json!({ "type": "RunFailed", "runId": "run-1", "error": "journal write failed" }),
        )
        .unwrap();

        assert_eq!(plugin.recover_interrupted(), 0);
        let view = plugin.get_session(&session.id).unwrap();
        let last = view.messages.last().unwrap();
        match &last.blocks[0] {
            ContentBlock::ToolResult { tool_use_id, .. } => {
                assert_eq!(tool_use_id, "call-1")
            }
            other => panic!("expected tool_result, got {other:?}"),
        }
    }

    #[test]
    fn repairs_unpaired_tool_use_after_interruption() {
        let dir = temp_dir("session-repair");
        let bus = Arc::new(EventBus::new(
            Arc::new(JsonlJournal::new(dir.join("events.jsonl"))),
            Arc::new(SystemClock::new()),
            Arc::new(UuidIds),
            Arc::new(StderrLog),
        ));
        let plugin = Arc::new(SessionPlugin::new(
            bus.clone(),
            Arc::new(UuidIds),
            Arc::new(FsBlobStore::new(dir.join("blobs"))),
            "node-test".to_string(),
        ));
        bus.subscribe(plugin.clone());

        let session = plugin.create_session("t").unwrap();
        // Crash window: the assistant message was saved, its tool results were
        // not. The next model call would otherwise be rejected by the provider.
        plugin
            .append_message(
                &session.id,
                None,
                Role::Assistant,
                vec![ContentBlock::ToolUse {
                    id: "call-1".to_string(),
                    name: "Glob".to_string(),
                    input: json!({ "path": "." }),
                    signature: String::new(),
                }],
            )
            .unwrap();

        assert_eq!(plugin.repair_unpaired_tool_uses(&session.id).unwrap(), 1);
        let view = plugin.get_session(&session.id).unwrap();
        let last = view.messages.last().unwrap();
        assert_eq!(last.role, Role::User);
        match &last.blocks[0] {
            ContentBlock::ToolResult { tool_use_id, .. } => {
                assert_eq!(tool_use_id, "call-1")
            }
            other => panic!("expected tool_result, got {other:?}"),
        }

        // Repair must be idempotent across subsequent restarts.
        assert_eq!(plugin.repair_unpaired_tool_uses(&session.id).unwrap(), 0);
    }

    #[test]
    fn projects_agent_threads_and_active_runs() {
        let dir = temp_dir("session-agents");
        let bus = Arc::new(EventBus::new(
            Arc::new(JsonlJournal::new(dir.join("events.jsonl"))),
            Arc::new(SystemClock::new()),
            Arc::new(UuidIds),
            Arc::new(StderrLog),
        ));
        let plugin = Arc::new(SessionPlugin::new(
            bus.clone(),
            Arc::new(UuidIds),
            Arc::new(FsBlobStore::new(dir.join("blobs"))),
            "node-test".to_string(),
        ));
        bus.subscribe(plugin.clone());

        let session = plugin.create_session("t").unwrap();
        let turn = plugin.start_turn(&session.id).unwrap();
        bus.publish(
            &session.id,
            "test",
            &DomainEvent::AgentCreated {
                agent_id: "agent-lead".to_string(),
                session_id: session.id.clone(),
                turn_id: turn.turn_id.clone(),
                role: AgentRole::Lead,
                parent_agent_id: None,
                root_agent_id: "agent-lead".to_string(),
                model: "lead-model".to_string(),
                thinking: None,
                thread_id: "main".to_string(),
                work_mode: WorkMode::Shared,
                report_to: None,
                spawned_by_run_id: "run-root".to_string(),
            },
        )
        .unwrap();
        bus.publish(
            &session.id,
            "test",
            &DomainEvent::RunScheduled {
                run_id: "run-root".to_string(),
                session_id: session.id.clone(),
                turn_id: turn.turn_id.clone(),
                agent_id: Some("agent-lead".to_string()),
                thread_id: Some("main".to_string()),
                parent_run_id: None,
            },
        )
        .unwrap();
        bus.publish(
            &session.id,
            "test",
            &DomainEvent::RunStarted {
                run_id: "run-root".to_string(),
            },
        )
        .unwrap();
        plugin
            .append_message_in_thread(
                &session.id,
                Some(&turn.turn_id),
                "main",
                Some("agent-lead"),
                None,
                Some(MessageKind::User),
                Role::User,
                vec![ContentBlock::text("lead task")],
            )
            .unwrap();

        bus.publish(
            &session.id,
            "test",
            &DomainEvent::AgentCreated {
                agent_id: "agent-child".to_string(),
                session_id: session.id.clone(),
                turn_id: turn.turn_id.clone(),
                role: AgentRole::Subagent,
                parent_agent_id: Some("agent-lead".to_string()),
                root_agent_id: "agent-lead".to_string(),
                model: "small-model".to_string(),
                thinking: None,
                thread_id: "agent:agent-child".to_string(),
                work_mode: WorkMode::Shared,
                report_to: Some("agent-lead".to_string()),
                spawned_by_run_id: "run-root".to_string(),
            },
        )
        .unwrap();
        bus.publish(
            &session.id,
            "test",
            &DomainEvent::RunScheduled {
                run_id: "run-child".to_string(),
                session_id: session.id.clone(),
                turn_id: turn.turn_id.clone(),
                agent_id: Some("agent-child".to_string()),
                thread_id: Some("agent:agent-child".to_string()),
                parent_run_id: Some("run-root".to_string()),
            },
        )
        .unwrap();
        bus.publish(
            &session.id,
            "test",
            &DomainEvent::RunStarted {
                run_id: "run-child".to_string(),
            },
        )
        .unwrap();
        plugin
            .append_message_in_thread(
                &session.id,
                Some(&turn.turn_id),
                "agent:agent-child",
                Some("agent-lead"),
                Some("agent-child"),
                Some(MessageKind::Brief),
                Role::User,
                vec![ContentBlock::text("child brief")],
            )
            .unwrap();
        assert_eq!(
            plugin.active_run_for_agent("agent-child").as_deref(),
            Some("run-child")
        );
        bus.publish(
            &session.id,
            "test",
            &DomainEvent::ModelCallReturned {
                call_id: "call-1".to_string(),
                run_id: "run-child".to_string(),
                input_tokens: 10,
                output_tokens: 5,
                cache_read_tokens: 2,
                cache_write_tokens: 1,
                duration_ms: 250,
                finish_reason: "end_turn".to_string(),
            },
        )
        .unwrap();
        bus.publish(
            &session.id,
            "test",
            &DomainEvent::RunSucceeded {
                run_id: "run-child".to_string(),
            },
        )
        .unwrap();

        let view = plugin.get_session(&session.id).unwrap();
        assert_eq!(view.messages.len(), 1, "main thread only");
        assert_eq!(view.agents.len(), 2);
        let child = view
            .agents
            .iter()
            .find(|agent| agent.id == "agent-child")
            .unwrap();
        assert_eq!(child.status, AgentStatus::Succeeded);
        assert_eq!(child.input_tokens, 10);
        assert_eq!(child.output_tokens, 5);
        assert_eq!(
            plugin
                .messages_for_thread(&session.id, "agent:agent-child")
                .len(),
            1
        );
        assert_eq!(plugin.active_run_for_agent("agent-child"), None);
        assert_eq!(
            plugin.active_root_run(&session.id).as_deref(),
            Some("run-root")
        );
        bus.publish(
            &session.id,
            "test",
            &DomainEvent::RunSucceeded {
                run_id: "run-root".to_string(),
            },
        )
        .unwrap();
        assert_eq!(plugin.active_root_run(&session.id), None);
    }
}
