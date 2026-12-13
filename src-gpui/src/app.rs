//! Root GPUI application view projecting `NavState` into `SplitFrame` (`>= 760px`)
//! or `StackFrame` (`< 760px`) with keyboard shortcuts and toast notifications.

use gpui_kit::{
    AppContext, Context, Entity, InteractiveElement, IntoElement, KeyBinding, ParentElement,
    Render, StatefulInteractiveElement, Styled, Subscription, Window, actions, div, px,
};

use crate::{
    nav::Page,
    state::AppState,
    theme,
    views::{
        artifact::render_artifact_panel,
        chat::ChatView,
        render_toasts,
        settings::render_settings_content,
        sidebar::{render_session_sidebar, render_settings_sidebar},
    },
};

actions!(phi_app, [NewSession, ToggleSettings, ToggleSidebar, Back]);

pub fn register_keybindings(cx: &mut gpui_kit::App) {
    cx.bind_keys([
        KeyBinding::new("secondary-n", NewSession, None),
        KeyBinding::new("secondary-,", ToggleSettings, None),
        KeyBinding::new("secondary-b", ToggleSidebar, None),
        KeyBinding::new("escape", Back, None),
    ]);
}

pub struct PhiApp {
    state: Entity<AppState>,
    chat_view: Entity<ChatView>,
    _state_sub: Subscription,
}

impl PhiApp {
    pub fn new(state: Entity<AppState>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let chat_view = cx.new(|cx| ChatView::new(state.clone(), window, cx));
        let state_sub = cx.observe(&state, |_, _, cx| cx.notify());
        Self {
            state,
            chat_view,
            _state_sub: state_sub,
        }
    }
}

impl Render for PhiApp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = theme::palette(cx);
        let wide = window.bounds().size.width >= px(theme::SPLIT_BREAKPOINT);

        let (in_settings, show_split_sidebar, show_drawer, top_page, active_artifact) = {
            let s = self.state.read(cx);
            let in_s = s.nav.in_settings();
            (
                in_s,
                wide && (in_s || !s.nav.sidebar_collapsed),
                !wide && s.nav.drawer_open,
                s.nav.top(),
                s.nav.active_artifact(),
            )
        };

        let st_new = self.state.clone();
        let st_settings = self.state.clone();
        let st_sidebar = self.state.clone();
        let st_back = self.state.clone();
        let st_backdrop = self.state.clone();

        let main_stage = match &top_page {
            Some(page) if page.is_settings() => {
                render_settings_content(&self.state, page, window, cx).into_any_element()
            }
            Some(Page::Artifact(summary)) if !wide => {
                render_artifact_panel(&self.state, summary, window, cx).into_any_element()
            }
            _ => self.chat_view.clone().into_any_element(),
        };

        div()
            .id("phi-app-root")
            .relative()
            .w_full()
            .h_full()
            .flex()
            .flex_row()
            .bg(palette.bg)
            .text_color(palette.text_primary)
            .on_action(move |_: &NewSession, _, cx| {
                st_new.update(cx, |s, cx| s.create_session(cx));
            })
            .on_action(move |_: &ToggleSettings, window, cx| {
                let is_wide = window.bounds().size.width >= px(theme::SPLIT_BREAKPOINT);
                st_settings.update(cx, |s, cx| {
                    if s.nav.in_settings() {
                        s.nav.close_settings();
                    } else {
                        s.nav.open_settings(is_wide);
                    }
                    cx.notify();
                });
            })
            .on_action(move |_: &ToggleSidebar, window, cx| {
                let is_wide = window.bounds().size.width >= px(theme::SPLIT_BREAKPOINT);
                st_sidebar.update(cx, |s, cx| {
                    if is_wide {
                        s.nav.sidebar_collapsed = !s.nav.sidebar_collapsed;
                    } else {
                        s.nav.drawer_open = !s.nav.drawer_open;
                    }
                    cx.notify();
                });
            })
            .on_action(move |_: &Back, window, cx| {
                let is_wide = window.bounds().size.width >= px(theme::SPLIT_BREAKPOINT);
                st_back.update(cx, |s, cx| {
                    if s.nav.back(is_wide) {
                        cx.notify();
                    }
                });
            })
            // Split sidebar
            .when(show_split_sidebar, |el| {
                el.child(if in_settings {
                    render_settings_sidebar(&self.state, window, cx).into_any_element()
                } else {
                    render_session_sidebar(&self.state, false, window, cx).into_any_element()
                })
            })
            // Main stage + optional split artifact pane
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .flex()
                    .flex_row()
                    .child(main_stage)
                    .when_some(
                        if wide && !in_settings {
                            active_artifact
                        } else {
                            None
                        },
                        |el, summary| {
                            el.child(render_artifact_panel(&self.state, &summary, window, cx))
                        },
                    ),
            )
            // Narrow-mode slide-over drawer
            .when(show_drawer, |el| {
                el.child(
                    div()
                        .absolute()
                        .inset_0()
                        .flex()
                        .flex_row()
                        .child(render_session_sidebar(&self.state, true, window, cx))
                        .child(
                            div()
                                .id("drawer-backdrop")
                                .flex_1()
                                .h_full()
                                .bg(palette.backdrop)
                                .on_click(move |_, _, cx| {
                                    st_backdrop.update(cx, |s, cx| {
                                        s.nav.drawer_open = false;
                                        cx.notify();
                                    });
                                }),
                        ),
                )
            })
            // Toast overlay
            .child(render_toasts(&self.state, window, cx))
    }
}
