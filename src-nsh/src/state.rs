//! Shared application state bridging `phi_node::Node` and the NSH reactive graph.
//!
//! Durable journal events (`EventSink`) and transient streaming deltas
//! (`StreamPort`) push into a Tokio unbounded channel consumed by a single task
//! on the NSH engine thread. Updates are batched into NSH signals with zero
//! polling, and blocking disk/SQLite calls run off the UI thread via
//! `tokio::task::spawn_blocking`.

use std::{
    cell::Cell,
    collections::{HashMap, HashSet},
    path::PathBuf,
    rc::Rc,
    sync::Arc,
    time::Duration,
};

use nsh_base::alert_dialog;
use nsh_core::prelude::*;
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
use tokio::sync::mpsc;

use crate::{
    i18n::{self, now_epoch_ms},
    nav::NavState,
    theme,
};

pub const THINKING_LEVELS: [&str; 5] = ["low", "medium", "high", "xhigh", "max"];
pub const MAX_ATTACHMENT_BYTES: usize = 20 * 1024 * 1024;

/// Wrapper allowing non-`PartialEq` domain read models to live inside NSH
/// `computed` memos without requiring structural equality on large structs.
#[derive(Clone, Debug)]
pub struct AlwaysChanged<T>(pub T);

impl<T> PartialEq for AlwaysChanged<T> {
    fn eq(&self, _other: &Self) -> bool {
        false
    }
}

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

struct ChannelEventSink(mpsc::UnboundedSender<NodeNotice>);
impl EventSink for ChannelEventSink {
    fn on_event(&self, record: &EventRecord) {
        let _ = self.0.send(NodeNotice::Durable(record.clone()));
    }
}

struct ChannelStreamSink(mpsc::UnboundedSender<NodeNotice>);
impl StreamPort for ChannelStreamSink {
    fn on_model_event(&self, event: &ModelStreamEvent) {
        let _ = self.0.send(NodeNotice::Stream(event.clone()));
    }
}

pub struct AppState {
    pub node: Arc<Node>,
    pub nav: NavState,
    pub wide: Signal<bool>,
    pub locale: Signal<usize>,
    pub bootstrap: Signal<Bootstrap>,
    pub session_id: Signal<String>,
    pub detail: Signal<Option<SessionDetail>>,
    pub drafts: Signal<HashMap<String, SessionDraft>>,
    pub selection: Signal<Option<ModelSelection>>,
    pub fusion: Signal<bool>,
    pub pending_calls: Signal<Vec<PendingCall>>,
    pub stream_run_id: Signal<Option<String>>,
    pub stream_ended: Signal<bool>,
    pub creating_session: Signal<bool>,
    pub attaching: Signal<bool>,
    pub now_ms: Signal<i64>,
    pub toasts: Signal<Vec<ToastItem>>,
    pub image_urls: Signal<HashMap<String, String>>,
    pub disclosure_open: Signal<HashMap<String, bool>>,
    pub search_query: Signal<String>,
    /// Bumped whenever provider/role/memory/plugin settings change so active
    /// settings views can reload cleanly.
    pub settings_rev: Signal<u64>,
    toast_seq: Cell<u64>,
    refresh_queued: Cell<bool>,
    refresh_include_session: Cell<bool>,
    loading_images: std::cell::RefCell<HashSet<String>>,
}

impl AppState {
    pub fn init() -> Result<Rc<Self>, String> {
        let data_dir = resolve_data_dir();
        let (tx, rx) = mpsc::unbounded_channel();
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
        let locale_idx = locale_index(&bootstrap.language);
        theme::apply_appearance(&bootstrap.preferences.theme);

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

        let state = Rc::new(Self {
            node,
            nav: NavState::new(),
            wide: signal(true),
            locale: signal(locale_idx),
            bootstrap: signal_with(bootstrap, SignalEquals::Never),
            session_id: signal(initial_session_id),
            detail: signal_with(initial_detail, SignalEquals::Never),
            drafts: signal_with(HashMap::new(), SignalEquals::Never),
            selection: signal(initial_selection),
            fusion: signal(true),
            pending_calls: signal_with(Vec::new(), SignalEquals::Never),
            stream_run_id: signal(None),
            stream_ended: signal(false),
            creating_session: signal(false),
            attaching: signal(false),
            now_ms: signal(now_epoch_ms()),
            toasts: signal_with(Vec::new(), SignalEquals::Never),
            image_urls: signal_with(HashMap::new(), SignalEquals::Never),
            disclosure_open: signal_with(HashMap::new(), SignalEquals::Never),
            search_query: signal(String::new()),
            settings_rev: signal(0),
            toast_seq: Cell::new(0),
            refresh_queued: Cell::new(false),
            refresh_include_session: Cell::new(false),
            loading_images: std::cell::RefCell::new(HashSet::new()),
        });

        start_event_loop(state.clone(), rx);
        start_clock_ticker(state.clone());

        Ok(state)
    }

