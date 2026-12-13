//! Model roles settings: overview of all five roles (image generation, decision
//! model, session titles, memory upkeep, context summaries) and detail editors
//! displaying backend status reasons verbatim.

use std::rc::Rc;

use nsh_base::button;
use nsh_core::prelude::*;
use phi_contracts::{
    auxiliary::{
        AuxiliaryRoleInput, AuxiliaryRoleView, DecisionAnswer, DecisionConfigInput, DecisionStatus,
        ImageConfigInput, ImageStatus,
    },
    provider::{Gateway, ModelSpec, ProviderView},
};

use crate::{
    i18n::{self, effort_label},
    nav::RoleId,
    state::{AppState, ToastTone},
    theme,
    ui::{
        controls::{
            PillTone, danger_ghost_button, pill_badge, primary_button, secondary_button, text_field,
        },
        settings_rows::{
            choice_row, empty_card, field_row, info_row, list_group, nav_row, row_divider,
            settings_page_shell, switch_row,
        },
    },
};

const PROBE_STATE: &str = "The agent asks to write a short file inside the workspace. The path is new and the change is easy to revert.";

#[derive(Clone, Default)]
struct RolesSnapshot {
    image: Option<ImageStatus>,
    decision: Option<DecisionStatus>,
    auxiliary: Vec<AuxiliaryRoleView>,
}

pub fn roles_section_view(state: Rc<AppState>) -> View {
    let locale = state.locale;
    let wide = state.wide;
    let snap: Signal<RolesSnapshot> = signal_with(RolesSnapshot::default(), SignalEquals::Never);
    let loading = signal(true);

    let rev = state.settings_rev;
    let node_ref = state.node.clone();
    effect(move || {
        let _ = rev.get();
        let node = node_ref.clone();
        spawn(async move {
            let loaded = tokio::task::spawn_blocking(move || RolesSnapshot {
                image: node.image_status(),
                decision: node.decision_status(),
                auxiliary: node.auxiliary_roles(),
            })
            .await
            .unwrap_or_default();
            snap.set(loaded);
            loading.set(false);
        });
    });

    let body_state = state.clone();
    let body = view().w_full().flex_col().gap_5().child(dynamic(move || {
        let loc = locale.get();
        if loading.get() {
            return Some(empty_card(i18n::t(loc, "common.loading")).into_element());
        }
        let data = snap.get();
        let mut rows = view().w_full().flex_col();

        for (idx, role) in RoleId::ALL.into_iter().enumerate() {
            if idx > 0 {
                rows = rows.child(row_divider());
            }
            let (badge_key, tone, model_hint) = role_badge(&data, role);
            let has_hint = !model_hint.is_empty();
            let trailing = view()
                .flex_row()
                .items_center()
                .gap_2()
                .child(when(
                    move || has_hint,
                    move || {
                        text(model_hint.clone())
                            .text_size(px(12.0))
                            .font_family("monospace")
                            .text_color(theme::text_muted())
                            .max_w(px(150.0))
                            .truncate()
                    },
                ))
                .child(pill_badge(i18n::t(loc, badge_key), tone))
                .into_element();

            let nav_st = body_state.clone();
            rows = rows.child(nav_row(
                Some(role.icon()),
                i18n::t(loc, role.title_key()),
                Some(i18n::t(loc, role.description_key())),
                Some(trailing),
                move || nav_st.nav.open_role(role),
            ));
        }

        Some(
            list_group(
                Some(i18n::t(loc, "roles.assigned")),
                rows,
                Some(i18n::t(loc, "roles.footnote")),
            )
            .into_element(),
        )
    }));

    let back_lbl =
        (!wide.get_untracked()).then(|| i18n::t(locale.get_untracked(), "settings.title"));
    settings_page_shell(
        state,
        move || i18n::t(locale.get(), "roles.title"),
        Some(i18n::t(locale.get_untracked(), "roles.description")),
        back_lbl,
        None,
        body,
    )
}

