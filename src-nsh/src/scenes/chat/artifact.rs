//! Artifact card (inline in the transcript) and artifact preview panel (right
//! side pane in split mode, pushed full-screen view in stack mode).

use std::rc::Rc;

use nsh_base::button;
use nsh_core::prelude::*;
use phi_contracts::artifacts::{ArtifactKind, ArtifactPreview, ArtifactSummary};
use serde_json::Value;

use crate::{
    i18n::{self, artifact_kind_label, format_file_size},
    markdown,
    scenes::chat::rows::ToolResultInfo,
    state::AppState,
    theme,
    ui::controls::{icon_button, secondary_button},
};

fn parse_artifact_summary(content: &str) -> Option<ArtifactSummary> {
    serde_json::from_str::<ArtifactSummary>(content).ok()
}

fn artifact_icon(kind: ArtifactKind) -> &'static str {
    match kind {
        ArtifactKind::Markdown | ArtifactKind::Text => "file-text",
        ArtifactKind::Html => "globe",
        ArtifactKind::Other => "file",
    }
}

/// Inline transcript card for an `ArtifactPublish` tool call.
pub fn artifact_card_view(
    state: Rc<AppState>,
    input: Value,
    result: Option<ToolResultInfo>,
    run_active: bool,
) -> View {
    let locale = state.locale;
    let fallback_title = input
        .get("title")
        .or_else(|| input.get("path"))
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_owned();

    let Some(res) = result else {
        return view()
            .w_full()
            .p_3()
            .rounded_xl()
            .bg(theme::surface())
            .border_1()
            .border_color(theme::line())
            .flex_row()
            .items_center()
            .gap_3()
            .child(
                view()
                    .w(px(38.0))
                    .h(px(38.0))
                    .rounded_lg()
                    .bg(theme::fill())
                    .items_center()
                    .justify_center()
                    .child(theme::icon_colored("file-text", 18.0, theme::text_muted())),
            )
            .child(
                view()
                    .flex_col()
                    .gap(px(2.0))
                    .flex_1()
                    .min_w_0()
                    .child(
                        text(if fallback_title.is_empty() {
                            i18n::t(locale.get_untracked(), "artifact.label")
                        } else {
                            fallback_title
                        })
                        .text_size(px(14.0))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(theme::text_primary())
                        .truncate(),
                    )
                    .child(
                        text(move || {
                            let loc = locale.get();
                            if run_active {
                                i18n::t(loc, "artifact.publishing")
                            } else {
                                i18n::t(loc, "artifact.publishFailed")
                            }
                        })
                        .text_size(px(12.0))
                        .text_color(theme::text_muted()),
                    ),
            );
    };

    if res.is_error {
        return view()
            .w_full()
            .p_3()
            .rounded_xl()
            .bg(theme::danger_tint())
            .border_1()
            .border_color(theme::danger().opacity(0.4))
            .flex_row()
            .items_center()
            .gap_3()
            .child(theme::icon_colored("circle-alert", 18.0, theme::danger()))
            .child(
                view()
                    .flex_col()
                    .gap(px(2.0))
                    .flex_1()
                    .min_w_0()
                    .child(
                        text(move || i18n::t(locale.get(), "artifact.publishFailed"))
                            .text_size(px(13.5))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(theme::danger_text()),
                    )
                    .child(
                        text(res.content)
                            .text_size(px(12.0))
                            .text_color(theme::danger_text()),
                    ),
            );
    }

    let Some(summary) = parse_artifact_summary(&res.content) else {
        return view()
            .w_full()
            .p_3()
            .rounded_xl()
            .bg(theme::surface())
            .border_1()
            .border_color(theme::line())
            .child(
                text(move || i18n::t(locale.get(), "artifact.unreadable"))
                    .text_size(px(13.0))
                    .text_color(theme::text_muted()),
            );
    };

    let open_state = state.clone();
    let open_summary = summary.clone();
    let on_open = move || {
        if open_summary.kind.is_previewable() {
            open_state.nav.open_artifact(open_summary.clone());
        } else {
            open_state.reveal_artifact_in_folder(open_summary.path.clone());
        }
    };

    let meta_kind = summary.kind;
    let meta_bytes = summary.bytes;
    let previewable = summary.kind.is_previewable();

    view()
        .w_full()
        .p_3()
        .rounded_xl()
        .bg(theme::surface())
        .border_1()
        .border_color(theme::line_strong())
        .flex_row()
        .items_center()
        .gap_3()
        .child(
            view()
                .w(px(40.0))
                .h(px(40.0))
                .rounded_lg()
                .bg(theme::accent_tint())
                .items_center()
                .justify_center()
                .flex_shrink_0()
                .child(theme::icon_colored(
                    artifact_icon(summary.kind),
                    19.0,
                    theme::accent_text(),
                )),
        )
        .child(
            view()
                .flex_col()
                .gap(px(2.0))
                .flex_1()
                .min_w_0()
                .child(
                    text(summary.title.clone())
                        .text_size(px(14.0))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(theme::text_primary())
                        .truncate(),
                )
                .child(
                    text(move || {
                        format!(
                            "{} · {}",
                            artifact_kind_label(locale.get(), meta_kind),
                            format_file_size(meta_bytes)
                        )
                    })
                    .text_size(px(12.0))
                    .text_color(theme::text_muted()),
                ),
        )
        .child(secondary_button(
            move || {
                if previewable {
                    i18n::t(locale.get(), "common.open")
                } else {
                    i18n::t(locale.get(), "artifact.revealInFolder")
                }
            },
            on_open,
        ))
}