    // ── Translation shortcuts ────────────────────────────────────────────

    pub fn t(&self, key: &str) -> String {
        i18n::t(self.locale.get(), key)
    }

    pub fn t_untracked(&self, key: &str) -> String {
        i18n::t(self.locale.get_untracked(), key)
    }

    pub fn t_args(&self, key: &str, args: &[(&str, &str)]) -> String {
        i18n::t_args(self.locale.get(), key, args)
    }

    pub fn t_args_untracked(&self, key: &str, args: &[(&str, &str)]) -> String {
        i18n::t_args(self.locale.get_untracked(), key, args)
    }

    // ── Derived session / run helpers ────────────────────────────────────

    pub fn selected_detail(&self) -> Option<SessionDetail> {
        let current = self.session_id.get();
        self.detail
            .get()
            .filter(|detail| detail.session.id == current)
    }

    pub fn current_main_run(&self) -> Option<RunView> {
        self.selected_detail().and_then(|detail| {
            detail
                .session
                .runs
                .iter()
                .rev()
                .find(|run| run.thread_id.as_deref().unwrap_or("main") == "main")
                .cloned()
        })
    }

    pub fn current_main_run_untracked(&self) -> Option<RunView> {
        let current = self.session_id.get_untracked();
        self.detail.with_untracked(|opt| {
            opt.as_ref()
                .filter(|detail| detail.session.id == current)
                .and_then(|detail| {
                    detail
                        .session
                        .runs
                        .iter()
                        .rev()
                        .find(|run| run.thread_id.as_deref().unwrap_or("main") == "main")
                        .cloned()
                })
        })
    }

    pub fn is_running(&self) -> bool {
        self.current_main_run().is_some_and(|run| run.is_active())
    }

    pub fn mode_ok(&self) -> bool {
        self.bootstrap.with(|b| b.mode == "Normal")
    }

    pub fn stream_text(&self) -> String {
        self.pending_calls.with(|calls| {
            calls
                .iter()
                .filter(|c| !c.text.is_empty())
                .map(|c| c.text.as_str())
                .collect::<Vec<_>>()
                .join("\n\n")
        })
    }

    pub fn stream_visible(&self) -> bool {
        self.pending_calls
            .with(|calls| calls.iter().any(|c| !c.text.is_empty()))
    }

    pub fn current_draft(&self) -> SessionDraft {
        let id = self.session_id.get();
        self.drafts
            .with(|map| map.get(&id).cloned().unwrap_or_default())
    }

    pub fn update_draft(&self, f: impl FnOnce(&mut SessionDraft)) {
        let id = self.session_id.get_untracked();
        if id.is_empty() {
            return;
        }
        self.drafts.update(|map| {
            let entry = map.entry(id).or_default();
            f(entry);
        });
    }

    pub fn active_provider(&self) -> Option<ProviderView> {
        let pick = self.selection.get();
        self.bootstrap.with(|boot| {
            if let Some(pick) = pick {
                if let Some(found) = boot.providers.iter().find(|p| p.id == pick.provider_id) {
                    return Some(found.clone());
                }
            }
            boot.active_provider_id
                .as_deref()
                .and_then(|id| boot.providers.iter().find(|p| p.id == id))
                .or_else(|| boot.providers.first())
                .cloned()
        })
    }

    pub fn update_selection(&self, next: ModelSelection) {
        self.selection.set(Some(next));
    }

    // ── Toasts & confirmation dialogs ────────────────────────────────────

    pub fn toast(&self, message: impl Into<String>, tone: ToastTone) {
        let message = message.into();
        if message.is_empty() {
            return;
        }
        let id = self.toast_seq.get().wrapping_add(1);
        self.toast_seq.set(id);
        let toasts = self.toasts;
        toasts.update(|items| {
            items.push(ToastItem { id, message, tone });
            if items.len() > 4 {
                items.remove(0);
            }
        });
        spawn(async move {
            timer(Duration::from_millis(3600)).await;
            toasts.update(|items| items.retain(|item| item.id != id));
        });
    }

