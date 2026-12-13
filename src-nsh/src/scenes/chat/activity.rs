//! Collapsible activity group rendering thinking steps and tool invocations
//! along a subtle vertical timeline, preserving open/closed state across list
//! recycling and refreshes.

use std::{collections::HashMap, rc::Rc};

use nsh_base::button;
use nsh_core::prelude::*;
use serde_json::Value;

use crate::{
    i18n::{self, thought_title},
    markdown,
    scenes::chat::rows::{ActivityItem, ToolResultInfo},
    state::AppState,
    theme,
    ui::controls::{PillTone, pill_badge},
};

fn tool_icon(name: &str) -> &'static str {
    match name {
        "Read" | "fs_read" => "file-text",
        "Glob" | "fs_list" => "folder",
        "Grep" | "fs_search" | "ToolSearch" => "file-search",
        "Write" | "Edit" | "fs_write" => "file-pen",
        "Bash" | "BashOutput" | "KillShell" | "shell_exec" => "terminal",
        "MemorySearch" | "MemoryWrite" | "memory_search" | "memory_write" => "database",
        "Agent" | "SendMessage" | "delegate" => "users",
        _ => "sparkles",
    }
}

fn tool_title(locale: usize, name: &str) -> String {
    match name {
        "Read" | "fs_read" => i18n::t(locale, "activity.readFile"),
        "Glob" => i18n::t(locale, "activity.findFiles"),
        "fs_list" => i18n::t(locale, "activity.listDirectory"),
        "Grep" | "fs_search" => i18n::t(locale, "activity.searchFiles"),
        "Write" | "fs_write" => i18n::t(locale, "activity.writeFile"),
        "Edit" => i18n::t(locale, "activity.editFile"),
        "Bash" | "shell_exec" => i18n::t(locale, "activity.runCommand"),
        "BashOutput" => i18n::t(locale, "activity.readCommandOutput"),
        "KillShell" => i18n::t(locale, "activity.stopCommand"),
        "ToolSearch" => i18n::t(locale, "activity.toolSearch"),
        "MemorySearch" | "memory_search" => i18n::t(locale, "activity.searchMemory"),
        "MemoryWrite" | "memory_write" => i18n::t(locale, "activity.writeMemory"),
        "Agent" | "SendMessage" | "delegate" => i18n::t(locale, "activity.delegate"),
        "ArtifactPublish" | "artifact_publish" => i18n::t(locale, "activity.publishFile"),
        other => i18n::t_args(locale, "activity.call", &[("name", other)]),
    }
}

fn tool_target(input: &Value) -> String {
    let Some(obj) = input.as_object() else {
        return String::new();
    };
    for key in [
        "file_path",
        "path",
        "command",
        "bash_id",
        "shell_id",
        "query",
        "pattern",
        "fact",
        "task",
        "prompt",
    ] {
        if let Some(val) = obj.get(key).and_then(Value::as_str) {
            let trimmed = val.trim();
            if !trimmed.is_empty() {
                return trimmed.to_owned();
            }
        }
    }
    String::new()
}

struct GroupSummary {
    title: String,
    live: bool,
    failed: usize,
}

fn summarize(
    locale: usize,
    items: &[ActivityItem],
    results: &HashMap<String, ToolResultInfo>,
    run_active: bool,
) -> GroupSummary {
    let mut thought_ms: u64 = 0;
    let mut has_thought = false;
    let mut running = false;
    let mut failed = 0usize;
    let mut live_title = String::new();
    let mut counts: Vec<(String, usize)> = Vec::new();

    let mut add_count = |label: String| {
        if let Some(entry) = counts.iter_mut().find(|(k, _)| *k == label) {
            entry.1 += 1;
        } else {
            counts.push((label, 1));
        }
    };

    for item in items {
        match item {
            ActivityItem::Thinking { duration_ms, .. } => {
                has_thought = true;
                thought_ms = thought_ms.saturating_add(*duration_ms);
            }
            ActivityItem::OrphanResult { is_error, .. } => {
                add_count(i18n::t(locale, "activity.toolResult"));
                if *is_error {
                    failed += 1;
                }
            }
            ActivityItem::Tool {
                tool_use_id, name, ..
            } => {
                let label = tool_title(locale, name);
                add_count(label.clone());
                match results.get(tool_use_id) {
                    Some(res) if res.is_error => failed += 1,
                    None if run_active => {
                        running = true;
                        live_title = label;
                    }
                    _ => {}
                }
            }
        }
    }

    if running {
        return GroupSummary {
            title: if live_title.is_empty() {
                i18n::t(locale, "activity.thinking")
            } else {
                live_title
            },
            live: true,
            failed,
        };
    }

    let mut parts: Vec<String> = Vec::new();
    if has_thought {
        parts.push(thought_title(locale, thought_ms));
    }
    for (label, count) in counts {
        if count > 1 {
            let n_str = count.to_string();
            parts.push(i18n::t_args(
                locale,
                "activity.count",
                &[("label", &label), ("n", &n_str)],
            ));
        } else {
            parts.push(label);
        }
    }

    GroupSummary {
        title: if parts.is_empty() {
            i18n::t(locale, "activity.toolCalls")
        } else {
            parts.join(" · ")
        },
        live: false,
        failed,
    }
}

