//! Long-term memory settings: stats summary, BM25 search, quick-add form, and
//! stored fact management with confirmed full-chain forget.

use std::rc::Rc;

use nsh_base::alert_dialog;
use nsh_core::prelude::*;
use phi_contracts::memory::{
    ForgetSelector, MemoryAddOutcome, MemoryAddRequest, MemoryListFilter, MemoryQuery, MemoryStats,
};
use phi_domain::memory::{MemoryRecord, MemoryScope, MemoryState, SourceTrust};

use crate::{
    i18n::{self, format_age},
    state::{AppState, ToastTone},
    theme,
    ui::{
        controls::{
            PillTone, icon_button, pill_badge, primary_button, secondary_button, segmented_bar,
            text_field,
        },
        settings_rows::{empty_card, list_group, row_divider, settings_page_shell},
    },
};

const SEARCH_LIMIT: usize = 50;

pub fn memory_section_view(state: Rc<AppState>) -> View {
    let locale = state.locale;
    let wide = state.wide;

    let records: Signal<Vec<MemoryRecord>> = signal_with(Vec::new(), SignalEquals::Never);
    let stats: Signal<Option<MemoryStats>> = signal_with(None, SignalEquals::Never);
    let query = signal(String::new());
    let filtered = signal(false);
    let draft = signal(String::new());
    let scope = signal(MemoryScope::Project);
    let loading = signal(true);
    let busy = signal(false);

    let reload = {
        let st = state.clone();
        move || {
            let st = st.clone();
            let q = query.get_untracked().trim().to_owned();
            let is_filtered = filtered.get_untracked() && !q.is_empty();
            spawn(async move {
                busy.set(true);
                let node = st.node.clone();
                let res = tokio::task::spawn_blocking(move || {
                    let st_summary = node.memory_stats()?;
                    let list = if is_filtered {
                        node.memory_search(MemoryQuery {
                            text: q,
                            limit: SEARCH_LIMIT,
                            ..Default::default()
                        })?
                        .into_iter()
                        .map(|h| h.record)
                        .collect()
                    } else {
                        node.memory_list(MemoryListFilter {
                            limit: 200,
                            ..Default::default()
                        })?
                    };
                    Ok::<_, String>((list, st_summary))
                })
                .await;
                busy.set(false);
                loading.set(false);
                match res {
                    Ok(Ok((list, summary))) => {
                        records.set(list);
                        stats.set(Some(summary));
                    }
                    Ok(Err(err)) => st.notify_error(err),
                    Err(err) => st.notify_error(err.to_string()),
                }
            });
        }
    };
    reload();

    let body_state = state.clone();
    let reload_body = reload.clone();
    let body = view().w_full().flex_col().gap_5().child(dynamic(move || {
        let loc = locale.get();
        let st = body_state.clone();
        let mut col = view().w_full().flex_col().gap_5();

        // 1. Stats summary row
        if let Some(summary) = stats.get() {
            col = col.child(
                view()
                    .w_full()
                    .flex_row()
                    .gap_3()
                    .child(stat_tile(i18n::t(loc, "memory.total"), summary.total))
                    .child(stat_tile(i18n::t(loc, "memory.active"), summary.active))
                    .child(stat_tile(
                        i18n::t(loc, "memory.sourceExcerpts"),
                        summary.episodes,
                    )),
            );
        }

        // 2. Quick-add fact card
        let add_state = st.clone();
        let reload_after_add = reload_body.clone();
        let submit_add = move || {
            let text_val = draft.get_untracked().trim().to_owned();
            if text_val.is_empty() || busy.get_untracked() {
                return;
            }
            let chosen_scope = scope.get_untracked();
            let s = add_state.clone();
            let reload_fn = reload_after_add.clone();
            spawn(async move {
                busy.set(true);
                let node = s.node.clone();
                let res = tokio::task::spawn_blocking(move || {
                    node.memory_add(MemoryAddRequest::new(
                        text_val,
                        chosen_scope,
                        SourceTrust::User,
                    ))
                })
                .await;
                busy.set(false);
                match res {
                    Ok(Ok(MemoryAddOutcome::Admitted { .. })) => {
                        draft.set(String::new());
                        s.toast(s.t_untracked("memory.saved"), ToastTone::Success);
                        reload_fn();
                    }
                    Ok(Ok(MemoryAddOutcome::Duplicate { .. })) => {
                        draft.set(String::new());
                        s.toast(s.t_untracked("memory.duplicate"), ToastTone::Neutral);
                    }
                    Ok(Ok(MemoryAddOutcome::Rejected { message, .. })) => {
                        s.notify_error(message);
                    }
                    Ok(Err(err)) => s.notify_error(err),
                    Err(err) => s.notify_error(err.to_string()),
                }
            });
        };

        let add_card = view()
            .w_full()
            .p_4()
            .flex_col()
            .gap_3()
            .child(
                text_field(
                    move || draft.get(),
                    move || i18n::t(locale.get(), "memory.addPlaceholder"),
                    move |v: &str| draft.set(v.to_owned()),
                )
                .w_full(),
            )
            .child(
                view()
                    .w_full()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .gap_3()
                    .child(view().w(px(200.0)).child(segmented_bar(
                        vec![
                            (MemoryScope::Project, i18n::t(loc, "memory.scopeProject")),
                            (MemoryScope::User, i18n::t(loc, "memory.scopeUser")),
                        ],
                        move || scope.get(),
                        move |next| scope.set(next),
                    )))
                    .child(primary_button(i18n::t(loc, "common.add"), submit_add).disabled(busy)),
            );

        col = col.child(list_group(
            Some(i18n::t(loc, "memory.addTitle")),
            add_card,
            None,
        ));

        // 3. Search bar
        let reload_search = reload_body.clone();
        let reload_clear = reload_body.clone();
        let do_search = move || {
            let q = query.get_untracked().trim().to_owned();
            filtered.set(!q.is_empty());
            reload_search();
        };
        let do_search_submit = do_search.clone();
        let search_row = view()
            .w_full()
            .flex_row()
            .items_center()
            .gap_2()
            .child(
                text_field(
                    move || query.get(),
                    move || i18n::t(locale.get(), "memory.filterPlaceholder"),
                    move |v: &str| query.set(v.to_owned()),
                )
                .on_submit(move |_: &str| do_search_submit())
                .flex_1(),
            )
            .child(secondary_button(i18n::t(loc, "common.confirm"), do_search))
            .child(when(filtered, move || {
                let rc = reload_clear.clone();
                secondary_button(i18n::t(loc, "memory.clearFilter"), move || {
                    query.set(String::new());
                    filtered.set(false);
                    rc();
                })
            }));
        col = col.child(search_row);

        // 4. Stored facts list
        let items = records.get();
        let count_str = items.len().to_string();
        let list_title = i18n::t_args(loc, "memory.stored", &[("count", &count_str)]);

        if loading.get() {
            col = col.child(list_group(
                Some(list_title),
                empty_card(i18n::t(loc, "common.loading")),
                None,
            ));
        } else if items.is_empty() {
            let empty_msg = if filtered.get() {
                i18n::t(loc, "memory.noMatches")
            } else {
                i18n::t(loc, "memory.empty")
            };
            col = col.child(list_group(Some(list_title), empty_card(empty_msg), None));
        } else {
            let mut rows_col = view().w_full().flex_col();
            for (idx, rec) in items.into_iter().enumerate() {
                if idx > 0 {
                    rows_col = rows_col.child(row_divider());
                }
                let del_st = st.clone();
                let del_reload = reload_body.clone();
                let rec_id = rec.id.clone();
                let rec_fact = rec.fact.clone();
                let on_delete = move || {
                    let s = del_st.clone();
                    let rl = del_reload.clone();
                    let id = rec_id.clone();
                    let preview = rec_fact.clone();
                    spawn(async move {
                        let answer = alert_dialog()
                            .title(s.t_untracked("memory.deleteTitle"))
                            .description(preview)
                            .cancel("cancel", s.t_untracked("common.cancel"))
                            .destructive("delete", s.t_untracked("common.delete"))
                            .show()
                            .await;
                        if answer.ok().and_then(|r| r.action).as_deref() != Some("delete") {
                            return;
                        }
                        let node = s.node.clone();
                        let res = tokio::task::spawn_blocking(move || {
                            node.memory_forget(
                                ForgetSelector::ids(vec![id]),
                                "Deleted from settings",
                            )
                        })
                        .await;
                        match res {
                            Ok(Ok(report)) => {
                                let r_str = report.records.to_string();
                                let e_str = report.episodes.to_string();
                                s.toast(
                                    s.t_args_untracked(
                                        "memory.deleted",
                                        &[("records", &r_str), ("episodes", &e_str)],
                                    ),
                                    ToastTone::Success,
                                );
                                rl();
                            }
                            Ok(Err(err)) => s.notify_error(err),
                            Err(err) => s.notify_error(err.to_string()),
                        }
                    });
                };

                let mut badges = view()
                    .flex_row()
                    .flex_wrap()
                    .items_center()
                    .gap_2()
                    .child(pill_badge(scope_label(loc, rec.scope), PillTone::Accent))
                    .child(pill_badge(
                        trust_label(loc, rec.source_trust),
                        PillTone::Neutral,
                    ));
                if rec.state != MemoryState::Active {
                    badges =
                        badges.child(pill_badge(state_label(loc, rec.state), PillTone::Warning));
                }
                if rec.redacted {
                    badges = badges.child(pill_badge(
                        i18n::t(loc, "memory.redacted"),
                        PillTone::Warning,
                    ));
                }
                badges = badges.child(
                    text(format_age(loc, &rec.recorded_at))
                        .text_size(px(11.5))
                        .text_color(theme::text_muted()),
                );

                rows_col = rows_col.child(
                    view()
                        .w_full()
                        .px_4()
                        .py_3()
                        .flex_row()
                        .items_start()
                        .gap_3()
                        .child(
                            view()
                                .flex_col()
                                .gap_2()
                                .flex_1()
                                .min_w_0()
                                .child(
                                    text(rec.fact)
                                        .text_size(px(13.5))
                                        .line_height(px(20.0))
                                        .text_color(theme::text_primary())
                                        .select_text(),
                                )
                                .child(badges),
                        )
                        .child(icon_button(
                            "trash",
                            15.0,
                            move || i18n::t(locale.get(), "memory.delete"),
                            on_delete,
                        )),
                );
            }
            col = col.child(list_group(Some(list_title), rows_col, None));
        }

        Some(col.into_element())
    }));

    let back_lbl =
        (!wide.get_untracked()).then(|| i18n::t(locale.get_untracked(), "settings.title"));
    settings_page_shell(
        state,
        move || i18n::t(locale.get(), "memory.title"),
        Some(i18n::t(locale.get_untracked(), "memory.description")),
        back_lbl,
        None,
        body,
    )
}