fn role_badge(data: &RolesSnapshot, role: RoleId) -> (&'static str, PillTone, String) {
    match role {
        RoleId::Image => match &data.image {
            None => ("roles.statusUnavailable", PillTone::Neutral, String::new()),
            Some(s) if !s.enabled => ("roles.statusOff", PillTone::Neutral, s.model.clone()),
            Some(s) if s.ready => ("roles.statusReady", PillTone::Success, s.model.clone()),
            Some(s) => ("roles.statusNeedsSetup", PillTone::Warning, s.model.clone()),
        },
        RoleId::Decision => match &data.decision {
            None => ("roles.statusUnavailable", PillTone::Neutral, String::new()),
            Some(s) if !s.enabled => ("roles.statusOff", PillTone::Neutral, s.model.clone()),
            Some(s) if s.ready => ("roles.statusReady", PillTone::Success, s.model.clone()),
            Some(s) => ("roles.statusNeedsSetup", PillTone::Warning, s.model.clone()),
        },
        other => {
            let key = other.aux_key().unwrap_or("");
            match data.auxiliary.iter().find(|r| r.role == key) {
                None => ("roles.statusOff", PillTone::Neutral, String::new()),
                Some(r) if !r.configured => ("roles.statusOff", PillTone::Neutral, String::new()),
                Some(r) if r.ready => ("roles.statusReady", PillTone::Success, r.model.clone()),
                Some(r) => ("roles.statusNeedsSetup", PillTone::Warning, r.model.clone()),
            }
        }
    }
}

pub fn role_detail_view(state: Rc<AppState>, role: RoleId) -> View {
    match role {
        RoleId::Image => image_role_detail(state),
        RoleId::Decision => decision_role_detail(state),
        other => auxiliary_role_detail(state, other),
    }
}

fn model_chips(
    models: Vec<ModelSpec>,
    current: String,
    on_pick: impl Fn(String) + Clone + 'static,
) -> View {
    let mut row = view().w_full().flex_row().flex_wrap().gap_2();
    for spec in models {
        let active = spec.id.eq_ignore_ascii_case(current.trim());
        let id_pick = spec.id.clone();
        let cb = on_pick.clone();
        row = row.child(
            button()
                .px_3()
                .py_1()
                .rounded_full()
                .bg(if active {
                    theme::accent_tint()
                } else {
                    theme::fill()
                })
                .border_1()
                .border_color(if active {
                    theme::accent()
                } else {
                    theme::line()
                })
                .hover(|s| s.bg(theme::fill_hover()))
                .cursor_pointer()
                .flex_row()
                .items_center()
                .gap_1()
                .on_press(move || cb(id_pick.clone()))
                .child(theme::icon_colored(
                    "star",
                    12.0,
                    if active {
                        theme::accent_text()
                    } else {
                        theme::text_muted()
                    },
                ))
                .child(
                    text(spec.id)
                        .text_size(px(12.0))
                        .font_family("monospace")
                        .text_color(if active {
                            theme::accent_text()
                        } else {
                            theme::text_primary()
                        }),
                ),
        );
    }
    row
}

fn provider_selector_row(
    loc: usize,
    providers: &[ProviderView],
    current_id: String,
    on_pick: impl Fn(String) + Clone + 'static,
) -> View {
    let mut options: Vec<(usize, String)> = vec![(0, i18n::t(loc, "roles.activeProvider"))];
    for (idx, p) in providers.iter().enumerate() {
        options.push((idx + 1, p.name.clone()));
    }
    let active_idx = if current_id.is_empty() {
        0
    } else {
        providers
            .iter()
            .position(|p| p.id == current_id)
            .map(|i| i + 1)
            .unwrap_or(0)
    };
    let ids: Vec<String> = providers.iter().map(|p| p.id.clone()).collect();
    choice_row(
        Some("server"),
        i18n::t(loc, "roles.provider"),
        Some(i18n::t(loc, "roles.providerHint")),
        options,
        move || active_idx,
        move |idx| {
            let next_id = if idx == 0 {
                String::new()
            } else {
                ids.get(idx - 1).cloned().unwrap_or_default()
            };
            on_pick(next_id);
        },
    )
}

fn enabled_models_for(providers: &[ProviderView], provider_id: &str) -> Vec<ModelSpec> {
    let chosen = if provider_id.is_empty() {
        providers
            .iter()
            .find(|p| p.active)
            .or_else(|| providers.first())
    } else {
        providers.iter().find(|p| p.id == provider_id)
    };
    chosen
        .map(|p| p.models.iter().filter(|m| m.enabled).cloned().collect())
        .unwrap_or_default()
}