    pub fn dismiss_toast(&self, id: u64) {
        self.toasts
            .update(|items| items.retain(|item| item.id != id));
    }

    pub fn notify_error(&self, error: impl Into<String>) {
        self.toast(error, ToastTone::Danger);
    }

    // ── Stream & refresh lifecycle ───────────────────────────────────────

    pub fn reset_stream(&self) {
        batch(|| {
            self.pending_calls.set(Vec::new());
            self.stream_run_id.set(None);
            self.stream_ended.set(false);
        });
    }

    pub fn schedule_refresh(self: &Rc<Self>, include_session: bool) {
        if include_session {
            self.refresh_include_session.set(true);
        }
        if self.refresh_queued.replace(true) {
            return;
        }
        let state = self.clone();
        spawn(async move {
            timer(Duration::from_millis(60)).await;
            state.refresh_queued.set(false);
            let with_session = state.refresh_include_session.replace(false);
            state.refresh_now(with_session).await;
        });
    }

    pub async fn refresh_now(self: &Rc<Self>, include_session: bool) {
        let node = self.node.clone();
        let target_id = if include_session {
            let id = self.session_id.get_untracked();
            if id.is_empty() { None } else { Some(id) }
        } else {
            None
        };

        let result = tokio::task::spawn_blocking(move || {
            let snapshot = node.snapshot();
            let detail = target_id
                .as_deref()
                .and_then(|id| node.get_session(id).ok());
            (snapshot, detail)
        })
        .await;

        let Ok((snapshot, maybe_detail)) = result else {
            return;
        };

        batch(|| {
            let next_locale = locale_index(&snapshot.language);
            if self.locale.get_untracked() != next_locale {
                self.locale.set(next_locale);
            }
            theme::apply_appearance(&snapshot.preferences.theme);

            let current_pick = self.selection.get_untracked();
            let resolved = resolve_selection(&snapshot, current_pick.as_ref());
            if resolved != current_pick {
                self.selection.set(resolved);
            }

            let cur_session = self.session_id.get_untracked();
            if cur_session.is_empty() {
                if let Some(first_id) = snapshot
                    .last_session_id
                    .clone()
                    .or_else(|| snapshot.sessions.first().map(|s| s.id.clone()))
                {
                    self.session_id.set(first_id);
                }
            } else if !snapshot.sessions.iter().any(|s| s.id == cur_session) {
                let fallback = snapshot
                    .sessions
                    .first()
                    .map(|s| s.id.clone())
                    .unwrap_or_default();
                self.session_id.set(fallback);
                self.detail.set(None);
                self.reset_stream();
            }

            self.bootstrap.set(snapshot);

            if let Some(detail) = maybe_detail {
                if detail.session.id == self.session_id.get_untracked() {
                    prune_pending_calls(&self.pending_calls, &detail);
                    self.detail.set(Some(detail));
                    if self.stream_ended.get_untracked()
                        && self.pending_calls.with_untracked(Vec::is_empty)
                    {
                        self.reset_stream();
                    }
                }
            }
        });
    }

    pub fn bump_settings(&self) {
        self.settings_rev.update(|v| *v = v.wrapping_add(1));
    }

    // ── Session actions ──────────────────────────────────────────────────

    pub fn select_session(self: &Rc<Self>, id: String) {
        if self.session_id.get_untracked() == id && self.detail.with_untracked(Option::is_some) {
            self.nav.drawer_open.set(false);
            self.nav.close_settings();
            return;
        }
        batch(|| {
            self.session_id.set(id.clone());
            self.reset_stream();
            self.nav.drawer_open.set(false);
            self.nav.close_settings();
            self.nav.close_artifact();
        });
        let state = self.clone();
        spawn(async move {
            let node = state.node.clone();
            let target = id.clone();
            let loaded = tokio::task::spawn_blocking(move || node.get_session(&target)).await;
            match loaded {
                Ok(Ok(detail)) => {
                    if state.session_id.get_untracked() == id {
                        state.detail.set(Some(detail));
                    }
                }
                Ok(Err(err)) => state.notify_error(err),
                Err(err) => state.notify_error(err.to_string()),
            }
        });
    }

