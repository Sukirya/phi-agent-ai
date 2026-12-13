use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex, RwLock};

use phi_domain::agent::{AgentRole, AgentView, MessageKind, WorkMode};
use phi_domain::contracts::ports::TurnInfo;
use phi_domain::events::DomainEvent;
use phi_domain::message::{ChatMessage, ContentBlock, Role};
use phi_domain::view::{MessageView, RunView, SessionSummary, SessionView};
use phi_i18n as i18n;
use phi_kernel::event_bus::{EventBus, EventRecord, EventSink};
use phi_kernel::ports::{BlobPort, IdPort};

use self::projection::{
    Projection, agent_view, apply_record, context_usage_of, run_view, summary_of,
};

mod projection;
mod recovery;

const MAIN_THREAD: &str = "main";
const BLOCK_CACHE_LIMIT: usize = 4096;

pub struct SessionPlugin {
    bus: Arc<EventBus>,
    ids: Arc<dyn IdPort>,
    blob: Arc<dyn BlobPort>,
    node_id: String,
    state: RwLock<Projection>,
    blocks: RwLock<HashMap<String, Vec<ContentBlock>>>,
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

impl SessionPlugin {
    pub fn node_id(&self) -> String {
        self.node_id.clone()
    }

    pub fn create_session(&self, title: &str) -> Result<SessionSummary, String> {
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

    pub fn list_sessions(&self) -> Vec<SessionSummary> {
        let projection = self.state.read().unwrap();
        let mut sessions: Vec<SessionSummary> =
            projection.sessions.values().map(summary_of).collect();
        sessions.sort_by(|a, b| b.updated_at.cmp(&a.updated_at));
        sessions
    }

    pub fn rename_session(
        &self,
        session_id: &str,
        title: &str,
        source: &str,
    ) -> Result<(), String> {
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

    pub fn delete_session(&self, session_id: &str) -> Result<bool, String> {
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

    pub fn get_session(&self, session_id: &str) -> Option<SessionView> {
        let stored = {
            let projection = self.state.read().unwrap();
            projection.sessions.get(session_id)?.clone()
        };

        let messages = stored
            .messages
            .iter()
            .filter(|message| message.thread_id == MAIN_THREAD)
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
            context_usage: context_usage_of(&stored),
        })
    }

    pub fn start_turn(&self, session_id: &str) -> Result<TurnInfo, String> {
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

    pub fn append_message(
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

    pub fn append_message_in_thread(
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

    pub fn messages_for_thread(&self, session_id: &str, thread_id: &str) -> Vec<ChatMessage> {
        let stored = {
            let projection = self.state.read().unwrap();
            match projection.sessions.get(session_id) {
                Some(session) => session.messages.clone(),
                None => return Vec::new(),
            }
        };
        stored
            .iter()
            .filter(|m| m.thread_id.as_str() == thread_id)
            .map(|m| ChatMessage {
                role: m.role,
                blocks: self.resolve_blocks(&m.content_ref),
            })
            .collect()
    }

    pub fn active_run(&self, session_id: &str) -> Option<String> {
        let projection = self.state.read().unwrap();
        let session = projection.sessions.get(session_id)?;
        session
            .run_order
            .iter()
            .filter_map(|id| session.runs.get(id))
            .find(|r| r.state.is_active())
            .map(|r| r.id.clone())
    }

    pub fn active_root_run(&self, session_id: &str) -> Option<String> {
        let projection = self.state.read().unwrap();
        let session = projection.sessions.get(session_id)?;
        session
            .run_order
            .iter()
            .filter_map(|id| session.runs.get(id))
            .find(|r| r.state.is_active() && r.parent_run_id.is_none())
            .map(|r| r.id.clone())
    }

    pub fn active_run_for_agent(&self, agent_id: &str) -> Option<String> {
        let projection = self.state.read().unwrap();
        let session_id = projection.agent_sessions.get(agent_id)?;
        let session = projection.sessions.get(session_id)?;
        session
            .run_order
            .iter()
            .filter_map(|id| session.runs.get(id))
            .find(|run| run.agent_id.as_deref() == Some(agent_id) && run.state.is_active())
            .map(|run| run.id.clone())
    }

    pub fn agents(&self, session_id: &str) -> Vec<AgentView> {
        let projection = self.state.read().unwrap();
        projection
            .sessions
            .get(session_id)
            .map(|session| session.agents.values().map(agent_view).collect())
            .unwrap_or_default()
    }

    pub fn lead_agent(&self, session_id: &str) -> Option<AgentView> {
        self.agents(session_id)
            .into_iter()
            .find(|agent| agent.role == AgentRole::Lead)
    }

    pub fn agent(&self, agent_id: &str) -> Option<AgentView> {
        let projection = self.state.read().unwrap();
        let session_id = projection.agent_sessions.get(agent_id)?;
        projection
            .sessions
            .get(session_id)?
            .agents
            .get(agent_id)
            .map(agent_view)
    }

    pub fn write_lease_holder(&self, session_id: &str) -> Option<String> {
        let projection = self.state.read().unwrap();
        let session = projection.sessions.get(session_id)?;
        session
            .agents
            .values()
            .find(|agent| {
                agent.role == AgentRole::Subagent
                    && agent.work_mode == WorkMode::Shared
                    && agent.status.is_active()
            })
            .map(|agent| agent.id.clone())
    }

    pub fn find_run(&self, run_id: &str) -> Option<(String, RunView)> {
        let projection = self.state.read().unwrap();
        let session_id = projection.run_sessions.get(run_id)?;
        let session = projection.sessions.get(session_id)?;
        let run = session.runs.get(run_id)?;
        Some((session.id.clone(), run_view(run)))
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::adapters::fs_blob::FsBlobStore;
    use crate::adapters::fs_journal::JsonlJournal;
    use crate::adapters::system::{StderrLog, SystemClock, UuidIds};
    use phi_domain::agent::AgentStatus;
    use phi_domain::view::RunState;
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
                }],
            )
            .unwrap();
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
        plugin
            .append_message(
                &session.id,
                None,
                Role::Assistant,
                vec![ContentBlock::ToolUse {
                    id: "call-1".to_string(),
                    name: "Glob".to_string(),
                    input: json!({ "path": "." }),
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

        assert_eq!(plugin.repair_unpaired_tool_uses(&session.id).unwrap(), 0);
    }

    #[test]
    fn projects_agent_threads_and_write_lease() {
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
            plugin.write_lease_holder(&session.id).as_deref(),
            Some("agent-child")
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
        assert_eq!(plugin.write_lease_holder(&session.id), None);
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