fn reason_banner(reason: Option<String>, ready: bool) -> View {
    let Some(msg) = reason.filter(|r| !r.trim().is_empty()) else {
        return view();
    };
    view()
        .w_full()
        .p_3()
        .rounded_xl()
        .bg(if ready {
            theme::success_tint()
        } else {
            theme::warning_tint()
        })
        .border_1()
        .border_color(if ready {
            theme::success().opacity(0.4)
        } else {
            theme::warning().opacity(0.4)
        })
        .child(text(msg).text_size(px(12.5)).text_color(if ready {
            theme::success_text()
        } else {
            theme::warning_text()
        }))
}

// ── Image Generation Role ────────────────────────────────────────────────

fn image_role_detail(state: Rc<AppState>) -> View {
    let locale = state.locale;
    let loading = signal(true);
    let busy = signal(false);
    let status: Signal<Option<ImageStatus>> = signal_with(None, SignalEquals::Never);
    let providers: Signal<Vec<ProviderView>> = signal_with(Vec::new(), SignalEquals::Never);

    let enabled = signal(false);
    let provider_id = signal(String::new());
    let model = signal(String::new());
    let size = signal(String::new());
    let quality = signal(String::new());
    let format_str = signal("png".to_owned());
    let max_per_turn = signal("4".to_owned());
    let max_mb = signal("20".to_owned());
    let egress = signal(false);

    {
        let node = state.node.clone();
        spawn(async move {
            let (list, cur) = tokio::task::spawn_blocking(move || {
                (node.provider_views(Gateway::Image), node.image_status())
            })
            .await
            .unwrap_or_default();
            batch(|| {
                providers.set(list);
                if let Some(ref s) = cur {
                    enabled.set(s.enabled);
                    provider_id.set(s.provider_id.clone().unwrap_or_default());
                    model.set(s.model.clone());
                    size.set(s.size.clone().unwrap_or_default());
                    quality.set(s.quality.clone().unwrap_or_default());
                    format_str.set(s.format.clone());
                    max_per_turn.set(s.max_per_turn.to_string());
                    max_mb.set(format!(
                        "{}",
                        (s.max_bytes as f64 / (1024.0 * 1024.0)).round() as u64
                    ));
                    egress.set(s.egress_granted);
                }
                status.set(cur);
                loading.set(false);
            });
        });
    }

    let save_st = state.clone();
    let save_action = primary_button(
        move || i18n::t(locale.get(), "common.save"),
        move || {
            let st = save_st.clone();
            let input = ImageConfigInput {
                enabled: enabled.get_untracked(),
                provider_id: Some(provider_id.get_untracked()).filter(|s| !s.trim().is_empty()),
                model: model.get_untracked().trim().to_owned(),
                size: Some(size.get_untracked().trim().to_owned()).filter(|s| !s.is_empty()),
                quality: Some(quality.get_untracked().trim().to_owned()).filter(|s| !s.is_empty()),
                format: format_str.get_untracked().trim().to_owned(),
                max_per_turn: max_per_turn.get_untracked().trim().parse().unwrap_or(4),
                max_bytes: (max_mb.get_untracked().trim().parse::<f64>().unwrap_or(20.0)
                    * 1024.0
                    * 1024.0)
                    .round() as u64,
                egress_granted: egress.get_untracked(),
            };
            spawn(async move {
                busy.set(true);
                let node = st.node.clone();
                let res = tokio::task::spawn_blocking(move || node.configure_image(input)).await;
                busy.set(false);
                match res {
                    Ok(Ok(updated)) => {
                        status.set(Some(updated));
                        st.bump_settings();
                        st.toast(st.t_untracked("roles.saved"), ToastTone::Success);
                    }
                    Ok(Err(err)) => st.notify_error(err),
                    Err(err) => st.notify_error(err.to_string()),
                }
            });
        },
    )
    .disabled(busy)
    .into_element();

    let body = view().w_full().flex_col().gap_5().child(dynamic(move || {
        let loc = locale.get();
        if loading.get() {
            return Some(empty_card(i18n::t(loc, "common.loading")).into_element());
        }
        let Some(cur) = status.get() else {
            return Some(empty_card(i18n::t(loc, "roles.imageUnavailable")).into_element());
        };
        let provs = providers.get();
        let chips = enabled_models_for(&provs, &provider_id.get());

        let mut routing = view()
            .w_full()
            .flex_col()
            .child(switch_row(
                None,
                i18n::t(loc, "roles.enableImage"),
                Some(i18n::t(loc, "roles.enableImageHint")),
                move || enabled.get(),
                move |next| enabled.set(next),
            ))
            .child(row_divider())
            .child(provider_selector_row(
                loc,
                &provs,
                provider_id.get(),
                move |id| {
                    provider_id.set(id);
                },
            ))
            .child(row_divider())
            .child(field_row(
                i18n::t(loc, "roles.modelId"),
                None,
                view()
                    .w_full()
                    .flex_col()
                    .gap_2()
                    .child(
                        text_field(
                            move || model.get(),
                            || "gpt-image-1".to_owned(),
                            move |v: &str| model.set(v.to_owned()),
                        )
                        .w_full(),
                    )
                    .child(when(
                        {
                            let has_chips = !chips.is_empty();
                            move || has_chips
                        },
                        move || model_chips(chips.clone(), model.get(), move |id| model.set(id)),
                    )),
            ));

        let params = view()
            .w_full()
            .flex_col()
            .child(field_row(
                i18n::t(loc, "roles.format"),
                None,
                text_field(
                    move || format_str.get(),
                    || "png".to_owned(),
                    move |v: &str| format_str.set(v.to_owned()),
                )
                .w_full(),
            ))
            .child(row_divider())
            .child(field_row(
                i18n::t(loc, "roles.defaultSize"),
                None,
                text_field(
                    move || size.get(),
                    || "1024x1024".to_owned(),
                    move |v: &str| size.set(v.to_owned()),
                )
                .w_full(),
            ))
            .child(row_divider())
            .child(field_row(
                i18n::t(loc, "roles.defaultQuality"),
                None,
                text_field(
                    move || quality.get(),
                    || "high".to_owned(),
                    move |v: &str| quality.set(v.to_owned()),
                )
                .w_full(),
            ))
            .child(row_divider())
            .child(field_row(
                i18n::t(loc, "roles.imagesPerTurn"),
                None,
                text_field(
                    move || max_per_turn.get(),
                    || "4".to_owned(),
                    move |v: &str| max_per_turn.set(v.to_owned()),
                )
                .w_full(),
            ))
            .child(row_divider())
            .child(field_row(
                i18n::t(loc, "roles.maxFileSize"),
                None,
                text_field(
                    move || max_mb.get(),
                    || "20".to_owned(),
                    move |v: &str| max_mb.set(v.to_owned()),
                )
                .w_full(),
            ));

        let privacy = switch_row(
            Some("shield-check"),
            i18n::t(loc, "roles.imageEgress"),
            Some(i18n::t(loc, "roles.imageEgressHint")),
            move || egress.get(),
            move |next| egress.set(next),
        );

        let _ = &mut routing;
        Some(
            view()
                .w_full()
                .flex_col()
                .gap_5()
                .child(reason_banner(cur.reason, cur.ready))
                .child(list_group(
                    Some(i18n::t(loc, "roles.routing")),
                    routing,
                    None,
                ))
                .child(list_group(
                    Some(i18n::t(loc, "roles.parameters")),
                    params,
                    None,
                ))
                .child(list_group(
                    Some(i18n::t(loc, "roles.privacy")),
                    privacy,
                    None,
                ))
                .into_element(),
        )
    }));

    settings_page_shell(
        state,
        move || i18n::t(locale.get(), RoleId::Image.title_key()),
        Some(i18n::t(
            locale.get_untracked(),
            RoleId::Image.description_key(),
        )),
        Some(i18n::t(locale.get_untracked(), "roles.title")),
        Some(save_action),
        body,
    )
}