pub fn activity_group_view(
    state: Rc<AppState>,
    group_key: String,
    items: Vec<ActivityItem>,
    results: HashMap<String, ToolResultInfo>,
    run_active: bool,
) -> View {
    let locale_idx = state.locale.get_untracked();
    let summary = summarize(locale_idx, &items, &results, run_active);
    let default_open = summary.live || summary.failed > 0;
    let disclosure = state.disclosure_open;
    let key_read = group_key.clone();
    let key_write = group_key.clone();

    let is_open = computed(move || {
        disclosure.with(|map| map.get(&key_read).copied().unwrap_or(default_open))
    });

    let toggle = move || {
        let next = !is_open.get_untracked();
        disclosure.update(|map| {
            map.insert(key_write.clone(), next);
        });
    };

    let mut header = button()
        .flex_row()
        .items_center()
        .gap_2()
        .py_1()
        .px_2()
        .rounded_lg()
        .self_start()
        .hover(|s| s.bg(theme::fill_hover()))
        .cursor_pointer()
        .on_press(toggle)
        .child(if summary.live {
            view()
                .w(px(8.0))
                .h(px(8.0))
                .rounded_full()
                .bg(theme::accent())
                .into_element()
        } else if summary.failed > 0 {
            theme::icon_colored("circle-alert", 14.0, theme::danger()).into_element()
        } else {
            theme::icon_colored("sparkles", 14.0, theme::text_muted()).into_element()
        })
        .child(
            text(summary.title)
                .text_size(px(13.0))
                .font_weight(FontWeight::MEDIUM)
                .text_color(if summary.failed > 0 {
                    theme::danger_text()
                } else {
                    theme::text_muted()
                }),
        );

    if summary.failed > 0 {
        let count_str = summary.failed.to_string();
        let failed_lbl = i18n::t_args(locale_idx, "activity.failedCount", &[("n", &count_str)]);
        header = header.child(pill_badge(failed_lbl, PillTone::Danger));
    }

    header = header.child(dynamic(move || {
        let chevron = if is_open.get() {
            "chevron-down"
        } else {
            "chevron-right"
        };
        Some(theme::icon_colored(chevron, 14.0, theme::text_muted()).into_element())
    }));

    let body_state = state.clone();
    view()
        .w_full()
        .flex_col()
        .gap_2()
        .child(header)
        .child(when(is_open, move || {
            let mut timeline = view()
                .ml(px(9.0))
                .pl_4()
                .border_l_1()
                .border_color(theme::line())
                .flex_col()
                .gap_3()
                .py_1();

            for item in &items {
                timeline = timeline.child(activity_step_view(
                    body_state.clone(),
                    item,
                    &results,
                    run_active,
                ));
            }
            timeline
        }))
}

