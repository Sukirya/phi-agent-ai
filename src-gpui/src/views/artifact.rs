//! Artifact split-pane viewer for code, markdown, and text outputs.

use gpui_kit::{
    Context, Entity, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement,
    Styled, Window,
    component::{IconName, button::*, text::TextView},
    div, px,
};
use phi_contracts::artifacts::ArtifactSummary;

use crate::{i18n, markdown, state::AppState, theme};

pub fn render_artifact_panel(
    state: &Entity<AppState>,
    summary: &ArtifactSummary,
    _window: &mut Window,
    cx: &mut Context<impl Sized>,
) -> impl IntoElement {
    let palette = theme::palette(cx);
    let (locale, content) = {
        let s = state.read(cx);
        let text = s
            .node
            .artifact_absolute_path(&summary.workspace_path)
            .ok()
            .and_then(|p| std::fs::read_to_string(p).ok())
            .unwrap_or_else(|| summary.workspace_path.clone());
        (s.locale, text)
    };

    let st_close = state.clone();
    let title = summary
        .title
        .clone()
        .unwrap_or_else(|| summary.workspace_path.clone());
    let kind_label = i18n::artifact_kind_label(locale, &summary.kind);

    let body = if summary.workspace_path.ends_with(".md")
        || summary.workspace_path.ends_with(".markdown")
    {
        let normalized = markdown::normalize_markdown(&content).into_owned();
        div().flex_1().p(px(16.0)).child(TextView::markdown(
            ("artifact-md", summary.id.clone()),
            normalized,
        ))
    } else {
        div()
            .flex_1()
            .p(px(16.0))
            .font_family("monospace")
            .text_xs()
            .text_color(palette.text_primary)
            .child(content)
    };

    div()
        .w(px(440.0))
        .h_full()
        .flex()
        .flex_col()
        .bg(palette.surface)
        .border_l_1()
        .border_color(palette.line)
        .child(
            div()
                .h(px(48.0))
                .px(px(14.0))
                .flex()
                .items_center()
                .justify_between()
                .border_b_1()
                .border_color(palette.line)
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .overflow_hidden()
                        .child(
                            div()
                                .text_sm()
                                .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                .text_color(palette.text_primary)
                                .truncate()
                                .child(title),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(palette.text_muted)
                                .child(kind_label),
                        ),
                )
                .child(
                    Button::new("artifact-close")
                        .ghost()
                        .xsmall()
                        .icon(IconName::Close)
                        .on_click(move |_, _, cx| {
                            st_close.update(cx, |s, cx| {
                                s.nav.close_artifact();
                                cx.notify();
                            });
                        }),
                ),
        )
        .child(
            div()
                .id("artifact-scroll")
                .flex_1()
                .overflow_y_scroll()
                .child(body),
        )
}