// ── Decision Model Role ──────────────────────────────────────────────────

fn decision_role_detail(state: Rc<AppState>) -> View {
    let locale = state.locale;
    let loading = signal(true);
    let busy = signal(false);
    let status: Signal<Option<DecisionStatus>> = signal_with(None, SignalEquals::Never);
    let providers: Signal<Vec<ProviderView>> = signal_with(Vec::new(), SignalEquals::Never);

    let enabled = signal(false);
    let provider_id = signal(String::new());
    let model = signal(String::new());
    let timeout_ms = signal("5000".to_owned());
    let triage_enabled = signal(false);
    let triage_threshold = signal("0.85".to_owned());
    let triage_tools = signal(String::new());
    let compaction_enabled = signal(false);
    let compaction_threshold = signal("0.7".to_owned());
    let compaction_min_chars = signal("4000".to_owned());
    let egress = signal(false);

    {
        let node = state.node.clone();
        spawn(async move {
            let (list, cur) = tokio::task::spawn_blocking(move || {
                (
                    node.provider_views(Gateway::Decision),
                    node.decision_status(),
                )
            })
            .await
            .unwrap_or_default();
            batch(|| {
                providers.set(list);
                if let Some(ref s) = cur {
                    enabled.set(s.enabled);
                    provider_id.set(s.provider_id.clone().unwrap_or_default());
                    model.set(s.model.clone());
                    timeout_ms.set(s.timeout_ms.to_string());
                    triage_enabled.set(s.triage_enabled);
                    triage_threshold.set(format!("{:.2}", s.triage_threshold));
                    triage_tools.set(s.triage_tools.join(", "));
                    compaction_enabled.set(s.compaction_enabled);
                    compaction_threshold.set(format!("{:.2}", s.compaction_threshold));
                    compaction_min_chars.set(s.compaction_min_chars.to_string());
                    egress.set(s.egress_granted);
                }
                status.set(cur);
                loading.set(false);
            });
        });
    }

    let build_cfg = move || DecisionConfigInput {
        enabled: enabled.get_untracked(),
        provider_id: Some(provider_id.get_untracked()).filter(|s| !s.trim().is_empty()),
        model: model.get_untracked().trim().to_owned(),
        timeout_ms: timeout_ms.get_untracked().trim().parse().unwrap_or(5000),
        triage_enabled: triage_enabled.get_untracked(),
        triage_threshold: triage_threshold
            .get_untracked()
            .trim()
            .parse()
            .unwrap_or(0.85),
        triage_tools: triage_tools
            .get_untracked()
            .split(',')
            .map(|s| s.trim().to_owned())
            .filter(|s| !s.is_empty())
            .collect(),
        compaction_enabled: compaction_enabled.get_untracked(),
        compaction_threshold: compaction_threshold
            .get_untracked()
            .trim()
            .parse()
            .unwrap_or(0.7),
        compaction_min_chars: compaction_min_chars
            .get_untracked()
            .trim()
            .parse()
            .unwrap_or(4000),
        egress_granted: egress.get_untracked(),
    };

    let save_st = state.clone();
    let save_action = primary_button(
        move || i18n::t(locale.get(), "common.save"),
        move || {
            let st = save_st.clone();
            let cfg = build_cfg();
            spawn(async move {
                busy.set(true);
                let node = st.node.clone();
                let res = tokio::task::spawn_blocking(move || node.configure_decision(cfg)).await;
                busy.set(false);
                match res {
                    Ok(Ok(updated)) => {
                        status.set(Some(updated));
                        st.bump_settings();
                        st.toast(st.t_untracked("roles.saved"), ToastTone::Success);
                    }
                    Ok(Err(err)) => st.notify_error(err),
                    Err(err) => st.notify_error(err.to_string()),
                }
            });
        },
    )
    .disabled(busy)
    .into_element();

    let test_st = state.clone();
    let body = view().w_full().flex_col().gap_5().child(dynamic(move || {
        let loc = locale.get();
        if loading.get() {
            return Some(empty_card(i18n::t(loc, "common.loading")).into_element());
        }
        let Some(cur) = status.get() else {
            return Some(empty_card(i18n::t(loc, "roles.decisionUnavailable")).into_element());
        };
        let provs = providers.get();
        let chips = enabled_models_for(&provs, &provider_id.get());

        let routing = view()
            .w_full()
            .flex_col()
            .child(switch_row(
                None,
                i18n::t(loc, "roles.enableDecision"),
                Some(i18n::t(loc, "roles.enableDecisionHint")),
                move || enabled.get(),
                move |next| enabled.set(next),
            ))
            .child(row_divider())
            .child(provider_selector_row(
                loc,
                &provs,
                provider_id.get(),
                move |id| {
                    provider_id.set(id);
                },
            ))
            .child(row_divider())
            .child(field_row(
                i18n::t(loc, "roles.decisionModelId"),
                None,
                view()
                    .w_full()
                    .flex_col()
                    .gap_2()
                    .child(
                        text_field(
                            move || model.get(),
                            || "decision-model".to_owned(),
                            move |v: &str| model.set(v.to_owned()),
                        )
                        .w_full(),
                    )
                    .child(when(
                        {
                            let has_chips = !chips.is_empty();
                            move || has_chips
                        },
                        move || model_chips(chips.clone(), model.get(), move |id| model.set(id)),
                    )),
            ))
            .child(row_divider())
            .child(field_row(
                i18n::t(loc, "roles.timeout"),
                None,
                text_field(
                    move || timeout_ms.get(),
                    || "5000".to_owned(),
                    move |v: &str| timeout_ms.set(v.to_owned()),
                )
                .w_full(),
            ))
            .child(row_divider())
            .child(info_row(
                Some("globe"),
                i18n::t(loc, "roles.endpoint"),
                if cur.endpoint.is_empty() {
                    "—".to_owned()
                } else {
                    cur.endpoint.clone()
                },
                None,
            ));

        let triage = view()
            .w_full()
            .flex_col()
            .child(switch_row(
                None,
                i18n::t(loc, "roles.triageEnable"),
                None,
                move || triage_enabled.get(),
                move |next| triage_enabled.set(next),
            ))
            .child(row_divider())
            .child(field_row(
                i18n::t(loc, "roles.threshold"),
                None,
                text_field(
                    move || triage_threshold.get(),
                    || "0.85".to_owned(),
                    move |v: &str| triage_threshold.set(v.to_owned()),
                )
                .w_full(),
            ))
            .child(row_divider())
            .child(field_row(
                i18n::t(loc, "roles.eligibleTools"),
                Some(i18n::t(loc, "roles.eligibleToolsHint")),
                text_field(
                    move || triage_tools.get(),
                    || "Write, Edit".to_owned(),
                    move |v: &str| triage_tools.set(v.to_owned()),
                )
                .w_full(),
            ));

        let compaction = view()
            .w_full()
            .flex_col()
            .child(switch_row(
                None,
                i18n::t(loc, "roles.compactionEnable"),
                None,
                move || compaction_enabled.get(),
                move |next| compaction_enabled.set(next),
            ))
            .child(row_divider())
            .child(field_row(
                i18n::t(loc, "roles.threshold"),
                None,
                text_field(
                    move || compaction_threshold.get(),
                    || "0.70".to_owned(),
                    move |v: &str| compaction_threshold.set(v.to_owned()),
                )
                .w_full(),
            ))
            .child(row_divider())
            .child(field_row(
                i18n::t(loc, "roles.minChars"),
                None,
                text_field(
                    move || compaction_min_chars.get(),
                    || "4000".to_owned(),
                    move |v: &str| compaction_min_chars.set(v.to_owned()),
                )
                .w_full(),
            ));

        let s_test = test_st.clone();
        let privacy = view()
            .w_full()
            .flex_col()
            .child(switch_row(
                Some("shield-check"),
                i18n::t(loc, "roles.decisionEgress"),
                Some(i18n::t(loc, "roles.decisionEgressHint")),
                move || egress.get(),
                move |next| egress.set(next),
            ))
            .child(row_divider())
            .child(
                view().px_4().py_3().child(
                    secondary_button(i18n::t(loc, "common.test"), move || {
                        let st = s_test.clone();
                        spawn(async move {
                            busy.set(true);
                            let node = st.node.clone();
                            let res =
                                tokio::spawn(async move { node.test_decision(PROBE_STATE).await })
                                    .await;
                            busy.set(false);
                            match res {
                                Ok(Ok(resp)) => {
                                    let loc_now = st.locale.get_untracked();
                                    let summary = match resp.answers.values().next() {
                                        Some(DecisionAnswer::Noul { probability }) => {
                                            let val = format!("{:.2}", probability);
                                            i18n::t_args(
                                                loc_now,
                                                "roles.probeProbability",
                                                &[("value", &val)],
                                            )
                                        }
                                        Some(DecisionAnswer::Choice {
                                            choice, confidence, ..
                                        }) => {
                                            let val = format!("{:.2}", confidence);
                                            i18n::t_args(
                                                loc_now,
                                                "roles.probeChoice",
                                                &[("choice", choice), ("value", &val)],
                                            )
                                        }
                                        Some(DecisionAnswer::Score { score, .. }) => {
                                            let val = format!("{:.2}", score);
                                            i18n::t_args(
                                                loc_now,
                                                "roles.probeScore",
                                                &[("value", &val)],
                                            )
                                        }
                                        None => i18n::t(loc_now, "roles.probeNoResult"),
                                    };
                                    st.toast(summary, ToastTone::Success);
                                }
                                Ok(Err(err)) => st.notify_error(err),
                                Err(err) => st.notify_error(err.to_string()),
                            }
                        });
                    })
                    .disabled(busy),
                ),
            );

        Some(
            view()
                .w_full()
                .flex_col()
                .gap_5()
                .child(reason_banner(cur.reason, cur.ready))
                .child(list_group(
                    Some(i18n::t(loc, "roles.routing")),
                    routing,
                    None,
                ))
                .child(list_group(Some(i18n::t(loc, "roles.triage")), triage, None))
                .child(list_group(
                    Some(i18n::t(loc, "roles.compaction")),
                    compaction,
                    None,
                ))
                .child(list_group(
                    Some(i18n::t(loc, "roles.privacy")),
                    privacy,
                    None,
                ))
                .into_element(),
        )
    }));

    settings_page_shell(
        state,
        move || i18n::t(locale.get(), RoleId::Decision.title_key()),
        Some(i18n::t(
            locale.get_untracked(),
            RoleId::Decision.description_key(),
        )),
        Some(i18n::t(locale.get_untracked(), "roles.title")),
        Some(save_action),
        body,
    )
}