fn stat_tile(label: String, value: u64) -> View {
    view()
        .flex_1()
        .p_3()
        .rounded_xl()
        .bg(theme::surface())
        .border_1()
        .border_color(theme::line())
        .flex_col()
        .gap_1()
        .child(
            text(label)
                .text_size(px(12.0))
                .text_color(theme::text_muted()),
        )
        .child(
            text(value.to_string())
                .text_size(px(20.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme::text_primary()),
        )
}

fn scope_label(loc: usize, scope: MemoryScope) -> String {
    match scope {
        MemoryScope::User => i18n::t(loc, "memory.scopeUser"),
        MemoryScope::Project => i18n::t(loc, "memory.scopeProject"),
        MemoryScope::Agent => i18n::t(loc, "memory.scope.agent"),
        MemoryScope::Run => i18n::t(loc, "memory.scope.run"),
    }
}

fn trust_label(loc: usize, trust: SourceTrust) -> String {
    match trust {
        SourceTrust::User => i18n::t(loc, "memory.scopeUser"),
        SourceTrust::System => i18n::t(loc, "memory.trustSystem"),
        SourceTrust::Tool => i18n::t(loc, "memory.trustTool"),
        SourceTrust::Model => i18n::t(loc, "common.model"),
        SourceTrust::External => i18n::t(loc, "memory.trustExternal"),
    }
}

fn state_label(loc: usize, state: MemoryState) -> String {
    match state {
        MemoryState::Invalidated => i18n::t(loc, "memory.stateInvalidated"),
        MemoryState::Superseded => i18n::t(loc, "memory.stateSuperseded"),
        MemoryState::Active => i18n::t(loc, "memory.active"),
    }
}
