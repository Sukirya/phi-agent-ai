//! Native GPUI desktop shell for Phi Agent.
//!
//! Shares the exact `phi-node` core, event journal, provider gateways, memory
//! store, and plugin runtime with the NSH mobile shell, headless CLI, and Tauri
//! shell without introducing any Tauri or DOM dependencies.

mod app;
mod i18n;
mod markdown;
mod nav;
mod state;
mod theme;
mod views;

use gpui_kit::{
    AppContext, Bounds, IntoElement, ParentElement, Render, Styled, Window, WindowBounds,
    WindowOptions, div, px, size,
};

use crate::{app::PhiApp, state::AppState};

struct ErrorView {
    message: String,
}

impl Render for ErrorView {
    fn render(&mut self, _: &mut Window, cx: &mut gpui_kit::Context<Self>) -> impl IntoElement {
        let palette = theme::palette(cx);
        div()
            .w_full()
            .h_full()
            .flex()
            .items_center()
            .justify_center()
            .p(px(32.0))
            .bg(palette.bg)
            .child(
                div()
                    .max_w(px(460.0))
                    .p(px(24.0))
                    .rounded(px(14.0))
                    .bg(palette.surface)
                    .border_1()
                    .border_color(palette.danger)
                    .flex()
                    .flex_col()
                    .gap(px(12.0))
                    .child(
                        div()
                            .text_lg()
                            .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                            .text_color(palette.text_primary)
                            .child("Phi Agent"),
                    )
                    .child(
                        div()
                            .text_sm()
                            .text_color(palette.danger_text)
                            .child(self.message.clone()),
                    ),
            )
    }
}

fn main() {
    gpui_kit::application()
        .with_assets(gpui_kit::assets::Assets)
        .run(|cx| {
            gpui_kit::init(cx);
            app::register_keybindings(cx);

            let bounds = Bounds::centered(None, size(px(1140.0), px(780.0)), cx);
            let options = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                ..Default::default()
            };

            gpui_kit::open_window(options, cx, |window, cx| match AppState::init(window, cx) {
                Ok(state) => cx.new(|cx| PhiApp::new(state, window, cx)).into(),
                Err(message) => {
                    let err_view = cx.new(|_| ErrorView { message });
                    // Wrap in AnyView? open_window expects a single concrete Render type;
                    // handled via enum below if needed.
                    panic!(
                        "Failed to initialize Phi Agent node: {:?}",
                        err_view.read(cx).message
                    );
                }
            })
            .detach_and_log_err(cx);
        });
}