    pub fn create_session(self: &Rc<Self>) {
        if self.creating_session.get_untracked() {
            return;
        }
        self.creating_session.set(true);
        let state = self.clone();
        spawn(async move {
            let node = state.node.clone();
            let res = tokio::task::spawn_blocking(move || {
                let created = node.create_session(None)?;
                let detail = node.get_session(&created.id)?;
                let snap = node.snapshot();
                Ok::<_, String>((created, detail, snap))
            })
            .await;

            state.creating_session.set(false);
            match res {
                Ok(Ok((created, detail, snap))) => {
                    batch(|| {
                        state.session_id.set(created.id);
                        state.detail.set(Some(detail));
                        state.bootstrap.set(snap);
                        state.reset_stream();
                        state.nav.drawer_open.set(false);
                        state.nav.close_settings();
                        state.nav.close_artifact();
                    });
                }
                Ok(Err(err)) => state.notify_error(err),
                Err(err) => state.notify_error(err.to_string()),
            }
        });
    }

    pub fn rename_session(self: &Rc<Self>, id: String, title: String) {
        let trimmed = title.trim().to_owned();
        if trimmed.is_empty() {
            return;
        }
        let state = self.clone();
        spawn(async move {
            let node = state.node.clone();
            let res = tokio::task::spawn_blocking(move || node.rename_session(&id, &trimmed)).await;
            match res {
                Ok(Ok(())) => {
                    state.toast(state.t_untracked("sessions.renamed"), ToastTone::Success);
                    state.refresh_now(true).await;
                }
                Ok(Err(err)) => state.notify_error(err),
                Err(err) => state.notify_error(err.to_string()),
            }
        });
    }

    pub fn request_delete_session(self: &Rc<Self>, session: SessionSummary) {
        if session.last_run_state.is_some_and(|st| st.is_active()) {
            self.notify_error(self.t_untracked("composer.cancelActiveRun"));
            return;
        }
        let title_display = if session.title.trim().is_empty() {
            self.t_untracked("sessions.untitled")
        } else {
            session.title.clone()
        };
        let dialog_title = self.t_untracked("sessions.deleteTitle");
        let dialog_desc =
            self.t_args_untracked("sessions.deleteMessage", &[("title", &title_display)]);
        let cancel_lbl = self.t_untracked("common.cancel");
        let delete_lbl = self.t_untracked("common.delete");

        let state = self.clone();
        spawn(async move {
            let answer = alert_dialog()
                .title(dialog_title)
                .description(dialog_desc)
                .cancel("cancel", cancel_lbl)
                .destructive("delete", delete_lbl)
                .show()
                .await;
            if answer.ok().and_then(|r| r.action).as_deref() != Some("delete") {
                return;
            }
            let node = state.node.clone();
            let id = session.id.clone();
            let res = tokio::task::spawn_blocking(move || node.delete_session(&id)).await;
            match res {
                Ok(Ok(_)) => {
                    state.drafts.update(|map| {
                        map.remove(&session.id);
                    });
                    if state.session_id.get_untracked() == session.id {
                        state.session_id.set(String::new());
                        state.detail.set(None);
                        state.reset_stream();
                    }
                    state.toast(state.t_untracked("sessions.deleted"), ToastTone::Success);
                    state.refresh_now(true).await;
                }
                Ok(Err(err)) => state.notify_error(err),
                Err(err) => state.notify_error(err.to_string()),
            }
        });
    }

    // ── Chat messaging, approvals & runs ─────────────────────────────────

