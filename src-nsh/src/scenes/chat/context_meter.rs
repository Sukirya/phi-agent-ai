//! Context window ring indicator + breakdown popover in the composer bar.

use std::rc::Rc;

use nsh_base::{PopoverEvent, button, popover};
use nsh_core::{element::ImageSrc, prelude::*};
use phi_domain::view::ContextUsageView;

use crate::{
    i18n::{self, format_compact_tokens},
    state::{AlwaysChanged, AppState},
    theme,
};

fn ring_svg(ratio: f64) -> ImageSrc {
    let r = 7.5_f64;
    let circ = 2.0 * std::f64::consts::PI * r;
    let clamped = ratio.clamp(0.0, 1.0);
    let offset = circ * (1.0 - clamped);
    let markup = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 20 20\" fill=\"none\">\
         <circle cx=\"10\" cy=\"10\" r=\"{r}\" stroke=\"currentColor\" stroke-opacity=\"0.2\" stroke-width=\"2.2\" />\
         <circle cx=\"10\" cy=\"10\" r=\"{r}\" stroke=\"currentColor\" stroke-width=\"2.2\" \
          stroke-linecap=\"round\" stroke-dasharray=\"{circ:.2}\" stroke-dashoffset=\"{offset:.2}\" \
          transform=\"rotate(-90 10 10)\" />\
         </svg>"
    );
    ImageSrc::svg_markup(&markup)
}

pub fn context_meter_view(state: Rc<AppState>) -> impl IntoElement {
    let open = signal(false);
    let locale = state.locale;
    let usage_state = state.clone();

    let usage_memo = computed(move || {
        AlwaysChanged(
            usage_state
                .selected_detail()
                .and_then(|d| d.session.context_usage),
        )
    });

    let trigger = button()
        .w(px(30.0))
        .h(px(30.0))
        .rounded_full()
        .items_center()
        .justify_center()
        .hover(|s| s.bg(theme::fill_hover()))
        .cursor_pointer()
        .accessibility_label(move || {
            let loc = locale.get();
            match usage_memo.get().0 {
                Some(u) if u.context_window.is_some_and(|w| w > 0) => {
                    let pct = ((u.used_tokens as f64 / u.context_window.unwrap() as f64)
                        .clamp(0.0, 1.0)
                        * 100.0)
                        .round() as u64;
                    let pct_str = pct.to_string();
                    SharedString::from(i18n::t_args(
                        loc,
                        "context.usedPercent",
                        &[("percent", &pct_str)],
                    ))
                }
                _ => SharedString::from(i18n::t(loc, "context.usage")),
            }
        })
        .child(dynamic(move || {
            let (ratio, col) = match usage_memo.get().0 {
                Some(u) if u.context_window.is_some_and(|w| w > 0) => {
                    let r =
                        (u.used_tokens as f64 / u.context_window.unwrap() as f64).clamp(0.0, 1.0);
                    let col = if r > 0.95 {
                        theme::danger()
                    } else if r > 0.8 {
                        theme::warning()
                    } else {
                        theme::accent()
                    };
                    (r, col)
                }
                _ => (0.0, theme::text_muted()),
            };
            Some(
                svg(ring_svg(ratio))
                    .w(px(20.0))
                    .h(px(20.0))
                    .text_color(col)
                    .into_element(),
            )
        }));

    popover()
        .open(move || Some(open.get()))
        .on_open_change(move |ev: &PopoverEvent| {
            if let PopoverEvent::OpenChange(next, _) = ev {
                open.set(*next);
            }
        })
        .placement(Placement::Top)
        .align(Align::End)
        .offset(px(8.0))
        .trigger(trigger)
        .child(
            view()
                .w(px(280.0))
                .p_4()
                .rounded_2xl()
                .bg(theme::surface_raised())
                .border_1()
                .border_color(theme::line_strong())
                .shadow_lg()
                .child(dynamic(move || {
                    let loc = locale.get();
                    match usage_memo.get().0 {
                        None => Some(
                            text(i18n::t(loc, "context.empty"))
                                .text_size(px(13.0))
                                .text_color(theme::text_muted())
                                .into_element(),
                        ),
                        Some(u) => Some(usage_panel(loc, &u).into_element()),
                    }
                })),
        )
}

