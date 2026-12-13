//! Shared UI v2 settings layout primitives (`ListGroup`, `NavRow`, `ChoiceRow`,
//! `SwitchRow`, `FieldRow`, `InfoRow`, and the `SettingsPage` container).

use std::rc::Rc;

use nsh_base::button;
use nsh_core::prelude::*;

use crate::{state::AppState, theme, ui::controls::toggle_switch};

/// Centered scrollable settings page container (`<= 680px` content column).
pub fn settings_page_shell(
    state: Rc<AppState>,
    title_text: impl Fn() -> String + 'static,
    description_text: Option<String>,
    back_label: Option<String>,
    action: Option<AnyElement>,
    body: View,
) -> View {
    let nav_back = state.clone();
    let wide = state.wide;
    let has_back = back_label.is_some();
    let back_str = back_label.unwrap_or_default();

    let mut header_row = view()
        .w_full()
        .flex_row()
        .items_center()
        .justify_between()
        .gap_3();

    let mut title_col = view().flex_col().gap_1().flex_1().min_w_0();
    title_col = title_col.child(
        text(title_text)
            .text_size(px(22.0))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(theme::text_primary()),
    );
    if let Some(desc) = description_text {
        title_col = title_col.child(
            text(desc)
                .text_size(px(13.0))
                .line_height(px(19.0))
                .text_color(theme::text_muted()),
        );
    }
    header_row = header_row.child(title_col);
    if let Some(act) = action {
        header_row = header_row.child(act);
    }

    let mut content = view()
        .w_full()
        .max_w(px(theme::SETTINGS_MAX_WIDTH))
        .self_center()
        .flex_col()
        .gap_5()
        .px_6()
        .py_6();

    if has_back {
        let back_btn = button()
            .flex_row()
            .items_center()
            .gap_1()
            .self_start()
            .px_2()
            .py_1()
            .rounded_md()
            .hover(|s| s.bg(theme::fill_hover()))
            .cursor_pointer()
            .on_press(move || {
                nav_back.nav.back(wide.get_untracked());
            })
            .child(theme::icon_colored(
                "chevron-left",
                16.0,
                theme::accent_text(),
            ))
            .child(
                text(back_str)
                    .text_size(px(13.0))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(theme::accent_text()),
            );
        content = content.child(back_btn);
    }

    content = content.child(header_row).child(body);

    view()
        .flex_1()
        .min_w_0()
        .h_full()
        .bg(move || {
            if wide.get() {
                theme::bg()
            } else {
                theme::bg_grouped()
            }
        })
        .child(scroll().w_full().h_full().child(content))
}

/// Grouped card with an optional uppercase-style section header and muted footer.
pub fn list_group(title: Option<String>, card_children: View, footer: Option<String>) -> View {
    let mut group = view().w_full().flex_col().gap_2();
    if let Some(heading) = title {
        group = group.child(
            text(heading)
                .text_size(px(12.0))
                .font_weight(FontWeight::MEDIUM)
                .text_color(theme::text_muted())
                .px_1(),
        );
    }
    group = group.child(
        view()
            .w_full()
            .flex_col()
            .rounded_xl()
            .bg(theme::surface())
            .border_1()
            .border_color(theme::line())
            .overflow_hidden()
            .child(card_children),
    );
    if let Some(note) = footer {
        group = group.child(
            text(note)
                .text_size(px(12.0))
                .line_height(px(17.0))
                .text_color(theme::text_muted())
                .px_1(),
        );
    }
    group
}

pub fn row_divider() -> View {
    view().w_full().h(px(1.0)).bg(theme::line())
}

/// Interactive row that navigates into a detail page (`icon · title · desc · value · ›`).
pub fn nav_row(
    icon_id: Option<&'static str>,
    title: impl IntoReactive<SharedString>,
    description: Option<String>,
    trailing: Option<AnyElement>,
    on_press: impl Fn() + 'static,
) -> impl IntoElement {
    let mut left = view().flex_col().gap(px(2.0)).flex_1().min_w_0();
    left = left.child(
        text(title)
            .text_size(px(14.0))
            .font_weight(FontWeight::MEDIUM)
            .text_color(theme::text_primary())
            .truncate(),
    );
    if let Some(desc) = description {
        if !desc.is_empty() {
            left = left.child(
                text(desc)
                    .text_size(px(12.0))
                    .line_height(px(17.0))
                    .text_color(theme::text_muted()),
            );
        }
    }

    let mut row = button()
        .w_full()
        .min_h(px(48.0))
        .px_4()
        .py_3()
        .flex_row()
        .items_center()
        .gap_3()
        .bg(AdaptiveColor::TRANSPARENT)
        .hover(|s| s.bg(theme::fill_hover()))
        .active(|s| s.bg(theme::fill_press()))
        .cursor_pointer()
        .transition_colors()
        .on_press(move || on_press());

    if let Some(id) = icon_id {
        row = row.child(theme::icon_colored(id, 18.0, theme::text_secondary()));
    }
    row = row.child(left);
    if let Some(extra) = trailing {
        row = row.child(extra);
    }
    row.child(theme::icon_colored(
        "chevron-right",
        16.0,
        theme::text_muted(),
    ))
}