    pub fn send_draft(self: &Rc<Self>) {
        let session_id = self.session_id.get_untracked();
        if session_id.is_empty() || !self.bootstrap.with_untracked(|b| b.mode == "Normal") {
            return;
        }
        if self
            .current_main_run_untracked()
            .is_some_and(|run| run.is_active())
        {
            self.notify_error(self.t_untracked("composer.runActive"));
            return;
        }

        let Some(pick) = self.selection.get_untracked() else {
            self.notify_error(self.t_untracked("composer.noProviderConfigured"));
            return;
        };

        let draft = self
            .drafts
            .with_untracked(|map| map.get(&session_id).cloned().unwrap_or_default());
        if draft.sending {
            return;
        }
        let trimmed = draft.text.trim();
        if trimmed.is_empty() && draft.images.is_empty() && draft.files.is_empty() {
            return;
        }

        // Compose final text with workspace file references (matching Solid frontend).
        let mut final_text = trimmed.to_owned();
        if !draft.files.is_empty() {
            let mut refs = Vec::with_capacity(draft.files.len());
            for file in &draft.files {
                refs.push(self.t_args_untracked("composer.fileReference", &[("path", &file.path)]));
            }
            if !final_text.is_empty() {
                final_text.push_str("\n\n");
            }
            final_text.push_str(&refs.join("\n"));
        }

        let attachment_ids: Vec<String> = draft
            .images
            .iter()
            .map(|img| img.asset_id.clone())
            .collect();
        let fusion = self.fusion.get_untracked();
        let skill = draft.skill.clone();
        let restore_draft = draft.clone();

        // Clear draft immediately for snappy UX; restore on failure.
        self.drafts.update(|map| {
            map.insert(
                session_id.clone(),
                SessionDraft {
                    sending: true,
                    ..SessionDraft::default()
                },
            );
        });

        let state = self.clone();
        spawn(async move {
            let node = state.node.clone();
            let sid = session_id.clone();
            let res = tokio::task::spawn_blocking(move || {
                node.send_message_with_options(
                    &sid,
                    &final_text,
                    SendOptions {
                        provider_id: Some(&pick.provider_id),
                        model: Some(&pick.model_id),
                        thinking: Some(&pick.thinking),
                        attachment_ids: &attachment_ids,
                        fusion,
                        skill: skill.as_deref(),
                    },
                )
            })
            .await;

            match res {
                Ok(Ok(run_id)) => {
                    state.drafts.update(|map| {
                        if let Some(d) = map.get_mut(&session_id) {
                            d.sending = false;
                        }
                    });
                    if state.session_id.get_untracked() == session_id {
                        state.stream_run_id.set(Some(run_id));
                    }
                    state.refresh_now(true).await;
                }
                Ok(Err(err)) => {
                    state.drafts.update(|map| {
                        let mut restored = restore_draft;
                        restored.sending = false;
                        map.insert(session_id.clone(), restored);
                    });
                    state.notify_error(err);
                }
                Err(err) => {
                    state.drafts.update(|map| {
                        let mut restored = restore_draft;
                        restored.sending = false;
                        map.insert(session_id.clone(), restored);
                    });
                    state.notify_error(err.to_string());
                }
            }
        });
    }

    pub fn send_starter_prompt(self: &Rc<Self>, prompt: String) {
        let session_id = self.session_id.get_untracked();
        if session_id.is_empty() {
            // Create a session first, then populate and send.
            let state = self.clone();
            spawn(async move {
                let node = state.node.clone();
                let created = tokio::task::spawn_blocking(move || node.create_session(None)).await;
                if let Ok(Ok(summary)) = created {
                    state.session_id.set(summary.id.clone());
                    state.refresh_now(true).await;
                    state.update_draft(|d| d.text = prompt);
                    state.send_draft();
                }
            });
            return;
        }
        self.update_draft(|d| d.text = prompt);
        self.send_draft();
    }

    pub fn stop_current_run(self: &Rc<Self>) {
        let Some(run) = self.current_main_run_untracked() else {
            return;
        };
        if !run.is_active() {
            return;
        }
        let run_id = run.id;
        let state = self.clone();
        spawn(async move {
            let node = state.node.clone();
            let _ = tokio::task::spawn_blocking(move || node.cancel_run(&run_id)).await;
            state.refresh_now(true).await;
        });
    }

    pub fn resolve_approval(self: &Rc<Self>, approval_id: String, approved: bool) {
        let state = self.clone();
        spawn(async move {
            let node = state.node.clone();
            let res =
                tokio::task::spawn_blocking(move || node.approve(&approval_id, approved, None))
                    .await;
            match res {
                Ok(Ok(())) => state.refresh_now(true).await,
                Ok(Err(err)) => state.notify_error(err),
                Err(err) => state.notify_error(err.to_string()),
            }
        });
    }

    // ── Attachments & media helpers ──────────────────────────────────────

