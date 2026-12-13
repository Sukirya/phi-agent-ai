//! Adaptive model, Fusion mode, and thinking effort selector anchored to the
//! composer toolbar.

use std::rc::Rc;

use nsh_base::{PopoverEvent, button, popover};
use nsh_core::prelude::*;

use crate::{
    i18n::{self, effort_label, format_compact_tokens},
    nav::SettingsSection,
    state::{AppState, ModelSelection, THINKING_LEVELS},
    theme,
    ui::controls::{secondary_button, toggle_switch},
};

pub fn model_menu_view(state: Rc<AppState>) -> impl IntoElement {
    let open = signal(false);
    let locale = state.locale;
    let boot = state.bootstrap;
    let selection = state.selection;
    let fusion = state.fusion;

    let trigger_state = state.clone();
    let trigger = button()
        .flex_row()
        .items_center()
        .gap_2()
        .h(px(30.0))
        .px_3()
        .rounded_full()
        .bg(theme::fill())
        .hover(|s| s.bg(theme::fill_strong()))
        .cursor_pointer()
        .transition_colors()
        .disabled(move || trigger_state.is_running())
        .accessibility_label(move || {
            SharedString::from(i18n::t(locale.get(), "composer.chooseModel"))
        })
        .child(
            text(move || {
                let loc = locale.get();
                match selection.get() {
                    Some(pick) => {
                        let model_name = boot.with(|b| {
                            b.providers
                                .iter()
                                .find(|p| p.id == pick.provider_id)
                                .and_then(|p| p.models.iter().find(|m| m.id == pick.model_id))
                                .map(|m| {
                                    if !m.name.is_empty() && m.name != m.id {
                                        m.name.clone()
                                    } else {
                                        m.id.clone()
                                    }
                                })
                                .unwrap_or_else(|| pick.model_id.clone())
                        });
                        format!("{model_name} · {}", effort_label(loc, &pick.thinking))
                    }
                    None => i18n::t(loc, "composer.noModel"),
                }
            })
            .text_size(px(12.5))
            .font_weight(FontWeight::MEDIUM)
            .text_color(theme::text_secondary())
            .truncate()
            .max_w(px(240.0)),
        )
        .child(theme::icon_colored(
            "chevron-down",
            13.0,
            theme::text_muted(),
        ));

    let body_state = state.clone();
    popover()
        .open(move || Some(open.get()))
        .on_open_change(move |ev: &PopoverEvent| {
            if let PopoverEvent::OpenChange(next, _) = ev {
                open.set(*next);
            }
        })
        .placement(Placement::Top)
        .align(Align::Start)
        .offset(px(8.0))
        .trigger(trigger)
        .child(
            view()
                .w(px(320.0))
                .max_h(px(420.0))
                .rounded_2xl()
                .bg(theme::surface_raised())
                .border_1()
                .border_color(theme::line_strong())
                .shadow_lg()
                .overflow_hidden()
                .flex_col()
                .child(dynamic(move || {
                    let loc = locale.get();
                    let groups: Vec<_> = boot.with(|b| {
                        b.providers
                            .iter()
                            .filter_map(|provider| {
                                let enabled: Vec<_> = provider
                                    .models
                                    .iter()
                                    .filter(|m| m.enabled)
                                    .cloned()
                                    .collect();
                                (!enabled.is_empty()).then_some((provider.clone(), enabled))
                            })
                            .collect()
                    });

                    if groups.is_empty() {
                        let st = body_state.clone();
                        return Some(
                            view()
                                .p_4()
                                .flex_col()
                                .gap_3()
                                .child(
                                    text(i18n::t(loc, "model.openSettings"))
                                        .text_size(px(13.0))
                                        .text_color(theme::text_secondary()),
                                )
                                .child(view().self_start().child(secondary_button(
                                    i18n::t(loc, "settings.title"),
                                    move || {
                                        open.set(false);
                                        st.nav.show_section(SettingsSection::Providers);
                                    },
                                )))
                                .into_element(),
                        );
                    }

                    let mut list_col = view().w_full().flex_col().p_2().gap_2();
                    for (provider, models) in groups {
                        let mut grp = view().w_full().flex_col().gap(px(2.0)).child(
                            text(provider.name.clone())
                                .text_size(px(11.5))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(theme::text_muted())
                                .px_2()
                                .py_1(),
                        );

                        for model in models {
                            let pid = provider.id.clone();
                            let mid = model.id.clone();
                            let active = selection.with(|sel| {
                                sel.as_ref()
                                    .is_some_and(|s| s.provider_id == pid && s.model_id == mid)
                            });
                            let display_name = if !model.name.is_empty() && model.name != model.id {
                                model.name.clone()
                            } else {
                                model.id.clone()
                            };
                            let st = body_state.clone();
                            let pid_click = pid.clone();
                            let mid_click = mid.clone();

                            let mut row = button()
                                .w_full()
                                .min_h(px(34.0))
                                .px_2()
                                .py(px(6.0))
                                .rounded_lg()
                                .flex_row()
                                .items_center()
                                .gap_2()
                                .bg(if active {
                                    theme::accent_tint()
                                } else {
                                    AdaptiveColor::TRANSPARENT
                                })
                                .hover(|s| s.bg(theme::fill_hover()))
                                .cursor_pointer()
                                .on_press(move || {
                                    let thinking = st
                                        .selection
                                        .get_untracked()
                                        .map(|s| s.thinking)
                                        .unwrap_or_else(|| "high".to_owned());
                                    st.update_selection(ModelSelection {
                                        provider_id: pid_click.clone(),
                                        model_id: mid_click.clone(),
                                        thinking,
                                    });
                                    open.set(false);
                                })
                                .child(
                                    text(display_name)
                                        .text_size(px(13.0))
                                        .font_weight(if active {
                                            FontWeight::SEMIBOLD
                                        } else {
                                            FontWeight::NORMAL
                                        })
                                        .text_color(if active {
                                            theme::accent_text()
                                        } else {
                                            theme::text_primary()
                                        })
                                        .truncate()
                                        .flex_1(),
                                );

                            if let Some(win) = model.context_window.filter(|&w| w > 0) {
                                row = row.child(
                                    text(format_compact_tokens(win))
                                        .text_size(px(11.0))
                                        .font_family("monospace")
                                        .text_color(theme::text_muted()),
                                );
                            }
                            if active {
                                row = row.child(theme::icon_colored(
                                    "check",
                                    14.0,
                                    theme::accent_text(),
                                ));
                            }
                            grp = grp.child(row);
                        }
                        list_col = list_col.child(grp);
                    }

                    // Bottom controls: Fusion toggle + Thinking effort stepper.
                    let current_effort = selection
                        .get()
                        .map(|s| s.thinking)
                        .unwrap_or_else(|| "high".to_owned());
                    let idx = THINKING_LEVELS
                        .iter()
                        .position(|&lvl| lvl == current_effort)
                        .unwrap_or(2);
                    let st_down = body_state.clone();
                    let st_up = body_state.clone();

                    let controls = view()
                        .w_full()
                        .p_3()
                        .border_t_1()
                        .border_color(theme::line())
                        .flex_col()
                        .gap_3()
                        .child(
                            view()
                                .flex_col()
                                .gap(px(2.0))
                                .child(
                                    view()
                                        .flex_row()
                                        .items_center()
                                        .justify_between()
                                        .child(
                                            text(i18n::t(loc, "model.fusion"))
                                                .text_size(px(13.0))
                                                .font_weight(FontWeight::MEDIUM)
                                                .text_color(theme::text_primary()),
                                        )
                                        .child(toggle_switch(
                                            move || fusion.get(),
                                            i18n::t(loc, "model.fusion"),
                                            move |next| fusion.set(next),
                                        )),
                                )
                                .child(
                                    text(i18n::t(loc, "model.fusionDescription"))
                                        .text_size(px(11.5))
                                        .text_color(theme::text_muted()),
                                ),
                        )
                        .child(
                            view()
                                .flex_row()
                                .items_center()
                                .justify_between()
                                .child(
                                    text(i18n::t(loc, "model.thinkingEffort"))
                                        .text_size(px(13.0))
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(theme::text_primary()),
                                )
                                .child(
                                    view()
                                        .flex_row()
                                        .items_center()
                                        .gap_1()
                                        .p(px(2.0))
                                        .rounded_lg()
                                        .bg(theme::fill())
                                        .child(
                                            button()
                                                .w(px(26.0))
                                                .h(px(26.0))
                                                .rounded_md()
                                                .items_center()
                                                .justify_center()
                                                .disabled(idx == 0)
                                                .hover(|s| s.bg(theme::fill_hover()))
                                                .cursor_pointer()
                                                .on_press(move || {
                                                    if idx > 0 {
                                                        if let Some(mut cur) =
                                                            st_down.selection.get_untracked()
                                                        {
                                                            cur.thinking =
                                                                THINKING_LEVELS[idx - 1].to_owned();
                                                            st_down.update_selection(cur);
                                                        }
                                                    }
                                                })
                                                .child(theme::icon_colored(
                                                    "chevron-left",
                                                    14.0,
                                                    theme::text_secondary(),
                                                )),
                                        )
                                        .child(
                                            text(effort_label(loc, &current_effort))
                                                .w(px(64.0))
                                                .text_center()
                                                .text_size(px(12.5))
                                                .font_weight(FontWeight::MEDIUM)
                                                .text_color(theme::text_primary()),
                                        )
                                        .child(
                                            button()
                                                .w(px(26.0))
                                                .h(px(26.0))
                                                .rounded_md()
                                                .items_center()
                                                .justify_center()
                                                .disabled(idx + 1 >= THINKING_LEVELS.len())
                                                .hover(|s| s.bg(theme::fill_hover()))
                                                .cursor_pointer()
                                                .on_press(move || {
                                                    if idx + 1 < THINKING_LEVELS.len() {
                                                        if let Some(mut cur) =
                                                            st_up.selection.get_untracked()
                                                        {
                                                            cur.thinking =
                                                                THINKING_LEVELS[idx + 1].to_owned();
                                                            st_up.update_selection(cur);
                                                        }
                                                    }
                                                })
                                                .child(theme::icon_colored(
                                                    "chevron-right",
                                                    14.0,
                                                    theme::text_secondary(),
                                                )),
                                        ),
                                ),
                        );

                    Some(
                        view()
                            .w_full()
                            .flex_col()
                            .child(scroll().max_h(px(260.0)).w_full().child(list_col))
                            .child(controls)
                            .into_element(),
                    )
                })),
        )
}