/// Row with a toggle switch on the right.
pub fn switch_row(
    icon_id: Option<&'static str>,
    title: String,
    description: Option<String>,
    checked: impl Fn() -> bool + Copy + 'static,
    on_toggle: impl Fn(bool) + 'static,
) -> View {
    let aria = title.clone();
    let mut left = view().flex_col().gap(px(2.0)).flex_1().min_w_0();
    left = left.child(
        text(title)
            .text_size(px(14.0))
            .font_weight(FontWeight::MEDIUM)
            .text_color(theme::text_primary()),
    );
    if let Some(desc) = description {
        if !desc.is_empty() {
            left = left.child(
                text(desc)
                    .text_size(px(12.0))
                    .line_height(px(17.0))
                    .text_color(theme::text_muted()),
            );
        }
    }

    let mut row = view()
        .w_full()
        .min_h(px(50.0))
        .px_4()
        .py_3()
        .flex_row()
        .items_center()
        .gap_3();
    if let Some(id) = icon_id {
        row = row.child(theme::icon_colored(id, 18.0, theme::text_secondary()));
    }
    row.child(left)
        .child(toggle_switch(checked, aria, on_toggle))
}

/// Row offering mutually exclusive option pills (compact, zero-popup latency).
pub fn choice_row<T: Copy + PartialEq + 'static>(
    icon_id: Option<&'static str>,
    title: String,
    description: Option<String>,
    options: Vec<(T, String)>,
    current: impl Fn() -> T + Copy + 'static,
    on_select: impl Fn(T) + Clone + 'static,
) -> View {
    let mut left = view().flex_col().gap(px(2.0)).flex_1().min_w_0();
    left = left.child(
        text(title)
            .text_size(px(14.0))
            .font_weight(FontWeight::MEDIUM)
            .text_color(theme::text_primary()),
    );
    if let Some(desc) = description {
        if !desc.is_empty() {
            left = left.child(
                text(desc)
                    .text_size(px(12.0))
                    .line_height(px(17.0))
                    .text_color(theme::text_muted()),
            );
        }
    }

    let mut pills = view()
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap_1()
        .p(px(3.0))
        .rounded_lg()
        .bg(theme::fill())
        .border_1()
        .border_color(theme::line());

    for (val, label) in options {
        let on_sel = on_select.clone();
        pills = pills.child(
            button()
                .h(px(28.0))
                .px_3()
                .rounded_md()
                .items_center()
                .justify_center()
                .bg(move || {
                    if current() == val {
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
                            if current() == val {
                                theme::accent_text()
                            } else {
                                theme::text_secondary()
                            }
                        }),
                ),
        );
    }

    let mut row = view()
        .w_full()
        .min_h(px(52.0))
        .px_4()
        .py_3()
        .flex_row()
        .flex_wrap()
        .items_center()
        .justify_between()
        .gap_3();
    if let Some(id) = icon_id {
        row = row.child(theme::icon_colored(id, 18.0, theme::text_secondary()));
    }
    row.child(left).child(pills)
}

/// Stacked form field row inside a `list_group`.
pub fn field_row(label: String, description: Option<String>, control: impl IntoElement) -> View {
    let mut col = view().w_full().px_4().py_3().flex_col().gap_2();
    let mut head = view().flex_col().gap(px(2.0));
    head = head.child(
        text(label)
            .text_size(px(13.5))
            .font_weight(FontWeight::MEDIUM)
            .text_color(theme::text_primary()),
    );
    if let Some(desc) = description {
        if !desc.is_empty() {
            head = head.child(
                text(desc)
                    .text_size(px(12.0))
                    .line_height(px(17.0))
                    .text_color(theme::text_muted()),
            );
        }
    }
    col = col.child(head).child(control);
    col
}

/// Read-only key/value row with an optional trailing action.
pub fn info_row(
    icon_id: Option<&'static str>,
    label: String,
    value: impl IntoReactive<SharedString>,
    action: Option<AnyElement>,
) -> View {
    let mut row = view()
        .w_full()
        .min_h(px(46.0))
        .px_4()
        .py_3()
        .flex_row()
        .items_center()
        .gap_3();
    if let Some(id) = icon_id {
        row = row.child(theme::icon_colored(id, 18.0, theme::text_secondary()));
    }
    row = row
        .child(
            text(label)
                .text_size(px(13.5))
                .font_weight(FontWeight::MEDIUM)
                .text_color(theme::text_primary())
                .flex_shrink_0(),
        )
        .child(
            text(value)
                .text_size(px(13.0))
                .text_color(theme::text_muted())
                .select_text()
                .flex_1()
                .truncate(),
        );
    if let Some(act) = action {
        row = row.child(act);
    }
    row
}

pub fn empty_card(message: String) -> View {
    view()
        .w_full()
        .px_4()
        .py_6()
        .items_center()
        .justify_center()
        .child(
            text(message)
                .text_size(px(13.0))
                .text_color(theme::text_muted()),
        )
}