    pub fn attach_image_bytes(self: &Rc<Self>, name: String, bytes: Vec<u8>) {
        let session_id = self.session_id.get_untracked();
        if session_id.is_empty() {
            self.notify_error(self.t_untracked("composer.attachmentsNeedSession"));
            return;
        }
        if bytes.len() > MAX_ATTACHMENT_BYTES {
            self.notify_error(self.t_untracked("composer.fileTooLarge"));
            return;
        }
        self.attaching.set(true);
        let state = self.clone();
        spawn(async move {
            let node = state.node.clone();
            let sid = session_id.clone();
            let res = tokio::task::spawn_blocking(move || {
                node.add_image_attachment_bytes(bytes, &name, Some(&sid))
            })
            .await;
            state.attaching.set(false);
            match res {
                Ok(Ok(asset)) => {
                    state.ensure_image_url(asset.asset_id.clone());
                    state.drafts.update(|map| {
                        let entry = map.entry(session_id).or_default();
                        if !entry.images.iter().any(|i| i.asset_id == asset.asset_id) {
                            entry.images.push(asset);
                        }
                    });
                }
                Ok(Err(err)) => state.notify_error(err),
                Err(err) => state.notify_error(err.to_string()),
            }
        });
    }

    pub fn attach_file_bytes(self: &Rc<Self>, name: String, bytes: Vec<u8>) {
        let session_id = self.session_id.get_untracked();
        if session_id.is_empty() {
            self.notify_error(self.t_untracked("composer.attachmentsNeedSession"));
            return;
        }
        if bytes.len() > MAX_ATTACHMENT_BYTES {
            self.notify_error(self.t_untracked("composer.fileTooLarge"));
            return;
        }
        self.attaching.set(true);
        let state = self.clone();
        spawn(async move {
            let node = state.node.clone();
            let display_name = name.clone();
            let res =
                tokio::task::spawn_blocking(move || node.add_file_attachment_bytes(bytes, &name))
                    .await;
            state.attaching.set(false);
            match res {
                Ok(Ok(path)) => {
                    state.drafts.update(|map| {
                        let entry = map.entry(session_id).or_default();
                        if !entry.files.iter().any(|f| f.path == path) {
                            entry.files.push(FileAttachment {
                                name: display_name,
                                path,
                            });
                        }
                    });
                }
                Ok(Err(err)) => state.notify_error(err),
                Err(err) => state.notify_error(err.to_string()),
            }
        });
    }

    /// Loads and caches a `data:` URL for an image asset id asynchronously.
    pub fn ensure_image_url(self: &Rc<Self>, asset_id: String) {
        if self
            .image_urls
            .with_untracked(|map| map.contains_key(&asset_id))
        {
            return;
        }
        if !self.loading_images.borrow_mut().insert(asset_id.clone()) {
            return;
        }
        let state = self.clone();
        spawn(async move {
            let node = state.node.clone();
            let id = asset_id.clone();
            let res = tokio::task::spawn_blocking(move || node.image_asset_data_url(&id)).await;
            state.loading_images.borrow_mut().remove(&asset_id);
            if let Ok(Ok(url)) = res {
                state.image_urls.update(|map| {
                    map.insert(asset_id, url);
                });
            }
        });
    }

    pub fn reveal_artifact_in_folder(self: &Rc<Self>, workspace_path: String) {
        if !os().is_desktop() {
            self.notify_error(self.t_untracked("artifact.revealUnsupported"));
            return;
        }
        let state = self.clone();
        spawn(async move {
            let node = state.node.clone();
            let resolved =
                tokio::task::spawn_blocking(move || node.artifact_absolute_path(&workspace_path))
                    .await;
            match resolved {
                Ok(Ok(abs_path)) => {
                    if let Err(err) = reveal_path(abs_path).await {
                        state.notify_error(err);
                    }
                }
                Ok(Err(err)) => state.notify_error(err),
                Err(err) => state.notify_error(err.to_string()),
            }
        });
    }

    pub fn copy_text_with_toast(self: &Rc<Self>, text: String, toast_key: &'static str) {
        let state = self.clone();
        spawn(async move {
            let _ = set_clipboard_text(text).await;
            state.toast(state.t_untracked(toast_key), ToastTone::Success);
        });
    }
}

/// Resolves the active data directory. Uses `PHI_DATA_DIR` when explicitly set
/// (useful for replay tests), otherwise keeps an isolated `phi-agent-nsh`
/// directory so Tauri and NSH never contend on the same `phi.lock`.
fn resolve_data_dir() -> PathBuf {
    if let Ok(explicit) = std::env::var("PHI_DATA_DIR") {
        let trimmed = explicit.trim();
        if !trimmed.is_empty() {
            return PathBuf::from(trimmed);
        }
    }
    let mut dir = dirs::data_local_dir().unwrap_or_else(|| PathBuf::from("."));
    dir.push("phi-agent-nsh");
    dir
}