fn activity_step_view(
    state: Rc<AppState>,
    item: &ActivityItem,
    results: &HashMap<String, ToolResultInfo>,
    run_active: bool,
) -> View {
    let locale_idx = state.locale.get_untracked();
    match item {
        ActivityItem::Thinking {
            text: thought,
            duration_ms,
            ..
        } => {
            let content = thought.clone();
            let heading = thought_title(locale_idx, *duration_ms);
            view()
                .flex_col()
                .gap_1()
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap_2()
                        .child(theme::icon_colored("brain", 14.0, theme::text_muted()))
                        .child(
                            text(heading)
                                .text_size(px(12.5))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(theme::text_muted()),
                        ),
                )
                .child(markdown::markdown_view(
                    move || content.clone(),
                    false,
                    13.0,
                    20.0,
                    theme::text_muted(),
                ))
        }
        ActivityItem::Tool {
            tool_use_id,
            name,
            input,
            ..
        } => {
            let title = tool_title(locale_idx, name);
            let target = tool_target(input);
            let result = results.get(tool_use_id).cloned();
            let is_err = result.as_ref().is_some_and(|r| r.is_error);
            let is_live = result.is_none() && run_active;
            let expanded = signal(is_err);

            let input_pretty =
                serde_json::to_string_pretty(input).unwrap_or_else(|_| input.to_string());
            let mut head = button()
                .w_full()
                .flex_row()
                .items_center()
                .gap_2()
                .py_1()
                .px_2()
                .rounded_md()
                .hover(|s| s.bg(theme::fill_hover()))
                .cursor_pointer()
                .on_press(move || expanded.set(!expanded.get_untracked()))
                .child(theme::icon_colored(
                    tool_icon(name),
                    14.0,
                    if is_err {
                        theme::danger()
                    } else if is_live {
                        theme::accent()
                    } else {
                        theme::text_secondary()
                    },
                ))
                .child(
                    text(title)
                        .text_size(px(13.0))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(if is_err {
                            theme::danger_text()
                        } else {
                            theme::text_primary()
                        })
                        .flex_shrink_0(),
                );

            if !target.is_empty() {
                head = head.child(
                    text(target)
                        .text_size(px(12.0))
                        .font_family("monospace")
                        .text_color(theme::text_muted())
                        .truncate()
                        .flex_1(),
                );
            } else {
                head = head.child(view().flex_1());
            }

            if is_live {
                head = head.child(pill_badge(
                    i18n::t(locale_idx, "activity.running"),
                    PillTone::Accent,
                ));
            } else if is_err {
                head = head.child(pill_badge(
                    i18n::t(locale_idx, "activity.error"),
                    PillTone::Danger,
                ));
            }

            let input_label = i18n::t(locale_idx, "activity.input");
            let output_label = i18n::t(locale_idx, "activity.output");
            let no_res_label = i18n::t(locale_idx, "common.noResultRecorded");
            view()
                .w_full()
                .flex_col()
                .gap_1()
                .child(head)
                .child(when(expanded, move || {
                    let out_text = result
                        .as_ref()
                        .map(|r| truncate_preview(&r.content, 4000))
                        .unwrap_or_else(|| no_res_label.clone());
                    let out_err = result.as_ref().is_some_and(|r| r.is_error);
                    view()
                        .ml_4()
                        .p_3()
                        .rounded_lg()
                        .bg(theme::fill())
                        .border_1()
                        .border_color(if out_err {
                            theme::danger().opacity(0.4)
                        } else {
                            theme::line()
                        })
                        .flex_col()
                        .gap_2()
                        .child(
                            text(input_label.clone())
                                .text_size(px(11.0))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(theme::text_muted()),
                        )
                        .child(
                            text(truncate_preview(&input_pretty, 2000))
                                .text_size(px(12.0))
                                .line_height(px(18.0))
                                .font_family("monospace")
                                .text_color(theme::text_secondary())
                                .select_text(),
                        )
                        .child(
                            text(output_label.clone())
                                .text_size(px(11.0))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(if out_err {
                                    theme::danger_text()
                                } else {
                                    theme::text_muted()
                                }),
                        )
                        .child(
                            text(out_text)
                                .text_size(px(12.0))
                                .line_height(px(18.0))
                                .font_family("monospace")
                                .text_color(if out_err {
                                    theme::danger_text()
                                } else {
                                    theme::text_secondary()
                                })
                                .select_text(),
                        )
                }))
        }
        ActivityItem::OrphanResult {
            content, is_error, ..
        } => view()
            .p_3()
            .rounded_lg()
            .bg(theme::fill())
            .border_1()
            .border_color(if *is_error {
                theme::danger().opacity(0.4)
            } else {
                theme::line()
            })
            .child(
                text(truncate_preview(content, 2000))
                    .text_size(px(12.0))
                    .font_family("monospace")
                    .text_color(if *is_error {
                        theme::danger_text()
                    } else {
                        theme::text_secondary()
                    })
                    .select_text(),
            ),
    }
}

fn truncate_preview(text: &str, max_chars: usize) -> String {
    if text.chars().count() <= max_chars {
        return text.to_owned();
    }
    let truncated: String = text.chars().take(max_chars).collect();
    format!("{truncated}\n…")
}
