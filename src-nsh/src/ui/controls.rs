//! Reusable interactive controls matching UI v2 styling and density.

use nsh_base::{ButtonElement, button, input};
use nsh_core::prelude::*;

use crate::theme;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PillTone {
    Neutral,
    Accent,
    Success,
    Warning,
    Danger,
}

pub fn primary_button(
    label: impl IntoReactive<SharedString>,
    on_press: impl Fn() + 'static,
) -> ButtonElement {
    button()
        .flex_row()
        .items_center()
        .justify_center()
        .gap_2()
        .h(px(34.0))
        .px_4()
        .rounded_lg()
        .bg(theme::accent())
        .hover(|s| s.opacity(0.92))
        .active(|s| s.opacity(0.84))
        .cursor_pointer()
        .transition_colors()
        .on_press(move || on_press())
        .child(
            text(label)
                .text_size(px(13.0))
                .font_weight(FontWeight::MEDIUM)
                .text_color(rgb(0xFFFFFF)),
        )
}

pub fn secondary_button(
    label: impl IntoReactive<SharedString>,
    on_press: impl Fn() + 'static,
) -> ButtonElement {
    button()
        .flex_row()
        .items_center()
        .justify_center()
        .gap_2()
        .h(px(34.0))
        .px_3()
        .rounded_lg()
        .bg(theme::surface())
        .border_1()
        .border_color(theme::line_strong())
        .hover(|s| s.bg(theme::fill()))
        .active(|s| s.bg(theme::fill_strong()))
        .cursor_pointer()
        .transition_colors()
        .on_press(move || on_press())
        .child(
            text(label)
                .text_size(px(13.0))
                .font_weight(FontWeight::MEDIUM)
                .text_color(theme::text_primary()),
        )
}

pub fn ghost_button(
    label: impl IntoReactive<SharedString>,
    on_press: impl Fn() + 'static,
) -> ButtonElement {
    button()
        .flex_row()
        .items_center()
        .justify_center()
        .gap_2()
        .h(px(32.0))
        .px_3()
        .rounded_lg()
        .bg(AdaptiveColor::TRANSPARENT)
        .hover(|s| s.bg(theme::fill_hover()))
        .active(|s| s.bg(theme::fill_press()))
        .cursor_pointer()
        .transition_colors()
        .on_press(move || on_press())
        .child(
            text(label)
                .text_size(px(13.0))
                .font_weight(FontWeight::MEDIUM)
                .text_color(theme::text_secondary()),
        )
}

pub fn danger_button(
    label: impl IntoReactive<SharedString>,
    on_press: impl Fn() + 'static,
) -> ButtonElement {
    button()
        .flex_row()
        .items_center()
        .justify_center()
        .gap_2()
        .h(px(34.0))
        .px_4()
        .rounded_lg()
        .bg(theme::danger())
        .hover(|s| s.opacity(0.92))
        .active(|s| s.opacity(0.84))
        .cursor_pointer()
        .transition_colors()
        .on_press(move || on_press())
        .child(
            text(label)
                .text_size(px(13.0))
                .font_weight(FontWeight::MEDIUM)
                .text_color(rgb(0xFFFFFF)),
        )
}

pub fn danger_ghost_button(
    label: impl IntoReactive<SharedString>,
    on_press: impl Fn() + 'static,
) -> ButtonElement {
    button()
        .flex_row()
        .items_center()
        .justify_center()
        .gap_2()
        .h(px(34.0))
        .px_3()
        .rounded_lg()
        .bg(theme::danger_tint())
        .border_1()
        .border_color(theme::danger().opacity(0.35))
        .hover(|s| s.bg(theme::danger().opacity(0.18)))
        .cursor_pointer()
        .transition_colors()
        .on_press(move || on_press())
        .child(
            text(label)
                .text_size(px(13.0))
                .font_weight(FontWeight::MEDIUM)
                .text_color(theme::danger_text()),
        )
}

