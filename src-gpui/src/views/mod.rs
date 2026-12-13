pub mod artifact;
pub mod chat;
pub mod settings;
pub mod sidebar;

use gpui_kit::{Context, Entity, IntoElement, ParentElement, Styled, Window, div, px};

use crate::{
    state::{AppState, ToastTone},
    theme,
};

pub fn render_toasts(
    state: &Entity<AppState>,
    _window: &mut Window,
    cx: &mut Context<impl Sized>,
) -> impl IntoElement {
    let toasts = state.read(cx).toasts.clone();
    let palette = theme::palette(cx);

    let mut host = div()
        .absolute()
        .bottom(px(20.0))
        .right(px(20.0))
        .flex()
        .flex_col()
        .gap(px(8.0));

    for toast in toasts {
        let (bg, border, fg) = match toast.tone {
            ToastTone::Neutral => (
                palette.surface_raised,
                palette.line_strong,
                palette.text_primary,
            ),
            ToastTone::Success => (palette.success_tint, palette.success, palette.success_text),
            ToastTone::Danger => (palette.danger_tint, palette.danger, palette.danger_text),
        };
        host = host.child(
            div()
                .px(px(14.0))
                .py(px(10.0))
                .rounded(px(10.0))
                .bg(bg)
                .border_1()
                .border_color(border)
                .text_sm()
                .text_color(fg)
                .max_w(px(360.0))
                .child(toast.message),
        );
    }

    host
}