fn locale_index(language: &str) -> usize {
    usize::from(language.to_ascii_lowercase().starts_with("zh"))
}

fn resolve_selection(boot: &Bootstrap, current: Option<&ModelSelection>) -> Option<ModelSelection> {
    if let Some(sel) = current {
        if let Some(provider) = boot.providers.iter().find(|p| p.id == sel.provider_id) {
            if provider
                .models
                .iter()
                .any(|m| m.enabled && m.id == sel.model_id)
            {
                return Some(sel.clone());
            }
        }
    }
    let thinking = current
        .map(|s| s.thinking.clone())
        .filter(|e| THINKING_LEVELS.contains(&e.as_str()))
        .unwrap_or_else(|| "high".to_owned());

    let preferred = boot
        .active_provider_id
        .as_deref()
        .and_then(|id| boot.providers.iter().find(|p| p.id == id))
        .into_iter()
        .chain(boot.providers.iter());

    for provider in preferred {
        if let Some(model) = provider
            .models
            .iter()
            .find(|m| m.enabled && m.id == provider.model)
            .or_else(|| provider.models.iter().find(|m| m.enabled))
        {
            return Some(ModelSelection {
                provider_id: provider.id.clone(),
                model_id: model.id.clone(),
                thinking,
            });
        }
    }
    None
}

fn prune_pending_calls(calls: &Signal<Vec<PendingCall>>, detail: &SessionDetail) {
    let existing_ids: HashSet<&str> = detail
        .session
        .messages
        .iter()
        .map(|m| m.id.as_str())
        .collect();
    calls.update(|items| {
        items.retain(|call| {
            !call
                .message_id
                .as_deref()
                .is_some_and(|id| existing_ids.contains(id))
        });
    });
}

fn start_event_loop(state: Rc<AppState>, mut rx: mpsc::UnboundedReceiver<NodeNotice>) {
    spawn(async move {
        let mut batch_buf = Vec::with_capacity(32);
        while let Some(first) = rx.recv().await {
            batch_buf.clear();
            batch_buf.push(first);
            while let Ok(next) = rx.try_recv() {
                batch_buf.push(next);
                if batch_buf.len() >= 128 {
                    break;
                }
            }

            let mut need_refresh = false;
            let mut need_session = false;
            let mut settle_sessions: Vec<String> = Vec::new();

            batch(|| {
                for notice in batch_buf.drain(..) {
                    match notice {
                        NodeNotice::Stream(ev) => handle_stream_event(&state, ev),
                        NodeNotice::Durable(rec) => {
                            let (r, s, settle) = handle_durable_event(&state, &rec);
                            need_refresh |= r;
                            need_session |= s;
                            if let Some(sid) = settle {
                                if !settle_sessions.contains(&sid) {
                                    settle_sessions.push(sid);
                                }
                            }
                        }
                    }
                }
            });

            if need_refresh {
                state.schedule_refresh(need_session);
            }

            for sid in settle_sessions {
                let st = state.clone();
                spawn(async move {
                    let node = st.node.clone();
                    let _ = tokio::spawn(async move {
                        node.settle_auxiliary(&sid).await;
                    })
                    .await;
                    st.schedule_refresh(true);
                });
            }
        }
    });
}

fn handle_stream_event(state: &AppState, ev: ModelStreamEvent) {
    if ev.kind != StreamKind::Text || ev.text.is_empty() {
        return;
    }
    let expected_run = state
        .stream_run_id
        .get_untracked()
        .or_else(|| state.current_main_run_untracked().map(|r| r.id));
    if expected_run.as_deref() != Some(ev.run_id.as_str()) {
        return;
    }
    state.stream_run_id.set(Some(ev.run_id.clone()));
    state.pending_calls.update(|calls| {
        if let Some(existing) = calls.iter_mut().find(|c| c.call_id == ev.call_id) {
            existing.text.push_str(&ev.text);
        } else {
            calls.retain(|c| !c.failed || c.message_id.is_some());
            calls.push(PendingCall {
                call_id: ev.call_id,
                run_id: ev.run_id,
                text: ev.text,
                completed: false,
                failed: false,
                message_id: None,
            });
        }
    });
}

