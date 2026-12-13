//! Native GPUI chat view: top bar, scrollable message transcript, thinking/tool
//! rows, inline approval cards, artifact links, and multi-line composer.

use gpui_kit::{
    AppContext, Context, Entity, FontWeight, InteractiveElement, IntoElement, ParentElement,
    Render, StatefulInteractiveElement, Styled, Subscription, Window,
    component::{
        Icon, IconName, Sizable,
        button::*,
        input::{InputEvent, Textarea, TextareaState},
        text::TextView,
    },
    div, px,
};
use phi_domain::{
    message::{Message, Role},
    view::{ApprovalStatus, RunState},
};

use crate::{
    i18n, markdown,
    state::{AppState, THINKING_LEVELS},
    theme,
};

pub struct ChatView {
    state: Entity<AppState>,
    composer: Entity<TextareaState>,
    _subscriptions: Vec<Subscription>,
}

impl ChatView {
    pub fn new(state: Entity<AppState>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let placeholder = {
            let s = state.read(cx);
            i18n::t(s.locale, "chat.placeholder")
        };

        let composer = cx.new(|cx| {
            TextareaState::new(window, cx)
                .placeholder(placeholder)
                .auto_grow(1, 8)
        });

        let state_sub = cx.observe(&state, |_, _, cx| cx.notify());
        let st_input = state.clone();
        let composer_sub =
            cx.subscribe_in(
                &composer,
                window,
                move |this, comp, ev, window, cx| match ev {
                    InputEvent::Change => {
                        let text = comp.read(cx).value().to_string();
                        st_input.update(cx, |s, _| {
                            let sid = s.session_id.clone();
                            s.drafts.entry(sid).or_default().text = text;
                        });
                    }
                    InputEvent::PressEnter { secondary } => {
                        if !secondary {
                            this.submit_composer(window, cx);
                        }
                    }
                    _ => {}
                },
            );

        Self {
            state,
            composer,
            _subscriptions: vec![state_sub, composer_sub],
        }
    }

