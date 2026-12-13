//! Shared UI v2 primitives built on `nsh_core` and `nsh_base`.

pub mod controls;
pub mod settings_rows;

use std::rc::Rc;

use nsh_base::button;
use nsh_core::prelude::*;

use crate::{
    state::{AppState, ToastTone},
    theme,
};

/// Floating toast stack anchored at the bottom center of the window.
pub fn toast_host(state: Rc<AppState>) -> impl IntoElement {
    let toasts = state.toasts;
    let dismiss_state = state.clone();
    view()
        .absolute()
        .bottom(px(24.0))
        .left_0()
        .right_0()
        .items_center()
        .pointer_events(PointerEvents::BoxNone)
        .z_index(100)
        .child(
            view()
                .flex_col()
                .gap_2()
                .max_w(px(420.0))
                .px_4()
                .child(each(
                    toasts,
                    |item| item.id,
                    move |item, _| {
                        let st = dismiss_state.clone();
                        let tone = item.get_untracked().tone;
                        let id = item.get_untracked().id;
                        let (border_col, dot_col) = match tone {
                            ToastTone::Success => (theme::success(), theme::success()),
                            ToastTone::Danger => (theme::danger(), theme::danger()),
                            ToastTone::Neutral => (theme::line_strong(), theme::accent()),
                        };
                        button()
                            .flex_row()
                            .items_center()
                            .gap_2()
                            .px_4()
                            .py_3()
                            .rounded_xl()
                            .bg(theme::surface_raised())
                            .border_1()
                            .border_color(border_col)
                            .shadow_lg()
                            .cursor_pointer()
                            .on_press(move || st.dismiss_toast(id))
                            .child(
                                view()
                                    .w(px(8.0))
                                    .h(px(8.0))
                                    .rounded_full()
                                    .bg(dot_col)
                                    .flex_shrink_0(),
                            )
                            .child(
                                text(move || item.get().message)
                                    .text_size(px(13.0))
                                    .line_height(px(19.0))
                                    .text_color(theme::text_primary())
                                    .flex_1(),
                            )
                    },
                )),
        )
}
