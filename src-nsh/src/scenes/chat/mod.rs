//! Chat scene: top bar, virtualized message transcript with streaming and tool
//! disclosures, empty-session starter prompts, scroll-to-bottom pill, and composer.

pub mod activity;
pub mod approval;
pub mod artifact;
pub mod composer;
pub mod context_meter;
pub mod media;
pub mod model_menu;
pub mod rows;

use std::rc::Rc;

use nsh_base::button;
use nsh_core::prelude::*;
use phi_domain::view::{RunState, RunView};

use crate::{
    i18n::{self, format_countdown, run_state_label},
    markdown,
    nav::SettingsSection,
    scenes::chat::{
        activity::activity_group_view,
        approval::approval_card_view,
        artifact::artifact_card_view,
        composer::composer_view,
        media::{generated_images_view, message_image_view},
        rows::{TranscriptRow, is_active_run, project_transcript},
    },
    state::{AlwaysChanged, AppState},
    theme,
    ui::controls::{PillTone, icon_button, pill_badge, secondary_button},
};

pub fn chat_scene(state: Rc<AppState>) -> View {
    let locale = state.locale;
    let wide = state.wide;
    let scrolled = signal(false);
    let away_from_bottom = signal(false);
    let list_ref = element_ref();

    let projected = {
        let st = state.clone();
        computed(move || {
            let detail = st.selected_detail();
            let stream_visible = st.stream_visible();
            let run_active = st.is_running();
            AlwaysChanged(
                detail.map(|d| Rc::new(project_transcript(&d, stream_visible, run_active))),
            )
        })
    };

    let is_empty =
        computed(move || projected.with(|p| p.0.as_ref().is_none_or(|proj| proj.rows.is_empty())));

    // Top bar (adapts between split and stack layouts).
    let top_bar = {
        let st_drawer = state.clone();
        let st_expand = state.clone();
        let st_new_left = state.clone();
        let st_new_right = state.clone();
        let st_title = state.clone();
        let st_run = state.clone();
        let sidebar_collapsed = state.nav.sidebar_collapsed;

        view()
            .w_full()
            .h(px(48.0))
            .px_3()
            .flex_row()
            .items_center()
            .gap_2()
            .bg(theme::bg())
            .border_b_1()
            .border_color(move || {
                if scrolled.get() {
                    theme::line()
                } else {
                    AdaptiveColor::TRANSPARENT
                }
            })
            .child(when(
                move || !wide.get(),
                move || {
                    let st = st_drawer.clone();
                    icon_button(
                        "drawer",
                        18.0,
                        move || i18n::t(locale.get(), "sessions.openDrawer"),
                        move || st.nav.drawer_open.set(!st.nav.drawer_open.get_untracked()),
                    )
                },
            ))
            .child(when(
                move || wide.get() && sidebar_collapsed.get(),
                move || {
                    let st_e = st_expand.clone();
                    let st_n = st_new_left.clone();
                    view()
                        .flex_row()
                        .items_center()
                        .gap_1()
                        .child(icon_button(
                            "panel-left-open",
                            17.0,
                            move || i18n::t(locale.get(), "sessions.showSidebar"),
                            move || st_e.nav.sidebar_collapsed.set(false),
                        ))
                        .child(icon_button(
                            "square-pen",
                            17.0,
                            move || i18n::t(locale.get(), "sessions.new"),
                            move || st_n.create_session(),
                        ))
                },
            ))
            .child(
                view()
                    .flex_1()
                    .min_w_0()
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .child(
                        text(move || {
                            let loc = locale.get();
                            st_title
                                .selected_detail()
                                .map(|d| {
                                    if d.session.title.trim().is_empty() {
                                        i18n::t(loc, "sessions.untitled")
                                    } else {
                                        d.session.title
                                    }
                                })
                                .unwrap_or_else(|| i18n::t(loc, "sessions.untitled"))
                        })
                        .text_size(px(14.5))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme::text_primary())
                        .truncate(),
                    )
                    .child(dynamic(move || {
                        let run = st_run.current_main_run()?;
                        if !run.is_active() {
                            return None;
                        }
                        let loc = locale.get();
                        let tone = if run.state == RunState::WaitingApproval {
                            PillTone::Warning
                        } else {
                            PillTone::Accent
                        };
                        Some(pill_badge(run_state_label(loc, run.state), tone).into_element())
                    })),
            )
            .child(when(
                move || !wide.get(),
                move || {
                    let st = st_new_right.clone();
                    icon_button(
                        "square-pen",
                        17.0,
                        move || i18n::t(locale.get(), "sessions.new"),
                        move || st.create_session(),
                    )
                },
            ))
    };

    // Warning banner if node is degraded or no provider is configured yet.
    let status_banner = {
        let st = state.clone();
        dynamic(move || {
            let loc = locale.get();
            if !st.mode_ok() {
                let reason = st.bootstrap.with(|b| {
                    if b.mode_reason.is_empty() {
                        i18n::t(loc, "chat.nodeNotNormal")
                    } else {
                        b.mode_reason.clone()
                    }
                });
                return Some(
                    view()
                        .w_full()
                        .px_4()
                        .py_2()
                        .bg(theme::warning_tint())
                        .border_b_1()
                        .border_color(theme::warning().opacity(0.35))
                        .child(
                            text(reason)
                                .text_size(px(12.5))
                                .text_color(theme::warning_text()),
                        )
                        .into_element(),
                );
            }
            if st.selection.get().is_none() {
                let nav_st = st.clone();
                return Some(
                    view()
                        .w_full()
                        .px_4()
                        .py_2()
                        .bg(theme::fill())
                        .border_b_1()
                        .border_color(theme::line())
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .gap_3()
                        .child(
                            text(i18n::t(loc, "chat.noProvider"))
                                .text_size(px(12.5))
                                .text_color(theme::text_secondary())
                                .flex_1(),
                        )
                        .child(secondary_button(
                            i18n::t(loc, "settings.title"),
                            move || nav_st.nav.show_section(SettingsSection::Providers),
                        ))
                        .into_element(),
                );
            }
            None
        })
    };

    // Virtualized transcript list.
    let transcript_state = state.clone();
    let transcript_list = list(
        move || projected.with(|p| p.0.as_ref().map(|proj| proj.rows.len()).unwrap_or(0)),
        move |pos: Position| {
            let st = transcript_state.clone();
            let row_memo = computed(move || {
                AlwaysChanged(projected.with(|p| {
                    p.0.as_ref().and_then(|proj| {
                        let row = proj.rows.get(pos.index())?.clone();
                        Some((row, proj.clone()))
                    })
                }))
            });
            view()
                .w_full()
                .max_w(px(theme::CHAT_MAX_WIDTH))
                .self_center()
                .px_4()
                .py_2()
                .child(dynamic(move || {
                    let (row, proj) = row_memo.get().0?;
                    Some(render_transcript_row(st.clone(), row, &proj).into_element())
                }))
        },
    )
    .keys(move || {
        projected.with(|p| {
            p.0.as_ref()
                .map(|proj| {
                    proj.rows
                        .iter()
                        .map(|r| r.key().to_owned())
                        .collect::<Vec<String>>()
                })
                .unwrap_or_default()
        })
    })
    .element_ref(&list_ref)
    .alignment(ListAlignment::Bottom)
    .follow_end(px(56.0))
    .estimated_item_size(px(84.0))
    .content_padding_top(px(20.0))
    .content_padding_bottom(px(16.0))
    .on_scroll(move |ev: &ScrollEvent| {
        scrolled.set(ev.offset.y.0 > 4.0);
        let dist = (ev.content_size.height.0 - (ev.offset.y.0 + ev.size.height.0)).max(0.0);
        away_from_bottom.set(dist > 120.0);
    });

    // Empty-state greeting + two starter cards.
    let empty_state = {
        let st1 = state.clone();
        let st2 = state.clone();
        view()
            .flex_1()
            .w_full()
            .items_center()
            .justify_center()
            .px_6()
            .child(
                view()
                    .w_full()
                    .max_w(px(580.0))
                    .flex_col()
                    .items_center()
                    .gap_6()
                    .child(
                        view()
                            .w(px(46.0))
                            .h(px(46.0))
                            .rounded_2xl()
                            .bg(theme::accent_tint())
                            .items_center()
                            .justify_center()
                            .child(theme::icon_colored("phi", 24.0, theme::accent())),
                    )
                    .child(
                        text(move || i18n::t(locale.get(), "chat.emptyTitle"))
                            .text_size(px(22.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme::text_primary())
                            .text_center(),
                    )
                    .child(
                        view()
                            .w_full()
                            .flex_row()
                            .flex_wrap()
                            .gap_3()
                            .child(starter_card(
                                locale,
                                "layers",
                                "chat.starter.architectureTitle",
                                "chat.starter.architectureBody",
                                move || {
                                    let body = st1.t_untracked("chat.starter.architectureBody");
                                    st1.send_starter_prompt(body);
                                },
                            ))
                            .child(starter_card(
                                locale,
                                "file-search",
                                "chat.starter.reviewTitle",
                                "chat.starter.reviewBody",
                                move || {
                                    let body = st2.t_untracked("chat.starter.reviewBody");
                                    st2.send_starter_prompt(body);
                                },
                            )),
                    ),
            )
    };

    // Floating scroll-to-bottom button shown only when scrolled up.
    let scroll_to_bottom_btn = when(
        move || !is_empty.get() && away_from_bottom.get(),
        move || {
            button()
                .absolute()
                .bottom(px(14.0))
                .right(px(24.0))
                .w(px(36.0))
                .h(px(36.0))
                .rounded_full()
                .bg(theme::surface_raised())
                .border_1()
                .border_color(theme::line_strong())
                .shadow_md()
                .items_center()
                .justify_center()
                .hover(|s| s.bg(theme::fill()))
                .cursor_pointer()
                .accessibility_label(move || {
                    SharedString::from(i18n::t(locale.get(), "chat.scrollToBottom"))
                })
                .on_press(move || {
                    list_ref.scroll_to_end(!reduce_motion());
                    away_from_bottom.set(false);
                })
                .child(theme::icon_colored(
                    "arrow-down",
                    16.0,
                    theme::text_primary(),
                ))
        },
    );

    let stage = view()
        .relative()
        .flex_1()
        .min_h_0()
        .w_full()
        .flex_col()
        .child(when(is_empty, move || empty_state.clone()))
        .child(when(
            move || !is_empty.get(),
            move || transcript_list.clone().flex_1().w_full(),
        ))
        .child(scroll_to_bottom_btn);

    view()
        .flex_1()
        .min_w_0()
        .h_full()
        .flex_col()
        .bg(theme::bg())
        .child(top_bar)
        .child(status_banner)
        .child(stage)
        .child(composer_view(state))
}