    fn submit_composer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.composer.read(cx).value().to_string();
        if text.trim().is_empty() {
            return;
        }
        self.composer.update(cx, |comp, cx| {
            comp.set_value("", window, cx);
        });
        self.state.update(cx, |s, cx| {
            s.send_message(text, cx);
        });
    }

    fn render_header(&self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = theme::palette(cx);
        let wide = window.bounds().size.width >= px(theme::SPLIT_BREAKPOINT);
        let (locale, title, model_label, thinking_label, has_models) = {
            let s = self.state.read(cx);
            let title = s
                .selected_detail()
                .map(|d| d.session.title.clone())
                .filter(|t| !t.trim().is_empty())
                .unwrap_or_else(|| i18n::t(s.locale, "sessions.untitled"));
            let (m, th) = match &s.selection {
                Some(sel) => (sel.model_id.clone(), sel.thinking.clone()),
                None => (i18n::t(s.locale, "chat.noModel"), String::new()),
            };
            let has_models = s
                .bootstrap
                .providers
                .iter()
                .any(|p| p.enabled && !p.models.is_empty());
            (s.locale, title, m, th, has_models)
        };

        let st_toggle = self.state.clone();
        let st_model = self.state.clone();
        let st_think = self.state.clone();

        div()
            .h(px(52.0))
            .px(px(14.0))
            .flex()
            .items_center()
            .justify_between()
            .gap(px(10.0))
            .border_b_1()
            .border_color(palette.line)
            .bg(palette.bg)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .min_w_0()
                    .flex_1()
                    .child(
                        Button::new("toggle-sidebar-btn")
                            .ghost()
                            .small()
                            .icon(IconName::PanelLeft)
                            .on_click(move |_, _, cx| {
                                st_toggle.update(cx, |s, cx| {
                                    if wide {
                                        s.nav.sidebar_collapsed = !s.nav.sidebar_collapsed;
                                    } else {
                                        s.nav.drawer_open = !s.nav.drawer_open;
                                    }
                                    cx.notify();
                                });
                            }),
                    )
                    .child(
                        div()
                            .text_sm()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(palette.text_primary)
                            .truncate()
                            .child(title),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .child(
                        Button::new("cycle-model-btn")
                            .ghost()
                            .small()
                            .label(model_label)
                            .disabled(!has_models)
                            .on_click(move |_, _, cx| {
                                st_model.update(cx, |s, cx| {
                                    let all: Vec<(String, String)> = s
                                        .bootstrap
                                        .providers
                                        .iter()
                                        .filter(|p| p.enabled)
                                        .flat_map(|p| {
                                            p.models
                                                .iter()
                                                .map(|m| (p.id.clone(), m.id.clone()))
                                                .collect::<Vec<_>>()
                                        })
                                        .collect();
                                    if all.is_empty() {
                                        return;
                                    }
                                    let next_idx = s
                                        .selection
                                        .as_ref()
                                        .and_then(|sel| {
                                            all.iter().position(|(pid, mid)| {
                                                pid == &sel.provider_id && mid == &sel.model_id
                                            })
                                        })
                                        .map(|i| (i + 1) % all.len())
                                        .unwrap_or(0);
                                    let (pid, mid) = &all[next_idx];
                                    let thinking = s
                                        .selection
                                        .as_ref()
                                        .map(|sel| sel.thinking.clone())
                                        .unwrap_or_else(|| "medium".to_string());
                                    s.selection = Some(crate::state::ModelSelection {
                                        provider_id: pid.clone(),
                                        model_id: mid.clone(),
                                        thinking,
                                    });
                                    cx.notify();
                                });
                            }),
                    )
                    .when(!thinking_label.is_empty(), |el| {
                        let label =
                            format!("{}: {}", i18n::t(locale, "chat.thinking"), thinking_label);
                        el.child(
                            Button::new("cycle-thinking-btn")
                                .ghost()
                                .xsmall()
                                .label(label)
                                .on_click(move |_, _, cx| {
                                    st_think.update(cx, |s, cx| {
                                        if let Some(sel) = &mut s.selection {
                                            let idx = THINKING_LEVELS
                                                .iter()
                                                .position(|&l| l == sel.thinking)
                                                .map(|i| (i + 1) % THINKING_LEVELS.len())
                                                .unwrap_or(1);
                                            sel.thinking = THINKING_LEVELS[idx].to_string();
                                            cx.notify();
                                        }
                                    });
                                }),
                        )
                    }),
            )
    }

    fn render_transcript(&self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = theme::palette(cx);
        let (locale, detail, pending_calls, disclosure_open) = {
            let s = self.state.read(cx);
            (
                s.locale,
                s.selected_detail().cloned(),
                s.pending_calls.clone(),
                s.disclosure_open.clone(),
            )
        };

        let mut list = div()
            .w_full()
            .max_w(px(theme::CHAT_MAX_WIDTH))
            .mx_auto()
            .px(px(20.0))
            .py(px(20.0))
            .flex()
            .flex_col()
            .gap(px(16.0));

        let Some(detail) = detail else {
            return div()
                .id("chat-scroll-empty")
                .flex_1()
                .overflow_y_scroll()
                .flex()
                .items_center()
                .justify_center()
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .items_center()
                        .gap(px(8.0))
                        .child(
                            div()
                                .text_lg()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(palette.text_primary)
                                .child("Phi Agent"),
                        )
                        .child(
                            div()
                                .text_sm()
                                .text_color(palette.text_muted)
                                .child(i18n::t(locale, "chat.emptySubtitle")),
                        ),
                );
        };

        if detail.messages.is_empty() && pending_calls.is_empty() {
            list = list.child(
                div()
                    .py(px(64.0))
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(8.0))
                    .child(
                        div()
                            .text_lg()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(palette.text_primary)
                            .child(i18n::t(locale, "chat.emptyTitle")),
                    )
                    .child(
                        div()
                            .text_sm()
                            .text_color(palette.text_muted)
                            .child(i18n::t(locale, "chat.emptySubtitle")),
                    ),
            );
        }

        for msg in &detail.messages {
            list = list.child(self.render_message_row(msg, locale, &disclosure_open, cx));
        }

        // Streaming pending calls not yet persisted into durable messages
        for call in &pending_calls {
            if call.message_id.is_some() || call.text.is_empty() {
                continue;
            }
            let normalized = markdown::normalize_markdown(&call.text).into_owned();
            list = list.child(div().w_full().flex().flex_col().gap(px(6.0)).child(
                TextView::markdown(("stream", call.call_id.clone()), normalized).selectable(true),
            ));
        }

        // Pending approvals for active run
        for approval in &detail.approvals {
            if approval.status != ApprovalStatus::Pending {
                continue;
            }
            let aid_yes = approval.id.clone();
            let aid_no = approval.id.clone();
            let st_yes = self.state.clone();
            let st_no = self.state.clone();

            list = list.child(
                div()
                    .p(px(14.0))
                    .rounded(px(12.0))
                    .bg(palette.warning_tint)
                    .border_1()
                    .border_color(palette.warning)
                    .flex()
                    .flex_col()
                    .gap(px(10.0))
                    .child(
                        div()
                            .text_sm()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(palette.warning_text)
                            .child(format!(
                                "{}: {}",
                                i18n::t(locale, "approval.title"),
                                approval.tool_name
                            )),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(palette.text_secondary)
                            .child(approval.summary.clone()),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .child(
                                Button::new(("approve-yes", approval.id.clone()))
                                    .primary()
                                    .small()
                                    .label(i18n::t(locale, "approval.approve"))
                                    .on_click(move |_, _, cx| {
                                        st_yes.update(cx, |s, cx| {
                                            s.approve(aid_yes.clone(), true, cx);
                                        });
                                    }),
                            )
                            .child(
                                Button::new(("approve-no", approval.id.clone()))
                                    .danger()
                                    .small()
                                    .label(i18n::t(locale, "approval.deny"))
                                    .on_click(move |_, _, cx| {
                                        st_no.update(cx, |s, cx| {
                                            s.approve(aid_no.clone(), false, cx);
                                        });
                                    }),
                            ),
                    ),
            );
        }

        // Artifacts strip
        if !detail.artifacts.is_empty() {
            let mut strip = div().flex().flex_wrap().gap(px(8.0)).pt(px(4.0));
            for art in &detail.artifacts {
                let summary = art.clone();
                let st_art = self.state.clone();
                let label = art
                    .title
                    .clone()
                    .unwrap_or_else(|| art.workspace_path.clone());
                strip = strip.child(
                    Button::new(("art-chip", art.id.clone()))
                        .outline()
                        .small()
                        .icon(IconName::File)
                        .label(label)
                        .on_click(move |_, _, cx| {
                            st_art.update(cx, |s, cx| {
                                s.nav.open_artifact(summary.clone());
                                cx.notify();
                            });
                        }),
                );
            }
            list = list.child(strip);
        }

        div()
            .id("chat-scroll")
            .flex_1()
            .overflow_y_scroll()
            .child(list)
    }

    fn render_message_row(
        &self,
        msg: &Message,
        locale: usize,
        disclosure_open: &std::collections::HashMap<String, bool>,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let palette = theme::palette(cx);

        match msg.role {
            Role::User => div().w_full().flex().justify_end().child(
                div()
                    .max_w(px(560.0))
                    .px(px(14.0))
                    .py(px(10.0))
                    .rounded(px(16.0))
                    .bg(palette.fill)
                    .text_sm()
                    .text_color(palette.text_primary)
                    .child(msg.content.clone()),
            ),
            Role::Assistant => {
                let mut col = div().w_full().flex().flex_col().gap(px(8.0));

                if let Some(thinking) = &msg.thinking {
                    if !thinking.trim().is_empty() {
                        let key = format!("think:{}", msg.id);
                        let is_open = disclosure_open.get(&key).copied().unwrap_or(false);
                        let st_disc = self.state.clone();
                        let key_click = key.clone();
                        let heading = i18n::thought_title(locale, 0);

                        col = col.child(
                            div()
                                .rounded(px(10.0))
                                .bg(palette.fill)
                                .border_1()
                                .border_color(palette.line)
                                .px(px(12.0))
                                .py(px(8.0))
                                .flex()
                                .flex_col()
                                .gap(px(6.0))
                                .child(
                                    div()
                                        .id(("think-toggle", msg.id.clone()))
                                        .cursor_pointer()
                                        .flex()
                                        .items_center()
                                        .gap(px(6.0))
                                        .text_xs()
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(palette.text_secondary)
                                        .on_click(move |_, _, cx| {
                                            st_disc.update(cx, |s, cx| {
                                                let entry = s
                                                    .disclosure_open
                                                    .entry(key_click.clone())
                                                    .or_insert(false);
                                                *entry = !*entry;
                                                cx.notify();
                                            });
                                        })
                                        .child(
                                            Icon::new(if is_open {
                                                IconName::ChevronDown
                                            } else {
                                                IconName::ChevronRight
                                            })
                                            .xsmall(),
                                        )
                                        .child(heading),
                                )
                                .when(is_open, |el| {
                                    el.child(
                                        div()
                                            .text_xs()
                                            .text_color(palette.text_muted)
                                            .child(thinking.clone()),
                                    )
                                }),
                        );
                    }
                }

                if !msg.content.trim().is_empty() {
                    let normalized = markdown::normalize_markdown(&msg.content).into_owned();
                    col = col.child(
                        TextView::markdown(("msg-md", msg.id.clone()), normalized).selectable(true),
                    );
                }

                col
            }
            Role::Tool => div()
                .w_full()
                .px(px(12.0))
                .py(px(8.0))
                .rounded(px(8.0))
                .bg(palette.fill)
                .border_1()
                .border_color(palette.line)
                .text_xs()
                .text_color(palette.text_secondary)
                .child(msg.content.clone()),
            Role::System => div()
                .w_full()
                .text_xs()
                .text_color(palette.text_muted)
                .child(msg.content.clone()),
        }
    }

    fn render_composer(&self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = theme::palette(cx);
        let (locale, active_run_id, run_state_label) = {
            let s = self.state.read(cx);
            let run = s.active_run();
            let rid = run.map(|r| r.id.clone());
            let label = run.map(|r| i18n::run_state_label(s.locale, &r.state));
            (s.locale, rid, label)
        };

        let is_running = active_run_id.is_some();
        let st_cancel = self.state.clone();

        div()
            .w_full()
            .px(px(20.0))
            .pb(px(16.0))
            .pt(px(8.0))
            .bg(palette.bg)
            .child(
                div()
                    .w_full()
                    .max_w(px(theme::CHAT_MAX_WIDTH))
                    .mx_auto()
                    .rounded(px(14.0))
                    .bg(palette.surface)
                    .border_1()
                    .border_color(palette.line_strong)
                    .p(px(10.0))
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    .child(Textarea::new(&self.composer).appearance(false))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div().text_xs().text_color(palette.text_muted).child(
                                    run_state_label
                                        .unwrap_or_else(|| i18n::t(locale, "chat.composerHint")),
                                ),
                            )
                            .child(if is_running {
                                Button::new("stop-run-btn")
                                    .danger()
                                    .small()
                                    .icon(IconName::SquareTerminal)
                                    .label(i18n::t(locale, "chat.stop"))
                                    .on_click(move |_, _, cx| {
                                        if let Some(rid) = active_run_id.clone() {
                                            st_cancel.update(cx, |s, cx| {
                                                s.cancel_run(rid, cx);
                                            });
                                        }
                                    })
                                    .into_any_element()
                            } else {
                                Button::new("send-msg-btn")
                                    .primary()
                                    .small()
                                    .icon(IconName::ArrowUp)
                                    .label(i18n::t(locale, "chat.send"))
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.submit_composer(window, cx);
                                    }))
                                    .into_any_element()
                            }),
                    ),
            )
    }
}

impl Render for ChatView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = theme::palette(cx);
        div()
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .flex_col()
            .bg(palette.bg)
            .child(self.render_header(window, cx))
            .child(self.render_transcript(window, cx))
            .child(self.render_composer(window, cx))
    }
}
