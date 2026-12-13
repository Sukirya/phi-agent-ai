//! Tool execution approval card following the backend's structured risk tier:
//! low = quiet inline bar, medium = bordered card, high = danger-accented card
//! with action digest, scope note, and explicit "Approve & run" button.

use std::rc::Rc;

use nsh_core::prelude::*;
use phi_domain::view::PendingApprovalView;
use serde_json::Value;

use crate::{
    i18n::{self, format_countdown, risk_tag_label},
    state::AppState,
    theme,
    ui::controls::{
        PillTone, danger_button, ghost_button, pill_badge, primary_button, secondary_button,
    },
};

fn preview_text(value: &Value) -> String {
    if let Some(cmd) = value.get("command").and_then(Value::as_str) {
        return format!("$ {cmd}");
    }
    serde_json::to_string_pretty(value).unwrap_or_else(|_| value.to_string())
}

pub fn approval_card_view(state: Rc<AppState>, approval: PendingApprovalView) -> View {
    let locale = state.locale;
    let now_ms = state.now_ms;
    let busy = signal(false);
    let level = approval.risk_level.clone();
    let expires_at = approval.expires_at.clone();

    let expired = computed(move || format_countdown(&expires_at, now_ms.get()).is_none());

    let approve_state = state.clone();
    let approve_id = approval.id.clone();
    let on_approve = move || {
        if busy.get_untracked() || expired.get_untracked() {
            return;
        }
        busy.set(true);
        approve_state.resolve_approval(approve_id.clone(), true);
    };

    let deny_state = state.clone();
    let deny_id = approval.id.clone();
    let on_deny = move || {
        if busy.get_untracked() || expired.get_untracked() {
            return;
        }
        busy.set(true);
        deny_state.resolve_approval(deny_id.clone(), false);
    };

    let preview = preview_text(&approval.args_preview);

    if level == "low" {
        return view()
            .w_full()
            .px_3()
            .py_2()
            .rounded_xl()
            .bg(theme::surface())
            .border_1()
            .border_color(theme::line())
            .flex_row()
            .items_center()
            .gap_3()
            .child(theme::icon_colored(
                "shield-check",
                16.0,
                theme::text_secondary(),
            ))
            .child(
                text(preview)
                    .text_size(px(12.5))
                    .font_family("monospace")
                    .text_color(theme::text_primary())
                    .truncate()
                    .flex_1(),
            )
            .child(
                view()
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .child(ghost_button(
                        move || i18n::t(locale.get(), "approval.deny"),
                        on_deny,
                    ))
                    .child(primary_button(
                        move || i18n::t(locale.get(), "approval.approve"),
                        on_approve,
                    )),
            );
    }

    let is_high = level == "high";
    let border_col = if is_high {
        theme::danger()
    } else {
        theme::line_strong()
    };
    let shield_icon = if is_high {
        "shield-alert"
    } else {
        "shield-check"
    };
    let shield_col = if is_high {
        theme::danger()
    } else {
        theme::warning()
    };
    let risk_tone = if is_high {
        PillTone::Danger
    } else {
        PillTone::Warning
    };
    let level_for_tag = level.clone();
    let expires_for_timer = approval.expires_at.clone();
    let short_digest: String = approval.action_digest.chars().take(24).collect();
    let digest_display = format!("{short_digest}…");

    let mut card = view()
        .w_full()
        .p_4()
        .rounded_2xl()
        .bg(theme::surface())
        .border_1()
        .border_color(border_col)
        .shadow_sm()
        .flex_col()
        .gap_3()
        .child(
            view()
                .flex_row()
                .items_center()
                .gap_2()
                .child(theme::icon_colored(shield_icon, 18.0, shield_col))
                .child(
                    text(approval.tool_id.clone())
                        .text_size(px(14.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme::text_primary()),
                )
                .child(pill_badge(
                    move || risk_tag_label(locale.get(), &level_for_tag),
                    risk_tone,
                ))
                .child(view().flex_1())
                .child(
                    text(move || {
                        let loc = locale.get();
                        match format_countdown(&expires_for_timer, now_ms.get()) {
                            Some(time) => {
                                i18n::t_args(loc, "approval.expiresIn", &[("time", &time)])
                            }
                            None => i18n::t(loc, "common.expired"),
                        }
                    })
                    .text_size(px(12.0))
                    .text_color(move || {
                        if expired.get() {
                            theme::danger_text()
                        } else {
                            theme::text_muted()
                        }
                    }),
                ),
        )
        .child(
            text(approval.risk.clone())
                .text_size(px(13.5))
                .line_height(px(20.0))
                .text_color(theme::text_secondary()),
        )
        .child(
            view()
                .w_full()
                .p_3()
                .rounded_lg()
                .bg(theme::fill())
                .border_1()
                .border_color(theme::line())
                .child(
                    text(preview)
                        .text_size(px(12.5))
                        .line_height(px(18.0))
                        .font_family("monospace")
                        .text_color(theme::text_primary())
                        .select_text(),
                ),
        )
        .child(
            text(move || {
                i18n::t_args(
                    locale.get(),
                    "approval.digest",
                    &[("digest", &digest_display)],
                )
            })
            .text_size(px(11.5))
            .font_family("monospace")
            .text_color(if is_high {
                theme::danger_text()
            } else {
                theme::text_muted()
            }),
        );

    let approve_btn = if is_high {
        danger_button(
            move || i18n::t(locale.get(), "approval.approveAndRun"),
            on_approve,
        )
    } else {
        primary_button(
            move || i18n::t(locale.get(), "approval.approve"),
            on_approve,
        )
    };

    let mut footer = view()
        .w_full()
        .flex_row()
        .flex_wrap()
        .items_center()
        .justify_between()
        .gap_3();

    if is_high {
        footer = footer.child(
            text(move || i18n::t(locale.get(), "approval.scopeNote"))
                .text_size(px(12.0))
                .text_color(theme::text_muted())
                .flex_1(),
        );
    } else {
        footer = footer.child(view().flex_1());
    }

    footer = footer.child(
        view()
            .flex_row()
            .items_center()
            .gap_2()
            .child(secondary_button(
                move || i18n::t(locale.get(), "approval.deny"),
                on_deny,
            ))
            .child(approve_btn),
    );

    card = card.child(footer);
    card
}