#[derive(Clone)]
enum PreviewState {
    Loading,
    Loaded(ArtifactPreview),
    Failed(String),
}

/// Side-panel / pushed-page viewer for a workspace artifact.
pub fn artifact_panel_view(state: Rc<AppState>, artifact: ArtifactSummary) -> View {
    let locale = state.locale;
    let wide = state.wide;
    let preview: Signal<PreviewState> = signal_with(PreviewState::Loading, SignalEquals::Never);

    let load = {
        let node = state.node.clone();
        let path = artifact.path.clone();
        move || {
            preview.set(PreviewState::Loading);
            let node = node.clone();
            let path = path.clone();
            spawn(async move {
                let res = tokio::task::spawn_blocking(move || node.artifact_read(&path)).await;
                match res {
                    Ok(Ok(data)) => preview.set(PreviewState::Loaded(data)),
                    Ok(Err(err)) => preview.set(PreviewState::Failed(err)),
                    Err(err) => preview.set(PreviewState::Failed(err.to_string())),
                }
            });
        }
    };
    load();

    let back_state = state.clone();
    let close_state = state.clone();
    let copy_state = state.clone();
    let reveal_state = state.clone();
    let reveal_path_str = artifact.path.clone();
    let meta_name = artifact.name.clone();
    let meta_kind = artifact.kind;
    let meta_bytes = artifact.bytes;

    let mut bar = view()
        .w_full()
        .h(px(52.0))
        .px_4()
        .flex_row()
        .items_center()
        .gap_3()
        .border_b_1()
        .border_color(theme::line())
        .bg(theme::surface());

    bar = bar.child(when(
        move || !wide.get(),
        move || {
            let st = back_state.clone();
            button()
                .flex_row()
                .items_center()
                .gap_1()
                .px_2()
                .py_1()
                .rounded_md()
                .hover(|s| s.bg(theme::fill_hover()))
                .cursor_pointer()
                .on_press(move || {
                    st.nav.back(wide.get_untracked());
                })
                .child(theme::icon_colored(
                    "chevron-left",
                    16.0,
                    theme::accent_text(),
                ))
                .child(
                    text(move || i18n::t(locale.get(), "common.chat"))
                        .text_size(px(13.0))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(theme::accent_text()),
                )
        },
    ));

    bar = bar.child(
        view()
            .flex_col()
            .gap(px(1.0))
            .flex_1()
            .min_w_0()
            .child(
                text(artifact.title.clone())
                    .text_size(px(14.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(theme::text_primary())
                    .truncate(),
            )
            .child(
                text(move || {
                    format!(
                        "{meta_name} · {} · {}",
                        artifact_kind_label(locale.get(), meta_kind),
                        format_file_size(meta_bytes)
                    )
                })
                .text_size(px(11.5))
                .font_family("monospace")
                .text_color(theme::text_muted())
                .truncate(),
            ),
    );

    let mut actions = view().flex_row().items_center().gap_1();
    actions = actions.child(icon_button(
        "copy",
        16.0,
        move || i18n::t(locale.get(), "common.copyContent"),
        move || {
            if let PreviewState::Loaded(data) = preview.get_untracked() {
                copy_state.copy_text_with_toast(data.content, "artifact.copied");
            }
        },
    ));
    if os().is_desktop() {
        actions = actions.child(icon_button(
            "folder-open",
            16.0,
            move || i18n::t(locale.get(), "artifact.revealInFolder"),
            move || reveal_state.reveal_artifact_in_folder(reveal_path_str.clone()),
        ));
    }
    actions = actions.child(when(wide, move || {
        let st = close_state.clone();
        icon_button(
            "x",
            16.0,
            move || i18n::t(locale.get(), "artifact.close"),
            move || st.nav.close_artifact(),
        )
    }));
    bar = bar.child(actions);

    let retry_load = load;
    let body_state = state.clone();
    let body_path = artifact.path.clone();
    let body = scroll()
        .flex_1()
        .w_full()
        .child(view().w_full().p_5().child(dynamic(move || {
            match preview.get() {
                PreviewState::Loading => Some(
                    view()
                        .py_8()
                        .items_center()
                        .child(
                            text(move || i18n::t(locale.get(), "common.loading"))
                                .text_size(px(13.5))
                                .text_color(theme::text_muted()),
                        )
                        .into_element(),
                ),
                PreviewState::Failed(err) => {
                    let retry = retry_load.clone();
                    Some(
                        view()
                            .p_4()
                            .rounded_xl()
                            .bg(theme::danger_tint())
                            .border_1()
                            .border_color(theme::danger().opacity(0.4))
                            .flex_col()
                            .gap_3()
                            .child(
                                text(err)
                                    .text_size(px(13.0))
                                    .text_color(theme::danger_text()),
                            )
                            .child(view().self_start().child(secondary_button(
                                move || i18n::t(locale.get(), "common.retry"),
                                move || retry(),
                            )))
                            .into_element(),
                    )
                }
                PreviewState::Loaded(data) => {
                    let mut col = view().w_full().flex_col().gap_3();
                    if data.truncated {
                        let st = body_state.clone();
                        let p = body_path.clone();
                        col = col.child(
                            view()
                                .p_3()
                                .rounded_lg()
                                .bg(theme::warning_tint())
                                .border_1()
                                .border_color(theme::warning().opacity(0.4))
                                .flex_row()
                                .items_center()
                                .justify_between()
                                .gap_3()
                                .child(
                                    text(move || i18n::t(locale.get(), "artifact.truncated"))
                                        .text_size(px(12.5))
                                        .text_color(theme::warning_text())
                                        .flex_1(),
                                )
                                .child(when(
                                    || os().is_desktop(),
                                    move || {
                                        let st = st.clone();
                                        let p = p.clone();
                                        secondary_button(
                                            move || i18n::t(locale.get(), "common.openFolder"),
                                            move || st.reveal_artifact_in_folder(p.clone()),
                                        )
                                    },
                                )),
                        );
                    }

                    let content = data.content;
                    match data.kind {
                        ArtifactKind::Markdown => {
                            col = col.child(markdown::prose_view(move || content.clone(), false));
                        }
                        ArtifactKind::Html | ArtifactKind::Text | ArtifactKind::Other => {
                            col = col.child(
                                view()
                                    .w_full()
                                    .p_4()
                                    .rounded_xl()
                                    .bg(theme::fill())
                                    .border_1()
                                    .border_color(theme::line())
                                    .child(
                                        text(content)
                                            .text_size(px(12.5))
                                            .line_height(px(19.0))
                                            .font_family("monospace")
                                            .text_color(theme::text_primary())
                                            .select_text(),
                                    ),
                            );
                        }
                    }
                    Some(col.into_element())
                }
            }
        })));

    view()
        .w_full()
        .h_full()
        .flex_col()
        .bg(theme::bg())
        .child(bar)
        .child(body)
}