/// Processes one durable event. Returns `(refresh_bootstrap, refresh_session, settle_session_id)`.
fn handle_durable_event(state: &AppState, record: &EventRecord) -> (bool, bool, Option<String>) {
    let Ok(event) = serde_json::from_value::<DomainEvent>(record.payload.clone()) else {
        return (true, false, None);
    };
    let current_id = state.session_id.get_untracked();
    let here = record.aggregate_id == current_id;

    match event {
        DomainEvent::RunScheduled {
            run_id,
            session_id,
            thread_id,
            ..
        } => {
            if session_id == current_id && thread_id.as_deref().unwrap_or("main") == "main" {
                state.reset_stream();
                state.stream_run_id.set(Some(run_id));
            }
            (true, session_id == current_id, None)
        }
        DomainEvent::ModelCallIssued { .. } => (false, false, None),
        DomainEvent::ModelCallReturned {
            call_id, run_id, ..
        } => {
            state.pending_calls.update(|calls| {
                calls.retain(|c| !c.failed || c.message_id.is_some() || c.run_id != run_id);
                for call in calls.iter_mut() {
                    if call.call_id == call_id {
                        call.completed = true;
                    }
                }
            });
            (false, false, None)
        }
        DomainEvent::ModelCallFailed { call_id, .. } => {
            state.pending_calls.update(|calls| {
                for call in calls.iter_mut() {
                    if call.call_id == call_id {
                        call.completed = true;
                        call.failed = true;
                    }
                }
            });
            (true, here, None)
        }
        DomainEvent::MessageAppended {
            session_id,
            message_id,
            role,
            thread_id,
            ..
        } => {
            let is_here = session_id == current_id;
            if is_here
                && role == Role::Assistant
                && thread_id.as_deref().unwrap_or("main") == "main"
            {
                state.pending_calls.update(|calls| {
                    if let Some(call) = calls
                        .iter_mut()
                        .find(|c| c.completed && c.message_id.is_none())
                    {
                        call.message_id = Some(message_id);
                    }
                });
            }
            (true, is_here, None)
        }
        DomainEvent::RunSucceeded { run_id } => {
            let active_stream_run = state
                .stream_run_id
                .get_untracked()
                .or_else(|| state.current_main_run_untracked().map(|r| r.id));
            if here && active_stream_run.as_deref() == Some(run_id.as_str()) {
                state.stream_ended.set(true);
            }
            let settle = if record.aggregate_id.starts_with("sess_") {
                Some(record.aggregate_id.clone())
            } else {
                None
            };
            (true, here, settle)
        }
        DomainEvent::RunFailed { run_id, .. }
        | DomainEvent::RunAborted { run_id, .. }
        | DomainEvent::RunAwaitingReconciliation { run_id, .. }
        | DomainEvent::RunInterrupted { run_id, .. } => {
            let active_stream_run = state
                .stream_run_id
                .get_untracked()
                .or_else(|| state.current_main_run_untracked().map(|r| r.id));
            if here && active_stream_run.as_deref() == Some(run_id.as_str()) {
                state.stream_ended.set(true);
            }
            (true, here, None)
        }
        _ => (true, here, None),
    }
}

/// Lightweight 1-second clock signal updated only when an active approval or retry
/// countdown is visible on screen.
fn start_clock_ticker(state: Rc<AppState>) {
    set_interval(Duration::from_secs(1), move || {
        let needs_tick = state.detail.with_untracked(|opt| {
            opt.as_ref().is_some_and(|d| {
                !d.pending_approvals.is_empty()
                    || d.session
                        .runs
                        .iter()
                        .any(|r| r.is_active() && r.retry_at.is_some())
            })
        });
        if needs_tick {
            state.now_ms.set(now_epoch_ms());
        }
    });
}

/// Helper to read `Gateway` from pool index (`0 = Main`, `1 = Image`, `2 = Decision`).
pub fn gateway_from_index(idx: usize) -> Gateway {
    match idx {
        1 => Gateway::Image,
        2 => Gateway::Decision,
        _ => Gateway::Main,
    }
}

pub fn gateway_to_index(gw: Gateway) -> usize {
    match gw {
        Gateway::Main => 0,
        Gateway::Image => 1,
        Gateway::Decision => 2,
    }
}
