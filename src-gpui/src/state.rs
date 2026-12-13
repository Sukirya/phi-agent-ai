//! Application state bridging `phi_node::Node` and GPUI's reactive entity graph.
//!
//! Durable journal events (`EventSink`) and transient streaming deltas
//! (`StreamPort`) push into an unbounded `async_channel` consumed by a single
//! GPUI background task that updates `Entity<AppState>` on the foreground UI
//! thread. Blocking disk/SQLite/network calls run on a shared Tokio runtime so
//! the GPUI frame loop never blocks.

use std::{collections::HashMap, path::PathBuf, sync::Arc, time::Duration};

use gpui_kit::{Context, Entity, Window};
use phi_contracts::{
    auxiliary::ImageAsset,
    provider::{Gateway, ProviderView},
    stream::{ModelStreamEvent, StreamKind, StreamPort},
};
use phi_domain::{
    events::DomainEvent,
    message::Role,
    view::{RunView, SessionSummary},
};
use phi_kernel::event_bus::{EventRecord, EventSink};
use phi_node::{Bootstrap, Node, NodeConfig, SendOptions, SessionDetail, compose};

use crate::{
    i18n::{self, now_epoch_ms},
    nav::NavState,
    theme,
};

pub const THINKING_LEVELS: [&str; 5] = ["low", "medium", "high", "xhigh", "max"];
pub const MAX_ATTACHMENT_BYTES: usize = 20 * 1024 * 1024;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModelSelection {
    pub provider_id: String,
    pub model_id: String,
    pub thinking: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileAttachment {
    pub name: String,
    pub path: String,
}

#[derive(Clone, Debug, Default)]
pub struct SessionDraft {
    pub text: String,
    pub images: Vec<ImageAsset>,
    pub files: Vec<FileAttachment>,
    pub skill: Option<String>,
    pub sending: bool,
}

#[derive(Clone, Debug)]
pub struct PendingCall {
    pub call_id: String,
    pub run_id: String,
    pub text: String,
    pub completed: bool,
    pub failed: bool,
    pub message_id: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToastTone {
    Neutral,
    Success,
    Danger,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ToastItem {
    pub id: u64,
    pub message: String,
    pub tone: ToastTone,
}

enum NodeNotice {
    Durable(EventRecord),
    Stream(ModelStreamEvent),
}

struct ChannelEventSink(async_channel::Sender<NodeNotice>);
impl EventSink for ChannelEventSink {
    fn on_event(&self, record: &EventRecord) {
        let _ = self.0.try_send(NodeNotice::Durable(record.clone()));
    }
}

struct ChannelStreamSink(async_channel::Sender<NodeNotice>);
impl StreamPort for ChannelStreamSink {
    fn on_model_event(&self, event: &ModelStreamEvent) {
        let _ = self.0.try_send(NodeNotice::Stream(event.clone()));
    }
}

pub struct AppState {
    pub node: Arc<Node>,
    pub rt: Arc<tokio::runtime::Runtime>,
    pub nav: NavState,
    pub locale: usize,
    pub bootstrap: Bootstrap,
    pub session_id: String,
    pub detail: Option<SessionDetail>,
    pub drafts: HashMap<String, SessionDraft>,
    pub selection: Option<ModelSelection>,
    pub fusion: bool,
    pub pending_calls: Vec<PendingCall>,
    pub stream_run_id: Option<String>,
    pub stream_ended: bool,
    pub creating_session: bool,
    pub attaching: bool,
    pub now_ms: i64,
    pub toasts: Vec<ToastItem>,
    pub disclosure_open: HashMap<String, bool>,
    pub search_query: String,
    pub settings_rev: u64,
    toast_seq: u64,
    refresh_queued: bool,
    refresh_include_session: bool,
}

impl AppState {
    pub fn init(window: &mut Window, cx: &mut gpui_kit::App) -> Result<Entity<Self>, String> {
        let rt = Arc::new(
            tokio::runtime::Builder::new_multi_thread()
                .enable_all()
                .worker_threads(2)
                .build()
                .map_err(|e| format!("failed to start tokio runtime: {e}"))?,
        );

        let data_dir = resolve_data_dir();
        let (tx, rx) = async_channel::unbounded();
        let event_sink = Arc::new(ChannelEventSink(tx.clone()));
        let stream_sink = Arc::new(ChannelStreamSink(tx));

        let node = compose(NodeConfig {
            data_dir,
            workspace: None,
            fallback_workspace: dirs::document_dir().map(|path| path.join("phi-workspace")),
            event_sinks: vec![event_sink],
            stream_sink: Some(stream_sink),
            language: None,
            writable: true,
        })?;

        let bootstrap = node.bootstrap()?;
        let locale = locale_index(&bootstrap.language);
        theme::apply_appearance(&bootstrap.preferences.theme, Some(window), cx);

        let initial_session_id = bootstrap
            .last_session_id
            .clone()
            .or_else(|| bootstrap.sessions.first().map(|s| s.id.clone()))
            .unwrap_or_default();

        let initial_detail = if initial_session_id.is_empty() {
            None
        } else {
            node.get_session(&initial_session_id).ok()
        };

        let initial_selection = resolve_selection(&bootstrap, None);

        let entity = cx.new(|cx| {
            let state = Self {
                node,
                rt,
                nav: NavState::new(),
                locale,
                bootstrap,
                session_id: initial_session_id,
                detail: initial_detail,
                drafts: HashMap::new(),
                selection: initial_selection,
                fusion: true,
                pending_calls: Vec::new(),
                stream_run_id: None,
                stream_ended: false,
                creating_session: false,
                attaching: false,
                now_ms: now_epoch_ms(),
                toasts: Vec::new(),
                disclosure_open: HashMap::new(),
                search_query: String::new(),
                settings_rev: 0,
                toast_seq: 0,
                refresh_queued: false,
                refresh_include_session: false,
            };

            start_event_loop(cx, rx);
            start_clock_ticker(cx);

            state
        });

        Ok(entity)
    }

    // ── Translation shortcuts ────────────────────────────────────────────

    pub fn t(&self, key: &str) -> String {
        i18n::t(self.locale, key)
    }

    pub fn t_args(&self, key: &str, args: &[(&str, &str)]) -> String {
        i18n::t_args(self.locale, key, args)
    }

    // ── Derived session / run helpers ────────────────────────────────────

    pub fn selected_detail(&self) -> Option<&SessionDetail> {
        self.detail
            .as_ref()
            .filter(|d| d.session.id == self.session_id)
    }

    pub fn active_run(&self) -> Option<&RunView> {
        let detail = self.selected_detail()?;
        detail.runs.iter().rev().find(|r| r.ended_at.is_none())
    }

    pub fn current_draft(&self) -> SessionDraft {
        self.drafts
            .get(&self.session_id)
            .cloned()
            .unwrap_or_default()
    }

    pub fn set_draft_text(&mut self, text: String, cx: &mut Context<Self>) {
        let sid = self.session_id.clone();
        self.drafts.entry(sid).or_default().text = text;
        cx.notify();
    }

    pub fn is_disclosure_open(&self, key: &str) -> bool {
        self.disclosure_open.get(key).copied().unwrap_or(false)
    }

    pub fn toggle_disclosure(&mut self, key: String, cx: &mut Context<Self>) {
        let entry = self.disclosure_open.entry(key).or_insert(false);
        *entry = !*entry;
        cx.notify();
    }

    // ── Toasts ───────────────────────────────────────────────────────────

    pub fn push_toast(
        &mut self,
        message: impl Into<String>,
        tone: ToastTone,
        cx: &mut Context<Self>,
    ) {
        self.toast_seq += 1;
        let id = self.toast_seq;
        self.toasts.push(ToastItem {
            id,
            message: message.into(),
            tone,
        });
        cx.notify();

        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_secs(3)).await;
            let _ = this.update(cx, |state, cx| {
                state.toasts.retain(|t| t.id != id);
                cx.notify();
            });
        })
        .detach();
    }

    // ── Refresh / event coalescing ───────────────────────────────────────

    pub fn queue_refresh(&mut self, include_session: bool, cx: &mut Context<Self>) {
        if include_session {
            self.refresh_include_session = true;
        }
        if self.refresh_queued {
            return;
        }
        self.refresh_queued = true;

        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(24))
                .await;
            let req = this.update(cx, |state, _| {
                state.refresh_queued = false;
                let inc = state.refresh_include_session;
                state.refresh_include_session = false;
                (
                    state.node.clone(),
                    state.rt.clone(),
                    state.session_id.clone(),
                    inc,
                )
            });
            let Ok((node, rt, sid, include_session)) = req else {
                return;
            };

            let handle = rt.spawn_blocking(move || {
                let snap = node.snapshot();
                let detail = if include_session && !sid.is_empty() {
                    node.get_session(&sid).ok()
                } else {
                    None
                };
                (snap, detail)
            });

            if let Ok((snap, detail)) = handle.await {
                let _ = this.update(cx, |state, cx| {
                    state.bootstrap.sessions = snap.sessions;
                    state.bootstrap.providers = snap.providers;
                    state.bootstrap.pending_approvals = snap.pending_approvals;
                    state.bootstrap.skills = snap.skills;
                    state.bootstrap.preferences = snap.preferences;
                    state.selection = resolve_selection(&state.bootstrap, state.selection.as_ref());
                    if let Some(d) = detail {
                        if d.session.id == state.session_id {
                            state.detail = Some(d);
                            state.prune_committed_calls();
                        }
                    }
                    cx.notify();
                });
            }
        })
        .detach();
    }

    fn prune_committed_calls(&mut self) {
        let Some(detail) = self.detail.as_ref() else {
            return;
        };
        let committed_ids: std::collections::HashSet<&str> =
            detail.messages.iter().map(|m| m.id.as_str()).collect();
        self.pending_calls.retain(|c| {
            if let Some(mid) = c.message_id.as_deref() {
                !committed_ids.contains(mid)
            } else {
                !c.completed && !c.failed
            }
        });
    }

    // ── Session actions ──────────────────────────────────────────────────

    pub fn select_session(&mut self, id: String, cx: &mut Context<Self>) {
        if self.session_id == id && self.detail.as_ref().is_some_and(|d| d.session.id == id) {
            return;
        }
        self.session_id = id.clone();
        self.pending_calls.clear();
        self.stream_run_id = None;
        self.stream_ended = false;
        self.nav.close_settings();
        self.nav.close_artifact();
        cx.notify();

        let node = self.node.clone();
        let rt = self.rt.clone();
        cx.spawn(async move |this, cx| {
            let loaded = rt.spawn_blocking(move || node.get_session(&id)).await;
            if let Ok(Ok(detail)) = loaded {
                let _ = this.update(cx, |state, cx| {
                    if state.session_id == detail.session.id {
                        state.detail = Some(detail);
                        cx.notify();
                    }
                });
            }
        })
        .detach();
    }

    pub fn create_session(&mut self, cx: &mut Context<Self>) {
        if self.creating_session {
            return;
        }
        self.creating_session = true;
        self.nav.close_settings();
        self.nav.close_artifact();
        cx.notify();

        let node = self.node.clone();
        let rt = self.rt.clone();
        cx.spawn(async move |this, cx| {
            let res = rt
                .spawn_blocking(move || {
                    let created = node.create_session(None)?;
                    let detail = node.get_session(&created.id)?;
                    let snap = node.snapshot();
                    Ok::<_, String>((created, detail, snap))
                })
                .await;
            let _ = this.update(cx, |state, cx| {
                state.creating_session = false;
                match res {
                    Ok(Ok((created, detail, snap))) => {
                        state.bootstrap.sessions = snap.sessions;
                        state.session_id = created.id;
                        state.detail = Some(detail);
                        state.pending_calls.clear();
                        state.stream_run_id = None;
                        state.stream_ended = false;
                    }
                    Ok(Err(err)) => state.push_toast(err, ToastTone::Danger, cx),
                    Err(err) => state.push_toast(err.to_string(), ToastTone::Danger, cx),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn rename_session(&mut self, id: String, title: String, cx: &mut Context<Self>) {
        let trimmed = title.trim().to_string();
        if trimmed.is_empty() {
            return;
        }
        let node = self.node.clone();
        let rt = self.rt.clone();
        cx.spawn(async move |this, cx| {
            let res = rt
                .spawn_blocking(move || node.rename_session(&id, &trimmed))
                .await;
            let _ = this.update(cx, |state, cx| {
                if let Ok(Err(err)) = res {
                    state.push_toast(err, ToastTone::Danger, cx);
                } else {
                    state.queue_refresh(true, cx);
                }
            });
        })
        .detach();
    }

    pub fn delete_session(&mut self, id: String, cx: &mut Context<Self>) {
        let node = self.node.clone();
        let rt = self.rt.clone();
        cx.spawn(async move |this, cx| {
            let res = rt.spawn_blocking(move || node.delete_session(&id)).await;
            let _ = this.update(cx, |state, cx| {
                match res {
                    Ok(Ok(())) => {
                        state.drafts.remove(&id);
                        if state.session_id == id {
                            let next = state
                                .bootstrap
                                .sessions
                                .iter()
                                .find(|s| s.id != id)
                                .map(|s| s.id.clone())
                                .unwrap_or_default();
                            state.session_id = next.clone();
                            state.detail = None;
                            if !next.is_empty() {
                                state.select_session(next, cx);
                            }
                        }
                        state.queue_refresh(true, cx);
                    }
                    Ok(Err(err)) => state.push_toast(err, ToastTone::Danger, cx),
                    Err(err) => state.push_toast(err.to_string(), ToastTone::Danger, cx),
                }
                cx.notify();
            });
        })
        .detach();
    }

    // ── Messaging / Run actions ──────────────────────────────────────────

    pub fn send_message(&mut self, text_override: Option<String>, cx: &mut Context<Self>) {
        let mut draft = self.current_draft();
        if let Some(t) = text_override {
            draft.text = t;
        }
        let content = draft.text.trim().to_string();
        if content.is_empty() && draft.images.is_empty() && draft.files.is_empty() {
            return;
        }
        let Some(sel) = self.selection.clone() else {
            let msg = self.t("chat.noModelSelected");
            self.push_toast(msg, ToastTone::Danger, cx);
            return;
        };

        let sid = self.session_id.clone();
        let node = self.node.clone();
        let rt = self.rt.clone();
        let image_ids: Vec<String> = draft.images.iter().map(|img| img.id.clone()).collect();
        let file_paths: Vec<String> = draft.files.iter().map(|f| f.path.clone()).collect();
        let skill = draft.skill.clone();
        let fusion = self.fusion;

        self.drafts.insert(
            sid.clone(),
            SessionDraft {
                sending: true,
                ..Default::default()
            },
        );
        cx.notify();

        cx.spawn(async move |this, cx| {
            let target_sid = if sid.is_empty() {
                let n = node.clone();
                match rt.spawn_blocking(move || n.create_session(None)).await {
                    Ok(Ok(created)) => {
                        let new_id = created.id.clone();
                        let _ = this.update(cx, |state, cx| {
                            state.session_id = new_id.clone();
                            cx.notify();
                        });
                        new_id
                    }
                    _ => return,
                }
            } else {
                sid
            };

            let sid_for_send = target_sid.clone();
            let res = rt
                .spawn_blocking(move || {
                    let options = SendOptions {
                        provider_id: Some(sel.provider_id),
                        model_id: Some(sel.model_id),
                        thinking: Some(sel.thinking),
                        image_ids,
                        file_paths,
                        skill,
                        fusion: Some(fusion),
                        ..Default::default()
                    };
                    node.send_message_with_options(&sid_for_send, &content, options)
                })
                .await;

            let _ = this.update(cx, |state, cx| {
                if let Some(d) = state.drafts.get_mut(&target_sid) {
                    d.sending = false;
                }
                match res {
                    Ok(Ok(_)) => state.queue_refresh(true, cx),
                    Ok(Err(err)) => state.push_toast(err, ToastTone::Danger, cx),
                    Err(err) => state.push_toast(err.to_string(), ToastTone::Danger, cx),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn cancel_active_run(&mut self, cx: &mut Context<Self>) {
        let Some(run_id) = self.active_run().map(|r| r.id.clone()) else {
            return;
        };
        let node = self.node.clone();
        let rt = self.rt.clone();
        cx.spawn(async move |this, cx| {
            let _ = rt.spawn_blocking(move || node.cancel_run(&run_id)).await;
            let _ = this.update(cx, |state, cx| {
                state.queue_refresh(true, cx);
            });
        })
        .detach();
    }

    pub fn decide_approval(&mut self, approval_id: String, approved: bool, cx: &mut Context<Self>) {
        let node = self.node.clone();
        let rt = self.rt.clone();
        cx.spawn(async move |this, cx| {
            let res = rt
                .spawn_blocking(move || node.approve(&approval_id, approved, None))
                .await;
            let _ = this.update(cx, |state, cx| {
                if let Ok(Err(err)) = res {
                    state.push_toast(err, ToastTone::Danger, cx);
                } else {
                    state.queue_refresh(true, cx);
                }
            });
        })
        .detach();
    }

    // ── Model / Theme / Language preferences ─────────────────────────────

    pub fn set_selection(&mut self, sel: ModelSelection, cx: &mut Context<Self>) {
        self.selection = Some(sel);
        cx.notify();
    }

    pub fn set_theme(&mut self, theme_name: String, window: &mut Window, cx: &mut Context<Self>) {
        theme::apply_appearance(&theme_name, Some(window), cx);
        self.bootstrap.preferences.theme = theme_name.clone();
        let node = self.node.clone();
        let rt = self.rt.clone();
        let mut prefs = self.bootstrap.preferences.clone();
        prefs.theme = theme_name;
        cx.spawn(async move |_, _| {
            let _ = rt
                .spawn_blocking(move || node.save_preferences(prefs))
                .await;
        })
        .detach();
        cx.notify();
    }

    pub fn set_language(&mut self, lang: String, cx: &mut Context<Self>) {
        self.locale = locale_index(&lang);
        self.bootstrap.language = lang.clone();
        let node = self.node.clone();
        let rt = self.rt.clone();
        cx.spawn(async move |_, _| {
            let _ = rt.spawn_blocking(move || node.set_language(&lang)).await;
        })
        .detach();
        cx.notify();
    }

    // ── Stream & Event handling ──────────────────────────────────────────

    fn handle_notice(&mut self, notice: NodeNotice, cx: &mut Context<Self>) {
        match notice {
            NodeNotice::Durable(record) => {
                let is_current = record.session_id.as_deref() == Some(self.session_id.as_str());
                if let DomainEvent::MessageRecorded {
                    message_id,
                    role: Role::Assistant,
                    ..
                } = &record.event
                {
                    if is_current {
                        if let Some(call) = self
                            .pending_calls
                            .iter_mut()
                            .rev()
                            .find(|c| c.message_id.is_none())
                        {
                            call.message_id = Some(message_id.clone());
                        }
                    }
                }
                self.queue_refresh(is_current, cx);
            }
            NodeNotice::Stream(event) => {
                if event.session_id != self.session_id {
                    return;
                }
                self.stream_run_id = Some(event.run_id.clone());
                match event.kind {
                    StreamKind::TextDelta { delta } => {
                        if let Some(call) = self
                            .pending_calls
                            .iter_mut()
                            .find(|c| c.call_id == event.call_id)
                        {
                            call.text.push_str(&delta);
                        } else {
                            self.pending_calls.push(PendingCall {
                                call_id: event.call_id,
                                run_id: event.run_id,
                                text: delta,
                                completed: false,
                                failed: false,
                                message_id: None,
                            });
                        }
                        self.stream_ended = false;
                        cx.notify();
                    }
                    StreamKind::Completed => {
                        if let Some(call) = self
                            .pending_calls
                            .iter_mut()
                            .find(|c| c.call_id == event.call_id)
                        {
                            call.completed = true;
                        }
                        self.stream_ended = true;
                        self.queue_refresh(true, cx);
                        cx.notify();
                    }
                    StreamKind::Failed { .. } => {
                        if let Some(call) = self
                            .pending_calls
                            .iter_mut()
                            .find(|c| c.call_id == event.call_id)
                        {
                            call.failed = true;
                        }
                        self.stream_ended = true;
                        self.queue_refresh(true, cx);
                        cx.notify();
                    }
                    _ => {}
                }
            }
        }
    }
}

fn start_event_loop(cx: &mut Context<AppState>, rx: async_channel::Receiver<NodeNotice>) {
    cx.spawn(async move |this, cx| {
        while let Ok(notice) = rx.recv().await {
            let Ok(()) = this.update(cx, |state, cx| {
                state.handle_notice(notice, cx);
            }) else {
                break;
            };
        }
    })
    .detach();
}

fn start_clock_ticker(cx: &mut Context<AppState>) {
    cx.spawn(async move |this, cx| {
        loop {
            cx.background_executor()
                .timer(Duration::from_secs(30))
                .await;
            let Ok(()) = this.update(cx, |state, cx| {
                state.now_ms = now_epoch_ms();
                cx.notify();
            }) else {
                break;
            };
        }
    })
    .detach();
}

pub fn locale_index(lang: &str) -> usize {
    if lang.to_ascii_lowercase().starts_with("zh") {
        1
    } else {
        0
    }
}

pub fn resolve_data_dir() -> PathBuf {
    if let Ok(dir) = std::env::var("PHI_DATA_DIR") {
        if !dir.trim().is_empty() {
            return PathBuf::from(dir);
        }
    }
    dirs::data_local_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("phi-agent")
}

pub fn resolve_selection(
    bootstrap: &Bootstrap,
    current: Option<&ModelSelection>,
) -> Option<ModelSelection> {
    if let Some(cur) = current {
        let valid = bootstrap
            .providers
            .iter()
            .any(|p| p.id == cur.provider_id && p.models.iter().any(|m| m.id == cur.model_id));
        if valid {
            return Some(cur.clone());
        }
    }

    let pref = &bootstrap.preferences;
    if let (Some(pid), Some(mid)) = (&pref.last_provider_id, &pref.last_model_id) {
        let valid = bootstrap
            .providers
            .iter()
            .any(|p| &p.id == pid && p.models.iter().any(|m| &m.id == mid));
        if valid {
            return Some(ModelSelection {
                provider_id: pid.clone(),
                model_id: mid.clone(),
                thinking: pref
                    .last_thinking
                    .clone()
                    .unwrap_or_else(|| "medium".to_string()),
            });
        }
    }

    for provider in &bootstrap.providers {
        if let Some(model) = provider.models.first() {
            return Some(ModelSelection {
                provider_id: provider.id.clone(),
                model_id: model.id.clone(),
                thinking: "medium".to_string(),
            });
        }
    }

    None
}

pub fn provider_label(providers: &[ProviderView], provider_id: &str) -> String {
    providers
        .iter()
        .find(|p| p.id == provider_id)
        .map(|p| p.name.clone())
        .unwrap_or_else(|| provider_id.to_string())
}

pub fn gateway_label(gateway: Gateway) -> &'static str {
    match gateway {
        Gateway::OpenAi => "OpenAI",
        Gateway::Anthropic => "Anthropic",
        Gateway::Gemini => "Gemini",
        Gateway::OpenAiCompatible => "OpenAI Compatible",
    }
}

pub fn filtered_sessions<'a>(
    sessions: &'a [SessionSummary],
    query: &str,
) -> Vec<&'a SessionSummary> {
    let q = query.trim().to_ascii_lowercase();
    if q.is_empty() {
        return sessions.iter().collect();
    }
    sessions
        .iter()
        .filter(|s| s.title.to_ascii_lowercase().contains(&q))
        .collect()
}