// ── Auxiliary Text Roles ─────────────────────────────────────────────────

#[derive(Clone, Copy, PartialEq, Eq)]
enum AuxThinking {
    Default,
    Off,
    Low,
    Medium,
    High,
    XHigh,
    Max,
}

impl AuxThinking {
    fn from_opt(opt: Option<&str>) -> Self {
        match opt {
            Some("off") => Self::Off,
            Some("low") => Self::Low,
            Some("medium") => Self::Medium,
            Some("high") => Self::High,
            Some("xhigh") => Self::XHigh,
            Some("max") => Self::Max,
            _ => Self::Default,
        }
    }
    fn into_opt(self) -> Option<String> {
        match self {
            Self::Default => None,
            Self::Off => Some("off".into()),
            Self::Low => Some("low".into()),
            Self::Medium => Some("medium".into()),
            Self::High => Some("high".into()),
            Self::XHigh => Some("xhigh".into()),
            Self::Max => Some("max".into()),
        }
    }
}

fn auxiliary_role_detail(state: Rc<AppState>, role: RoleId) -> View {
    let role_key = role.aux_key().unwrap_or("session_title");
    let locale = state.locale;
    let loading = signal(true);
    let busy = signal(false);
    let view_state: Signal<Option<AuxiliaryRoleView>> = signal_with(None, SignalEquals::Never);
    let providers: Signal<Vec<ProviderView>> = signal_with(Vec::new(), SignalEquals::Never);

    let provider_id = signal(String::new());
    let model = signal(String::new());
    let thinking = signal(AuxThinking::Default);
    let egress = signal(false);

    {
        let node = state.node.clone();
        spawn(async move {
            let (list, roles) = tokio::task::spawn_blocking(move || {
                (node.provider_views(Gateway::Main), node.auxiliary_roles())
            })
            .await
            .unwrap_or_default();
            let cur = roles.into_iter().find(|r| r.role == role_key);
            batch(|| {
                providers.set(list);
                if let Some(ref r) = cur {
                    provider_id.set(r.provider_id.clone().unwrap_or_default());
                    model.set(r.model.clone());
                    thinking.set(AuxThinking::from_opt(r.thinking.as_deref()));
                    egress.set(r.egress_granted);
                }
                view_state.set(cur);
                loading.set(false);
            });
        });
    }

    let save_st = state.clone();
    let save_action = primary_button(
        move || i18n::t(locale.get(), "common.save"),
        move || {
            let model_val = model.get_untracked().trim().to_owned();
            if model_val.is_empty() {
                save_st.notify_error(save_st.t_untracked("roles.auxiliaryEmpty"));
                return;
            }
            let st = save_st.clone();
            let input = AuxiliaryRoleInput {
                provider_id: Some(provider_id.get_untracked()).filter(|s| !s.trim().is_empty()),
                model: model_val,
                thinking: thinking.get_untracked().into_opt(),
                egress_granted: egress.get_untracked(),
            };
            spawn(async move {
                busy.set(true);
                let node = st.node.clone();
                let res =
                    tokio::task::spawn_blocking(move || node.set_auxiliary_role(role_key, input))
                        .await;
                busy.set(false);
                match res {
                    Ok(Ok(updated)) => {
                        view_state.set(Some(updated));
                        st.bump_settings();
                        st.toast(st.t_untracked("roles.saved"), ToastTone::Success);
                    }
                    Ok(Err(err)) => st.notify_error(err),
                    Err(err) => st.notify_error(err.to_string()),
                }
            });
        },
    )
    .disabled(busy)
    .into_element();

    let unbind_st = state.clone();
    let body = view().w_full().flex_col().gap_5().child(dynamic(move || {
        let loc = locale.get();
        if loading.get() {
            return Some(empty_card(i18n::t(loc, "common.loading")).into_element());
        }
        let cur = view_state.get();
        let provs = providers.get();
        let chips = enabled_models_for(&provs, &provider_id.get());

        let routing = view()
            .w_full()
            .flex_col()
            .child(provider_selector_row(
                loc,
                &provs,
                provider_id.get(),
                move |id| {
                    provider_id.set(id);
                },
            ))
            .child(row_divider())
            .child(field_row(
                i18n::t(loc, "roles.modelId"),
                None,
                view()
                    .w_full()
                    .flex_col()
                    .gap_2()
                    .child(
                        text_field(
                            move || model.get(),
                            move || i18n::t(locale.get(), "roles.primaryModel"),
                            move |v: &str| model.set(v.to_owned()),
                        )
                        .w_full(),
                    )
                    .child(when(
                        {
                            let has_chips = !chips.is_empty();
                            move || has_chips
                        },
                        move || model_chips(chips.clone(), model.get(), move |id| model.set(id)),
                    )),
            ))
            .child(row_divider())
            .child(choice_row(
                Some("brain"),
                i18n::t(loc, "model.thinkingEffort"),
                None,
                vec![
                    (AuxThinking::Default, i18n::t(loc, "roles.providerDefault")),
                    (AuxThinking::Off, effort_label(loc, "off")),
                    (AuxThinking::Low, effort_label(loc, "low")),
                    (AuxThinking::Medium, effort_label(loc, "medium")),
                    (AuxThinking::High, effort_label(loc, "high")),
                    (AuxThinking::XHigh, effort_label(loc, "xhigh")),
                    (AuxThinking::Max, effort_label(loc, "max")),
                ],
                move || thinking.get(),
                move |next| thinking.set(next),
            ));

        let privacy = switch_row(
            Some("shield-check"),
            i18n::t(loc, "roles.auxEgress"),
            Some(i18n::t(loc, "roles.auxEgressHint")),
            move || egress.get(),
            move |next| egress.set(next),
        );

        let mut col = view()
            .w_full()
            .flex_col()
            .gap_5()
            .child(reason_banner(
                cur.as_ref().and_then(|c| c.reason.clone()),
                cur.as_ref().is_some_and(|c| c.ready),
            ))
            .child(list_group(
                Some(i18n::t(loc, "roles.routing")),
                routing,
                None,
            ))
            .child(list_group(
                Some(i18n::t(loc, "roles.privacy")),
                privacy,
                None,
            ));

        if cur.as_ref().is_some_and(|c| c.configured) {
            let st_u = unbind_st.clone();
            col = col.child(view().self_start().child(danger_ghost_button(
                i18n::t(loc, "roles.unbind"),
                move || {
                    let s = st_u.clone();
                    spawn(async move {
                        busy.set(true);
                        let node = s.node.clone();
                        let res = tokio::task::spawn_blocking(move || {
                            node.clear_auxiliary_role(role_key)
                        })
                        .await;
                        busy.set(false);
                        match res {
                            Ok(Ok(_)) => {
                                batch(|| {
                                    provider_id.set(String::new());
                                    model.set(String::new());
                                    thinking.set(AuxThinking::Default);
                                    egress.set(false);
                                    view_state.set(None);
                                });
                                s.bump_settings();
                                s.toast(s.t_untracked("roles.unbound"), ToastTone::Success);
                            }
                            Ok(Err(err)) => s.notify_error(err),
                            Err(err) => s.notify_error(err.to_string()),
                        }
                    });
                },
            )));
        }

        Some(col.into_element())
    }));

    settings_page_shell(
        state,
        move || i18n::t(locale.get(), role.title_key()),
        Some(i18n::t(locale.get_untracked(), role.description_key())),
        Some(i18n::t(locale.get_untracked(), "roles.title")),
        Some(save_action),
        body,
    )
}