fn usage_panel(loc: usize, u: &ContextUsageView) -> View {
    let win = u.context_window.filter(|&w| w > 0);
    let ratio = win
        .map(|w| (u.used_tokens as f64 / w as f64).clamp(0.0, 1.0))
        .unwrap_or(0.0);
    let pct = (ratio * 100.0).round() as u64;

    let chars = u.history_chars + u.tools_chars + u.system_chars;
    let scale = win.unwrap_or(u.used_tokens).max(1) as f64;
    let (msg_tok, tool_tok, sys_tok) = if chars > 0 {
        let m = ((u.used_tokens as f64 * u.history_chars as f64) / chars as f64).round() as u64;
        let t = ((u.used_tokens as f64 * u.tools_chars as f64) / chars as f64).round() as u64;
        let s = u.used_tokens.saturating_sub(m).saturating_sub(t);
        (m, t, s)
    } else {
        (0, 0, 0)
    };
    let remaining = win.map(|w| w.saturating_sub(u.used_tokens));

    let msg_col = theme::accent();
    let tool_col = AdaptiveColor::rgb(0x8B5CF6, 0xA78BFA);
    let sys_col = theme::warning();

    let bar_w = 246.0_f32;
    let seg_w = |tok: u64| ((tok as f64 / scale).clamp(0.0, 1.0) as f32) * bar_w;

    let speed_str = if u.average_tps.is_finite() && u.average_tps > 0.0 {
        format!("{:.1} tok/s", u.average_tps)
    } else {
        "—".to_owned()
    };
    let cache_str = if u.total_tokens > 0 {
        format!("{}%", (u.cache_hit * 100.0).round() as u64)
    } else {
        "—".to_owned()
    };

    view()
        .w_full()
        .flex_col()
        .gap_3()
        .child(
            view()
                .flex_row()
                .items_center()
                .justify_between()
                .child(
                    text(format!(
                        "{} / {}",
                        format_compact_tokens(u.used_tokens),
                        win.map(format_compact_tokens)
                            .unwrap_or_else(|| "—".to_owned())
                    ))
                    .text_size(px(14.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(theme::text_primary()),
                )
                .child(when(
                    move || win.is_some(),
                    move || {
                        text(format!("{pct}%"))
                            .text_size(px(12.5))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(theme::text_muted())
                    },
                )),
        )
        .child(
            view()
                .w(px(bar_w))
                .h(px(6.0))
                .rounded_full()
                .bg(theme::fill())
                .overflow_hidden()
                .flex_row()
                .child(view().h_full().w(px(seg_w(msg_tok))).bg(msg_col))
                .child(view().h_full().w(px(seg_w(tool_tok))).bg(tool_col))
                .child(view().h_full().w(px(seg_w(sys_tok))).bg(sys_col)),
        )
        .child(
            view()
                .flex_col()
                .gap_1()
                .child(breakdown_row(
                    msg_col,
                    i18n::t(loc, "context.messages"),
                    format_compact_tokens(msg_tok),
                ))
                .child(breakdown_row(
                    tool_col,
                    i18n::t(loc, "context.systemTools"),
                    format_compact_tokens(tool_tok),
                ))
                .child(breakdown_row(
                    sys_col,
                    i18n::t(loc, "context.systemPrompt"),
                    format_compact_tokens(sys_tok),
                ))
                .child(breakdown_row(
                    theme::fill_strong(),
                    i18n::t(loc, "context.remaining"),
                    remaining
                        .map(format_compact_tokens)
                        .unwrap_or_else(|| "—".to_owned()),
                )),
        )
        .child(
            view()
                .pt_2()
                .border_t_1()
                .border_color(theme::line())
                .flex_row()
                .justify_between()
                .child(stat_cell(
                    i18n::t(loc, "context.turnsSteps"),
                    format!("{} / {}", u.turns, u.steps),
                ))
                .child(stat_cell(i18n::t(loc, "context.speed"), speed_str))
                .child(stat_cell(i18n::t(loc, "context.cacheHit"), cache_str)),
        )
}

fn breakdown_row(dot_col: AdaptiveColor, label: String, val: String) -> View {
    view()
        .flex_row()
        .items_center()
        .justify_between()
        .child(
            view()
                .flex_row()
                .items_center()
                .gap_2()
                .child(view().w(px(7.0)).h(px(7.0)).rounded_full().bg(dot_col))
                .child(
                    text(label)
                        .text_size(px(12.0))
                        .text_color(theme::text_secondary()),
                ),
        )
        .child(
            text(val)
                .text_size(px(12.0))
                .font_family("monospace")
                .text_color(theme::text_primary()),
        )
}

fn stat_cell(label: String, value: String) -> View {
    view()
        .flex_col()
        .gap(px(2.0))
        .child(
            text(label)
                .text_size(px(11.0))
                .text_color(theme::text_muted()),
        )
        .child(
            text(value)
                .text_size(px(12.5))
                .font_weight(FontWeight::MEDIUM)
                .text_color(theme::text_primary()),
        )
}
