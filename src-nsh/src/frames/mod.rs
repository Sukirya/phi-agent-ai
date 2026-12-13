//! Responsive shell layout projecting the single typed `NavState` into
//! `SplitFrame` (`>= 760px`) or `StackFrame` (`< 760px`), while honoring mobile
//! safe-area insets and soft-keyboard height.

use std::rc::Rc;

use nsh_base::button;
use nsh_core::prelude::*;

use crate::{
    nav::Page,
    scenes::{
        chat::{artifact::artifact_panel_view, chat_scene},
        sessions::session_sidebar_view,
        settings::{settings_content_view, settings_sidebar_view},
    },
    state::{AlwaysChanged, AppState},
    theme,
};

pub fn app_shell(state: Rc<AppState>) -> View {
    let wide = state.wide;
    let nav = state.nav;
    let in_settings = computed(move || nav.in_settings());
    let active_artifact = computed(move || AlwaysChanged(nav.active_artifact()));
    let show_split_sidebar =
        computed(move || wide.get() && (in_settings.get() || !nav.sidebar_collapsed.get()));
    let show_drawer = computed(move || !wide.get() && nav.drawer_open.get());

    // Keep the chat scene mounted once so switching to settings or resizing
    // the window never discards transcript scroll state or composer focus.
    let chat_view = chat_scene(state.clone());

    let sidebar_state = state.clone();
    let stage_state = state.clone();
    let artifact_state = state.clone();
    let drawer_state = state.clone();
    let backdrop_nav = nav;

    view()
        .relative()
        .flex_row()
        .w_full()
        .h_full()
        .bg(theme::bg())
        .pt(move || safe_area().top)
        .pb(move || {
            let kb = keyboard_height().0;
            if kb > 0.0 { px(kb) } else { safe_area().bottom }
        })
        .on_layout(move |bounds: &Bounds<Points>| {
            wide.set(bounds.size.width.0 >= theme::SPLIT_BREAKPOINT);
        })
        // Split sidebar: switches seamlessly between sessions and settings nav.
        .child(when(show_split_sidebar, move || {
            let st = sidebar_state.clone();
            view().h_full().flex_shrink_0().child(dynamic(move || {
                if in_settings.get() {
                    Some(settings_sidebar_view(st.clone()).into_element())
                } else {
                    Some(session_sidebar_view(st.clone(), false).into_element())
                }
            }))
        }))
        // Main stage: chat + optional split artifact pane, or settings/pushed stack page.
        .child(
            view()
                .flex_1()
                .min_w_0()
                .h_full()
                .flex_row()
                .child(
                    view()
                        .flex_1()
                        .min_w_0()
                        .h_full()
                        .flex_col()
                        .child(dynamic(move || {
                            let top = stage_state.nav.top();
                            match top {
                                Some(page) if page.is_settings() => Some(
                                    settings_content_view(stage_state.clone(), page).into_element(),
                                ),
                                Some(Page::Artifact(summary)) if !wide.get() => Some(
                                    artifact_panel_view(stage_state.clone(), summary)
                                        .into_element(),
                                ),
                                _ => Some(chat_view.clone().into_element()),
                            }
                        })),
                )
                .child(when(
                    move || {
                        wide.get() && !in_settings.get() && active_artifact.with(|a| a.0.is_some())
                    },
                    move || {
                        let st = artifact_state.clone();
                        view()
                            .w(px(460.0))
                            .h_full()
                            .flex_shrink_0()
                            .border_l_1()
                            .border_color(theme::line())
                            .child(dynamic(move || {
                                let summary = active_artifact.get().0?;
                                Some(artifact_panel_view(st.clone(), summary).into_element())
                            }))
                    },
                )),
        )
        // Stack-mode slide-over drawer with translucent backdrop.
        .child(when(show_drawer, move || {
            let st = drawer_state.clone();
            view()
                .absolute()
                .top_0()
                .bottom_0()
                .left_0()
                .right_0()
                .z_index(40)
                .flex_row()
                .child(
                    view()
                        .h_full()
                        .shadow_lg()
                        .child(session_sidebar_view(st, true)),
                )
                .child(
                    button()
                        .flex_1()
                        .h_full()
                        .bg(theme::backdrop())
                        .on_press(move || backdrop_nav.drawer_open.set(false)),
                )
        }))
}
