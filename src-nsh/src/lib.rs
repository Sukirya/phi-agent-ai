//! Native Shell (NSH) UI for Phi Agent.
//!
//! Shares the exact `phi-node` core, event journal, provider gateways, memory
//! store, and plugin runtime with the headless and Tauri shells without
//! introducing any Tauri or DOM dependencies.

pub mod frames;
pub mod i18n;
pub mod markdown;
pub mod nav;
pub mod scenes;
pub mod state;
pub mod theme;
pub mod ui;

use nsh_core::{element::desktop::window as app_window, prelude::*};

use crate::{frames::app_shell, state::AppState, ui::toast_host};

#[component]
pub fn App() -> impl IntoElement {
    match AppState::init() {
        Ok(state) => {
            provide_context(state.clone());
            install_shortcuts(&state);

            let body = view()
                .relative()
                .w_full()
                .h_full()
                .bg(theme::bg())
                .child(app_shell(state.clone()))
                .child(toast_host(state));

            app_window()
                .id("main")
                .title("Phi Agent")
                .default_size(size(px(1140.0), px(780.0)))
                .content(move || body.clone())
        }
        Err(error) => {
            let message = error;
            let fallback = view()
                .w_full()
                .h_full()
                .items_center()
                .justify_center()
                .p_8()
                .bg(theme::bg())
                .child(
                    view()
                        .max_w(px(460.0))
                        .p_6()
                        .rounded_2xl()
                        .bg(theme::surface())
                        .border_1()
                        .border_color(theme::danger())
                        .flex_col()
                        .gap_3()
                        .child(
                            text("Phi Agent")
                                .text_size(px(18.0))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(theme::text_primary()),
                        )
                        .child(
                            text(message)
                                .text_size(px(13.5))
                                .line_height(px(20.0))
                                .text_color(theme::danger_text())
                                .select_text(),
                        ),
                );

            app_window()
                .id("main")
                .title("Phi Agent")
                .default_size(size(px(640.0), px(400.0)))
                .content(move || fallback.clone())
        }
    }
}

fn install_shortcuts(state: &std::rc::Rc<AppState>) {
    let nav_esc = state.nav;
    let wide_esc = state.wide;
    on_key("escape", move |_| {
        let _ = nav_esc.back(wide_esc.get_untracked());
    });

    let nav_back = state.nav;
    let wide_back = state.wide;
    on_back_press(move || nav_back.back(wide_back.get_untracked()));

    let st_new = state.clone();
    on_key("mod+n", move |_| {
        st_new.create_session();
    });

    let nav_settings = state.nav;
    let wide_settings = state.wide;
    on_key("mod+,", move |_| {
        if nav_settings.in_settings() {
            nav_settings.close_settings();
        } else {
            nav_settings.open_settings(wide_settings.get_untracked());
        }
    });

    let nav_sidebar = state.nav;
    let wide_sidebar = state.wide;
    on_key("mod+b", move |_| {
        if wide_sidebar.get_untracked() {
            nav_sidebar
                .sidebar_collapsed
                .set(!nav_sidebar.sidebar_collapsed.get_untracked());
        } else {
            nav_sidebar
                .drawer_open
                .set(!nav_sidebar.drawer_open.get_untracked());
        }
    });
}
