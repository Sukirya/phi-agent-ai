//! Session sidebar / drawer shared by `SplitFrame` and `StackFrame`.
//!
//! Displays time-bucketed sessions (`Today`, `Yesterday`, `7 days`, `30 days`,
//! `Older`), real search filtering, live run/approval/error status indicators,
//! inline rename, confirmed delete, New chat button, and Settings entry.

use std::rc::Rc;

use nsh_base::{button, input};
use nsh_core::prelude::*;
use phi_domain::view::{RunState, SessionSummary};

use crate::{
    i18n::{self, SessionBucket, session_bucket},
    state::{AlwaysChanged, AppState},
    theme,
    ui::controls::icon_button,
};

#[derive(Clone)]
enum ListRow {
    Header(SessionBucket),
    Session(SessionSummary),
}

pub fn session_sidebar_view(state: Rc<AppState>, is_drawer: bool) -> View {
    let locale = state.locale;
    let boot = state.bootstrap;
    let search = state.search_query;
    let current_id = state.session_id;
    let wide = state.wide;
    let renaming_id: Signal<Option<String>> = signal(None);
    let rename_draft = signal(String::new());

    let rows = computed(move || {
        let query = search.get().trim().to_ascii_lowercase();
        let loc = locale.get();
        let untitled = i18n::t(loc, "sessions.untitled").to_ascii_lowercase();
        let sessions = boot.with(|b| b.sessions.clone());

        let mut buckets: [Vec<SessionSummary>; 5] = Default::default();
        for s in sessions {
            if !query.is_empty() {
                let hay = if s.title.trim().is_empty() {
                    untitled.clone()
                } else {
                    s.title.to_ascii_lowercase()
                };
                if !hay.contains(&query) {
                    continue;
                }
            }
            let idx = match session_bucket(&s.updated_at) {
                SessionBucket::Today => 0,
                SessionBucket::Yesterday => 1,
                SessionBucket::Previous7 => 2,
                SessionBucket::Previous30 => 3,
                SessionBucket::Older => 4,
            };
            buckets[idx].push(s);
        }

        let mut flat = Vec::new();
        for (idx, bucket) in SessionBucket::ORDER.into_iter().enumerate() {
            if buckets[idx].is_empty() {
                continue;
            }
            flat.push(ListRow::Header(bucket));
            for item in buckets[idx].drain(..) {
                flat.push(ListRow::Session(item));
            }
        }
        AlwaysChanged(flat)
    });

    // Header row: brand mark + Phi + close/collapse button.
    let collapse_state = state.clone();
    let header = view()
        .h(px(52.0))
        .px_3()
        .flex_row()
        .items_center()
        .gap_2()
        .child(
            view()
                .w(px(26.0))
                .h(px(26.0))
                .rounded_lg()
                .bg(theme::accent())
                .items_center()
                .justify_center()
                .child(theme::icon_colored(
                    "phi",
                    15.0,
                    AdaptiveColor::rgb(0xFFFFFF, 0xFFFFFF),
                )),
        )
        .child(
            text("Phi")
                .text_size(px(15.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme::text_primary())
                .flex_1(),
        )
        .child(icon_button(
            if is_drawer { "x" } else { "panel-left-close" },
            16.0,
            move || {
                let loc = locale.get();
                i18n::t(
                    loc,
                    if is_drawer {
                        "sessions.closeDrawer"
                    } else {
                        "sessions.hideSidebar"
                    },
                )
            },
            move || {
                if is_drawer {
                    collapse_state.nav.drawer_open.set(false);
                } else {
                    collapse_state.nav.sidebar_collapsed.set(true);
                }
            },
        ));

    // New chat button.
    let create_state = state.clone();
    let creating = state.creating_session;
    let mod_hint = if apple_keys() { "⌘N" } else { "Ctrl+N" };
    let new_chat_btn = view().px_3().pb_2().child(
        button()
            .w_full()
            .h(px(36.0))
            .px_3()
            .rounded_lg()
            .bg(theme::surface())
            .border_1()
            .border_color(theme::line())
            .hover(|s| s.bg(theme::fill_hover()))
            .active(|s| s.bg(theme::fill_press()))
            .cursor_pointer()
            .transition_colors()
            .disabled(creating)
            .flex_row()
            .items_center()
            .gap_2()
            .on_press(move || create_state.create_session())
            .child(theme::icon_colored(
                "square-pen",
                15.0,
                theme::text_secondary(),
            ))
            .child(
                text(move || i18n::t(locale.get(), "sessions.new"))
                    .text_size(px(13.5))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(theme::text_primary())
                    .flex_1(),
            )
            .child(when(
                move || !is_drawer && os().is_desktop(),
                move || {
                    text(mod_hint)
                        .text_size(px(11.0))
                        .font_family("monospace")
                        .text_color(theme::text_muted())
                },
            )),
    );

    // Search capsule.
    let search_bar = view().px_3().pb_2().child(
        view()
            .w_full()
            .h(px(34.0))
            .px_3()
            .rounded_full()
            .bg(theme::fill())
            .flex_row()
            .items_center()
            .gap_2()
            .child(theme::icon_colored("search", 14.0, theme::text_muted()))
            .child(
                input()
                    .flex_1()
                    .value(move || search.get())
                    .on_change(move |v: &str| search.set(v.to_owned()))
                    .placeholder(move || i18n::t(locale.get(), "sessions.searchPlaceholder"))
                    .text_size(px(13.0))
                    .text_color(theme::text_primary()),
            )
            .child(when(
                move || !search.get().is_empty(),
                move || {
                    button()
                        .p(px(2.0))
                        .rounded_full()
                        .hover(|s| s.bg(theme::fill_hover()))
                        .cursor_pointer()
                        .on_press(move || search.set(String::new()))
                        .child(theme::icon_colored("x", 13.0, theme::text_muted()))
                },
            )),
    );

    // Virtualized session list.
    let list_state = state.clone();
    let sessions_list = list(
        move || rows.with(|r| r.0.len()),
        move |pos: Position| {
            let st = list_state.clone();
            let row_memo = computed(move || {
                AlwaysChanged(rows.with(|items| items.0.get(pos.index()).cloned()))
            });
            view()
                .w_full()
                .px_2()
                .child(dynamic(move || match row_memo.get().0? {
                    ListRow::Header(bucket) => Some(
                        text(move || i18n::t(locale.get(), bucket.label_key()))
                            .text_size(px(11.5))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(theme::text_muted())
                            .px_2()
                            .pt_3()
                            .pb_1()
                            .into_element(),
                    ),
                    ListRow::Session(session) => Some(
                        session_row_view(
                            st.clone(),
                            session,
                            current_id,
                            renaming_id,
                            rename_draft,
                        )
                        .into_element(),
                    ),
                }))
        },
    )
    .keys(move || {
        rows.with(|items| {
            items
                .0
                .iter()
                .map(|r| match r {
                    ListRow::Header(b) => format!("hdr:{}", b.label_key()),
                    ListRow::Session(s) => format!("sess:{}", s.id),
                })
                .collect::<Vec<String>>()
        })
    })
    .estimated_item_size(px(36.0))
    .content_padding_bottom(px(12.0));

    let list_area = view()
        .flex_1()
        .min_h_0()
        .w_full()
        .flex_col()
        .child(when(
            move || rows.with(|r| r.0.is_empty()),
            move || {
                view().px_4().py_8().items_center().child(
                    text(move || {
                        let loc = locale.get();
                        if search.get().trim().is_empty() {
                            i18n::t(loc, "sessions.empty")
                        } else {
                            i18n::t(loc, "sessions.noMatches")
                        }
                    })
                    .text_size(px(13.0))
                    .text_color(theme::text_muted()),
                )
            },
        ))
        .child(when(
            move || !rows.with(|r| r.0.is_empty()),
            move || sessions_list.clone().flex_1().w_full(),
        ));

    // Footer: Settings button.
    let settings_state = state.clone();
    let footer = view().p_2().border_t_1().border_color(theme::line()).child(
        button()
            .w_full()
            .h(px(38.0))
            .px_3()
            .rounded_lg()
            .flex_row()
            .items_center()
            .gap_2()
            .hover(|s| s.bg(theme::fill_hover()))
            .active(|s| s.bg(theme::fill_press()))
            .cursor_pointer()
            .transition_colors()
            .on_press(move || {
                settings_state.nav.open_settings(wide.get_untracked());
            })
            .child(theme::icon_colored(
                "settings",
                16.0,
                theme::text_secondary(),
            ))
            .child(
                text(move || i18n::t(locale.get(), "settings.title"))
                    .text_size(px(13.5))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(theme::text_primary())
                    .flex_1(),
            ),
    );

    view()
        .w(px(if is_drawer {
            300.0
        } else {
            theme::SIDEBAR_WIDTH
        }))
        .h_full()
        .flex_col()
        .bg(theme::bg_sidebar())
        .border_r_1()
        .border_color(theme::line())
        .child(header)
        .child(new_chat_btn)
        .child(search_bar)
        .child(list_area)
        .child(footer)
}

fn session_row_view(
    state: Rc<AppState>,
    session: SessionSummary,
    current_id: Signal<String>,
    renaming_id: Signal<Option<String>>,
    rename_draft: Signal<String>,
) -> View {
    let locale = state.locale;
    let sid = session.id.clone();
    let sid_sel = sid.clone();
    let sid_ren = sid.clone();
    let sid_commit = sid.clone();
    let sid_start_ren = sid.clone();

    let is_selected = computed(move || current_id.get() == sid_sel);
    let is_renaming = computed(move || renaming_id.get().as_deref() == Some(sid_ren.as_str()));

    let commit_state = state.clone();
    let commit_rename = move || {
        let next = rename_draft.get_untracked();
        renaming_id.set(None);
        if !next.trim().is_empty() {
            commit_state.rename_session(sid_commit.clone(), next);
        }
    };

    let select_state = state.clone();
    let delete_state = state.clone();
    let delete_session = session.clone();
    let initial_title = session.title.clone();
    let display_title = session.title.clone();
    let last_state = session.last_run_state;

    view().w_full().py(px(1.0)).child(dynamic(move || {
        if is_renaming.get() {
            let commit_submit = commit_rename.clone();
            let commit_btn = commit_rename.clone();
            return Some(
                view()
                    .w_full()
                    .h(px(36.0))
                    .px_2()
                    .rounded_lg()
                    .bg(theme::surface())
                    .border_1()
                    .border_color(theme::accent())
                    .flex_row()
                    .items_center()
                    .gap_1()
                    .child(
                        input()
                            .flex_1()
                            .auto_focus(true)
                            .select_text_on_focus(true)
                            .value(move || rename_draft.get())
                            .on_change(move |v: &str| rename_draft.set(v.to_owned()))
                            .on_submit(move |_: &str| commit_submit())
                            .text_size(px(13.0))
                            .text_color(theme::text_primary()),
                    )
                    .child(
                        button()
                            .p_1()
                            .rounded_md()
                            .hover(|s| s.bg(theme::fill_hover()))
                            .cursor_pointer()
                            .on_press(move || commit_btn())
                            .child(theme::icon_colored("check", 14.0, theme::accent())),
                    )
                    .child(
                        button()
                            .p_1()
                            .rounded_md()
                            .hover(|s| s.bg(theme::fill_hover()))
                            .cursor_pointer()
                            .on_press(move || renaming_id.set(None))
                            .child(theme::icon_colored("x", 14.0, theme::text_muted())),
                    )
                    .into_element(),
            );
        }

        let st_sel = select_state.clone();
        let id_click = sid.clone();
        let st_del = delete_state.clone();
        let sess_del = delete_session.clone();
        let id_ren_click = sid_start_ren.clone();
        let title_for_ren = initial_title.clone();
        let title_text = display_title.clone();

        let status_dot = match last_state {
            Some(RunState::Running | RunState::Scheduled) => Some(theme::accent()),
            Some(RunState::WaitingApproval) => Some(theme::warning()),
            Some(RunState::Failed | RunState::AwaitingReconciliation) => Some(theme::danger()),
            _ => None,
        };

        let mut row = button()
            .w_full()
            .h(px(36.0))
            .px_2()
            .rounded_lg()
            .flex_row()
            .items_center()
            .gap_2()
            .bg(move || {
                if is_selected.get() {
                    theme::accent_tint()
                } else {
                    AdaptiveColor::TRANSPARENT
                }
            })
            .hover(|s| s.bg(theme::fill_hover()))
            .cursor_pointer()
            .transition_colors()
            .on_press(move || st_sel.select_session(id_click.clone()));

        if let Some(dot_col) = status_dot {
            row = row.child(
                view()
                    .w(px(7.0))
                    .h(px(7.0))
                    .rounded_full()
                    .bg(dot_col)
                    .flex_shrink_0(),
            );
        }

        row = row.child(
            text(move || {
                if title_text.trim().is_empty() {
                    i18n::t(locale.get(), "sessions.untitled")
                } else {
                    title_text.clone()
                }
            })
            .text_size(px(13.0))
            .font_weight(if is_selected.get() {
                FontWeight::MEDIUM
            } else {
                FontWeight::NORMAL
            })
            .text_color(move || {
                if is_selected.get() {
                    theme::accent_text()
                } else {
                    theme::text_primary()
                }
            })
            .truncate()
            .flex_1(),
        );

        // Quick rename & delete buttons shown on the selected session row.
        if is_selected.get() {
            row = row
                .child(
                    button()
                        .p(px(4.0))
                        .rounded_md()
                        .hover(|s| s.bg(theme::fill_hover()))
                        .cursor_pointer()
                        .accessibility_label(move || {
                            SharedString::from(i18n::t(locale.get(), "common.rename"))
                        })
                        .on_press(move || {
                            rename_draft.set(title_for_ren.clone());
                            renaming_id.set(Some(id_ren_click.clone()));
                        })
                        .child(theme::icon_colored("pencil", 13.0, theme::text_muted())),
                )
                .child(
                    button()
                        .p(px(4.0))
                        .rounded_md()
                        .hover(|s| s.bg(theme::danger_tint()))
                        .cursor_pointer()
                        .accessibility_label(move || {
                            SharedString::from(i18n::t(locale.get(), "common.delete"))
                        })
                        .on_press(move || st_del.request_delete_session(sess_del.clone()))
                        .child(theme::icon_colored("trash", 13.0, theme::text_muted())),
                );
        }

        Some(row.into_element())
    }))
}