pub fn icon_button(
    icon_id: &'static str,
    icon_size: f32,
    aria_label: impl Fn() -> String + 'static,
    on_press: impl Fn() + 'static,
) -> ButtonElement {
    button()
        .w(px(32.0))
        .h(px(32.0))
        .items_center()
        .justify_center()
        .rounded_lg()
        .bg(AdaptiveColor::TRANSPARENT)
        .hover(|s| s.bg(theme::fill_hover()))
        .active(|s| s.bg(theme::fill_press()))
        .cursor_pointer()
        .transition_colors()
        .accessibility_label(move || Some(SharedString::from(aria_label())))
        .on_press(move || on_press())
        .child(theme::icon_colored(
            icon_id,
            icon_size,
            theme::text_secondary(),
        ))
}

pub fn pill_badge(label: impl IntoReactive<SharedString>, tone: PillTone) -> View {
    let (bg_col, fg_col) = match tone {
        PillTone::Neutral => (theme::fill(), theme::text_secondary()),
        PillTone::Accent => (theme::accent_tint(), theme::accent_text()),
        PillTone::Success => (theme::success_tint(), theme::success_text()),
        PillTone::Warning => (theme::warning_tint(), theme::warning_text()),
        PillTone::Danger => (theme::danger_tint(), theme::danger_text()),
    };
    view()
        .px_2()
        .py(px(2.0))
        .rounded_full()
        .bg(bg_col)
        .items_center()
        .justify_center()
        .flex_shrink_0()
        .child(
            text(label)
                .text_size(px(11.0))
                .font_weight(FontWeight::MEDIUM)
                .text_color(fg_col),
        )
}

/// Styled single-line input field matching UI v2 tokens.
pub fn text_field(
    value: impl Fn() -> String + 'static,
    placeholder: impl Fn() -> String + 'static,
    on_change: impl Fn(&str) + 'static,
) -> Input {
    input()
        .value(value)
        .placeholder(placeholder)
        .on_change(on_change)
        .h(px(36.0))
        .px_3()
        .rounded_lg()
        .bg(theme::fill())
        .border_1()
        .border_color(theme::line())
        .text_size(px(13.5))
        .text_color(theme::text_primary())
}

/// Accessible on/off pill toggle styled with UI v2 accent blue.
pub fn toggle_switch(
    checked: impl Fn() -> bool + Copy + 'static,
    aria_label: String,
    on_toggle: impl Fn(bool) + 'static,
) -> ButtonElement {
    button()
        .w(px(42.0))
        .h(px(24.0))
        .py(px(2.0))
        .pr(px(2.0))
        .pl(move || if checked() { px(20.0) } else { px(2.0) })
        .rounded_full()
        .flex_row()
        .items_center()
        .bg(move || {
            if checked() {
                theme::accent()
            } else {
                theme::fill_strong()
            }
        })
        .cursor_pointer()
        .transition_colors()
        .role(Some(AccessibilityRole::Switch))
        .accessibility_label(Some(SharedString::from(aria_label)))
        .on_press(move || on_toggle(!checked()))
        .child(
            view()
                .w(px(20.0))
                .h(px(20.0))
                .rounded_full()
                .bg(rgb(0xFFFFFF))
                .shadow_sm(),
        )
}

/// Segmented control bar (e.g., Chat / Image / Decision pools or Memory scope).
pub fn segmented_bar<T: Copy + PartialEq + 'static>(
    options: Vec<(T, String)>,
    active: impl Fn() -> T + Copy + 'static,
    on_select: impl Fn(T) + Clone + 'static,
) -> View {
    let mut bar = view()
        .flex_row()
        .items_center()
        .gap_1()
        .p(px(3.0))
        .rounded_lg()
        .bg(theme::fill())
        .border_1()
        .border_color(theme::line());

    for (val, label) in options {
        let on_sel = on_select.clone();
        bar = bar.child(
            button()
                .flex_1()
                .h(px(28.0))
                .px_3()
                .rounded_md()
                .items_center()
                .justify_center()
                .bg(move || {
                    if active() == val {
                        theme::surface()
                    } else {
                        AdaptiveColor::TRANSPARENT
                    }
                })
                .cursor_pointer()
                .transition_colors()
                .on_press(move || on_sel(val))
                .child(
                    text(label)
                        .text_size(px(12.5))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(move || {
                            if active() == val {
                                theme::text_primary()
                            } else {
                                theme::text_muted()
                            }
                        }),
                ),
        );
    }
    bar
}