fn starter_card(
    locale: Signal<usize>,
    icon_id: &'static str,
    title_key: &'static str,
    body_key: &'static str,
    on_press: impl Fn() + 'static,
) -> impl IntoElement {
    button()
        .flex_1()
        .min_w(px(220.0))
        .p_4()
        .rounded_2xl()
        .bg(theme::surface())
        .border_1()
        .border_color(theme::line())
        .hover(|s| s.bg(theme::fill_hover()).border_color(theme::line_strong()))
        .cursor_pointer()
        .transition_colors()
        .flex_col()
        .gap_2()
        .on_press(on_press)
        .child(
            view()
                .flex_row()
                .items_center()
                .gap_2()
                .child(theme::icon_colored(icon_id, 16.0, theme::accent()))
                .child(
                    text(move || i18n::t(locale.get(), title_key))
                        .text_size(px(14.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme::text_primary()),
                ),
        )
        .child(
            text(move || i18n::t(locale.get(), body_key))
                .text_size(px(12.5))
                .line_height(px(18.0))
                .text_color(theme::text_muted()),
        )
}

fn render_transcript_row(
    state: Rc<AppState>,
    row: TranscriptRow,
    proj: &rows::ProjectedTranscript,
) -> View {
    let locale = state.locale;
    match row {
        TranscriptRow::User {
            text: content,
            image_ids,
            ..
        } => {
            let mut bubble = view().max_w(px(620.0)).flex_col().gap_2().items_end();

            if !image_ids.is_empty() {
                let mut imgs = view().flex_row().flex_wrap().justify_end().gap_2();
                for id in image_ids {
                    imgs = imgs.child(message_image_view(state.clone(), id, 220.0));
                }
                bubble = bubble.child(imgs);
            }

            if !content.is_empty() {
                bubble = bubble.child(
                    view().px_4().py_3().rounded_2xl().bg(theme::fill()).child(
                        text(content)
                            .text_size(px(15.0))
                            .line_height(px(23.0))
                            .text_color(theme::text_primary())
                            .select_text(),
                    ),
                );
            }

            view().w_full().flex_row().justify_end().child(bubble)
        }
        TranscriptRow::AssistantText { text: content, .. } => {
            let copy_src = content.clone();
            let copy_state = state.clone();
            view()
                .w_full()
                .flex_col()
                .gap_1()
                .child(markdown::prose_view(move || content.clone(), false))
                .child(
                    view().flex_row().items_center().gap_1().child(
                        button()
                            .flex_row()
                            .items_center()
                            .gap_1()
                            .px_2()
                            .py_1()
                            .rounded_md()
                            .hover(|s| s.bg(theme::fill_hover()))
                            .cursor_pointer()
                            .accessibility_label(move || {
                                SharedString::from(i18n::t(locale.get(), "common.copy"))
                            })
                            .on_press(move || {
                                copy_state.copy_text_with_toast(
                                    copy_src.clone(),
                                    "common.copiedToClipboard",
                                );
                            })
                            .child(theme::icon_colored("copy", 13.0, theme::text_muted()))
                            .child(
                                text(move || i18n::t(locale.get(), "common.copy"))
                                    .text_size(px(11.5))
                                    .text_color(theme::text_muted()),
                            ),
                    ),
                )
        }
        TranscriptRow::Stream { .. } => {
            let st = state.clone();
            view()
                .w_full()
                .child(markdown::prose_view(move || st.stream_text(), true))
        }
        TranscriptRow::Image { asset_id, .. } => view()
            .w_full()
            .child(message_image_view(state, asset_id, 320.0)),
        TranscriptRow::GeneratedImages { tool_use_id, .. } => {
            let res = proj.tool_results.get(&tool_use_id).cloned();
            let active = state.is_running();
            generated_images_view(state, res, active)
        }
        TranscriptRow::Artifact {
            tool_use_id, input, ..
        } => {
            let res = proj.tool_results.get(&tool_use_id).cloned();
            let active = state.is_running();
            artifact_card_view(state, input, res, active)
        }
        TranscriptRow::ActivityGroup { key, items } => {
            let active = state.is_running();
            activity_group_view(state, key, items, proj.tool_results.clone(), active)
        }
        TranscriptRow::RedactedThinking { .. } => view()
            .flex_row()
            .items_center()
            .gap_2()
            .py_1()
            .child(theme::icon_colored("brain", 14.0, theme::text_muted()))
            .child(
                text(move || i18n::t(locale.get(), "chat.reasoningHidden"))
                    .text_size(px(12.5))
                    .text_color(theme::text_muted()),
            ),
        TranscriptRow::Approval { approval, .. } => approval_card_view(state, approval),
        TranscriptRow::RunNotice { run, .. } => run_notice_view(state, run),
        TranscriptRow::Pending { .. } => view()
            .flex_row()
            .items_center()
            .gap_2()
            .py_2()
            .child(
                view()
                    .w(px(8.0))
                    .h(px(8.0))
                    .rounded_full()
                    .bg(theme::accent()),
            )
            .child(
                text(move || i18n::t(locale.get(), "chat.waiting"))
                    .text_size(px(13.0))
                    .text_color(theme::text_muted()),
            ),
    }
}

fn run_notice_view(state: Rc<AppState>, run: RunView) -> View {
    let locale = state.locale;
    let now_ms = state.now_ms;
    let expanded = signal(false);

    if is_active_run(&run) {
        if let Some(retry_err) = run.retry_error.clone() {
            let attempt = run.retry_attempt.unwrap_or(1).to_string();
            let retry_at = run.retry_at.clone();
            let first_line = retry_err.lines().next().unwrap_or(&retry_err).to_owned();
            return view()
                .w_full()
                .p_3()
                .rounded_xl()
                .bg(theme::warning_tint())
                .border_1()
                .border_color(theme::warning().opacity(0.4))
                .flex_col()
                .gap_1()
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap_2()
                        .child(theme::icon_colored("refresh-cw", 14.0, theme::warning()))
                        .child(
                            text(move || {
                                let loc = locale.get();
                                if let Some(ref iso) = retry_at {
                                    if let Some(rem) = format_countdown(iso, now_ms.get()) {
                                        let secs = rem.trim_end_matches('s');
                                        return i18n::t_args(
                                            loc,
                                            "chat.retryCountdown",
                                            &[("attempt", &attempt), ("seconds", secs)],
                                        );
                                    }
                                }
                                i18n::t(loc, "chat.retryWaiting")
                            })
                            .text_size(px(13.0))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(theme::warning_text()),
                        ),
                )
                .child(
                    text(first_line)
                        .text_size(px(12.0))
                        .text_color(theme::warning_text()),
                );
        }
    }

    let is_aborted = run.state == RunState::Aborted;
    let detail_text = run
        .error
        .clone()
        .or_else(|| run.stop_confirmation.clone())
        .unwrap_or_default();
    let first_line = detail_text.lines().next().unwrap_or("").to_owned();
    let has_more = detail_text.contains('\n') || detail_text.len() > 140;
    let run_state = run.state;

    let (dot_col, bg_col, border_col, fg_col) = if is_aborted {
        (
            theme::text_muted(),
            theme::fill(),
            theme::line(),
            theme::text_secondary(),
        )
    } else {
        (
            theme::danger(),
            theme::danger_tint(),
            theme::danger().opacity(0.35),
            theme::danger_text(),
        )
    };

    let mut card = view()
        .w_full()
        .p_3()
        .rounded_xl()
        .bg(bg_col)
        .border_1()
        .border_color(border_col)
        .flex_col()
        .gap_2()
        .child(
            view()
                .flex_row()
                .items_center()
                .gap_2()
                .child(view().w(px(8.0)).h(px(8.0)).rounded_full().bg(dot_col))
                .child(
                    text(move || run_state_label(locale.get(), run_state))
                        .text_size(px(13.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(fg_col),
                )
                .child(
                    text(first_line)
                        .text_size(px(12.5))
                        .text_color(fg_col)
                        .truncate()
                        .flex_1(),
                )
                .child(when(
                    move || has_more,
                    move || {
                        button()
                            .px_2()
                            .py_1()
                            .rounded_md()
                            .hover(|s| s.bg(theme::fill_hover()))
                            .cursor_pointer()
                            .on_press(move || expanded.set(!expanded.get_untracked()))
                            .child(
                                text(move || i18n::t(locale.get(), "common.details"))
                                    .text_size(px(12.0))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(fg_col),
                            )
                    },
                )),
        );

    if has_more {
        let full = detail_text;
        card = card.child(when(expanded, move || {
            text(full.clone())
                .text_size(px(12.0))
                .line_height(px(18.0))
                .font_family("monospace")
                .text_color(fg_col)
                .select_text()
        }));
    }
    card
}
