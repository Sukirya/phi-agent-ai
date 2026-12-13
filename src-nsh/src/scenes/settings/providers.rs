//! Model providers list (Chat / Image / Decision pools) and full provider editor
//! supporting credentials, model toggling, manual addition with catalog metadata,
//! live model fetching, custom headers, connection testing, activation, and deletion.

use std::{collections::HashMap, rc::Rc};

use nsh_base::{alert_dialog, button};
use nsh_core::prelude::*;
use phi_contracts::provider::{Gateway, ModelSpec, ProviderInput, ProviderView};

use crate::{
    i18n::{self, format_compact_tokens, protocol_label},
    state::{AppState, ToastTone, gateway_from_index, gateway_to_index},
    theme,
    ui::{
        controls::{
            PillTone, danger_ghost_button, icon_button, pill_badge, primary_button,
            secondary_button, segmented_bar, text_field, toggle_switch,
        },
        settings_rows::{
            choice_row, empty_card, field_row, list_group, nav_row, row_divider,
            settings_page_shell,
        },
    },
};

#[derive(Clone, Copy, PartialEq, Eq)]
enum ProtocolChoice {
    Anthropic,
    OpenAiChat,
    OpenAiResponses,
}

impl ProtocolChoice {
    fn from_str(s: &str) -> Self {
        match s {
            "anthropic_messages" => Self::Anthropic,
            "openai_responses" => Self::OpenAiResponses,
            _ => Self::OpenAiChat,
        }
    }
    fn as_str(self) -> &'static str {
        match self {
            Self::Anthropic => "anthropic_messages",
            Self::OpenAiChat => "openai_chat",
            Self::OpenAiResponses => "openai_responses",
        }
    }
}

fn pool_label(loc: usize, gw: Gateway) -> String {
    match gw {
        Gateway::Main => i18n::t(loc, "common.chat"),
        Gateway::Image => i18n::t(loc, "providers.poolImage"),
        Gateway::Decision => i18n::t(loc, "providers.poolDecision"),
    }
}

pub fn providers_section_view(state: Rc<AppState>) -> View {
    let locale = state.locale;
    let wide = state.wide;
    let pool_idx = signal(0usize);
    let providers: Signal<Vec<ProviderView>> = signal_with(Vec::new(), SignalEquals::Never);
    let loading = signal(true);

    let load_pool = {
        let st = state.clone();
        move |idx: usize| {
            let gw = gateway_from_index(idx);
            let node = st.node.clone();
            loading.set(true);
            spawn(async move {
                let list = tokio::task::spawn_blocking(move || node.provider_views(gw))
                    .await
                    .unwrap_or_default();
                providers.set(list);
                loading.set(false);
            });
        }
    };

    let rev = state.settings_rev;
    let load_effect = load_pool.clone();
    effect(move || {
        let _ = rev.get();
        let idx = pool_idx.get();
        load_effect(idx);
    });

    let add_state = state.clone();
    let add_action = primary_button(
        move || i18n::t(locale.get(), "providers.addProvider"),
        move || {
            let gw = gateway_from_index(pool_idx.get_untracked());
            add_state.nav.open_provider(gw, None);
        },
    )
    .into_element();

    let body_state = state.clone();
    let body = view().w_full().flex_col().gap_5().child(dynamic(move || {
        let loc = locale.get();
        let gw = gateway_from_index(pool_idx.get());
        let list = providers.get();

        let pool_bar = segmented_bar(
            vec![
                (0usize, i18n::t(loc, "common.chat")),
                (1usize, i18n::t(loc, "providers.poolImage")),
                (2usize, i18n::t(loc, "providers.poolDecision")),
            ],
            move || pool_idx.get(),
            move |next| pool_idx.set(next),
        );

        let pool_name = pool_label(loc, gw);
        let group_title = i18n::t_args(loc, "providers.listTitle", &[("pool", &pool_name)]);

        let card_body = if loading.get() {
            empty_card(i18n::t(loc, "common.loading"))
        } else if list.is_empty() {
            empty_card(i18n::t(loc, "providers.emptyPool"))
        } else {
            let mut rows = view().w_full().flex_col();
            for (idx, p) in list.into_iter().enumerate() {
                if idx > 0 {
                    rows = rows.child(row_divider());
                }
                let enabled_cnt = p.models.iter().filter(|m| m.enabled).count();
                let total_cnt = p.models.len();
                let en_s = enabled_cnt.to_string();
                let tot_s = total_cnt.to_string();
                let models_meta = i18n::t_args(
                    loc,
                    "providers.modelCount",
                    &[("enabled", &en_s), ("total", &tot_s)],
                );
                let key_meta = if p.has_key {
                    i18n::t(loc, "providers.keyConfigured")
                } else {
                    i18n::t(loc, "providers.noKey")
                };
                let desc = format!(
                    "{} · {} · {}",
                    protocol_label(loc, &p.protocol),
                    models_meta,
                    key_meta
                );

                let trailing = if p.active {
                    Some(
                        pill_badge(i18n::t(loc, "providers.active"), PillTone::Accent)
                            .into_element(),
                    )
                } else {
                    None
                };

                let nav_st = body_state.clone();
                let pid = p.id.clone();
                rows = rows.child(nav_row(
                    Some("server"),
                    p.name.clone(),
                    Some(desc),
                    trailing,
                    move || nav_st.nav.open_provider(gw, Some(pid.clone())),
                ));
            }
            rows
        };

        Some(
            view()
                .w_full()
                .flex_col()
                .gap_5()
                .child(pool_bar)
                .child(list_group(
                    Some(group_title),
                    card_body,
                    Some(i18n::t(loc, "providers.listFooter")),
                ))
                .into_element(),
        )
    }));

    let back_lbl =
        (!wide.get_untracked()).then(|| i18n::t(locale.get_untracked(), "settings.title"));
    settings_page_shell(
        state,
        move || i18n::t(locale.get(), "providers.title"),
        Some(i18n::t(locale.get_untracked(), "providers.description")),
        back_lbl,
        Some(add_action),
        body,
    )
}

pub fn provider_editor_view(
    state: Rc<AppState>,
    gateway: Gateway,
    provider_id: Option<String>,
) -> View {
    let locale = state.locale;
    let wide = state.wide;
    let _pool_index = gateway_to_index(gateway);

    let existing: Signal<Option<ProviderView>> = signal_with(None, SignalEquals::Never);
    let loading = signal(provider_id.is_some());
    let name = signal(String::new());
    let protocol = signal(if gateway == Gateway::Main {
        ProtocolChoice::Anthropic
    } else {
        ProtocolChoice::OpenAiChat
    });
    let base_url = signal(String::new());
    let key_input = signal(String::new());
    let clear_key = signal(false);
    let show_key = signal(false);
    let website_url = signal(String::new());
    let notes = signal(String::new());
    let models: Signal<Vec<ModelSpec>> = signal_with(Vec::new(), SignalEquals::Never);
    let headers: Signal<Vec<(String, String)>> = signal_with(Vec::new(), SignalEquals::Never);
    let new_model_id = signal(String::new());
    let saving = signal(false);
    let testing = signal(false);
    let fetching = signal(false);
    let fetched_models: Signal<Option<Vec<String>>> = signal_with(None, SignalEquals::Never);
    let fetched_selected: Signal<Vec<String>> = signal_with(Vec::new(), SignalEquals::Never);
    let fetch_filter = signal(String::new());

    if let Some(pid) = provider_id.clone() {
        let node = state.node.clone();
        spawn(async move {
            let found = tokio::task::spawn_blocking(move || node.provider_view(gateway, &pid))
                .await
                .ok()
                .flatten();
            if let Some(p) = found {
                batch(|| {
                    name.set(p.name.clone());
                    protocol.set(ProtocolChoice::from_str(&p.protocol));
                    base_url.set(p.base_url.clone());
                    website_url.set(p.website_url.clone().unwrap_or_default());
                    notes.set(p.notes.clone().unwrap_or_default());
                    models.set(p.models.clone());
                    let mut hdrs: Vec<(String, String)> = p
                        .headers
                        .iter()
                        .map(|(k, v)| (k.clone(), v.clone()))
                        .collect();
                    hdrs.sort_by(|a, b| a.0.cmp(&b.0));
                    headers.set(hdrs);
                    existing.set(Some(p));
                });
            }
            loading.set(false);
        });
    }

    let build_input = move || -> Result<ProviderInput, &'static str> {
        let n = name.get_untracked().trim().to_owned();
        if n.is_empty() {
            return Err("providers.nameRequired");
        }
        let u = base_url.get_untracked().trim().to_owned();
        if u.is_empty() {
            return Err("providers.baseUrlRequired");
        }
        if !u.starts_with("http://") && !u.starts_with("https://") {
            return Err("providers.baseUrlScheme");
        }
        let web = website_url.get_untracked().trim().to_owned();
        if !web.is_empty() && !web.starts_with("http://") && !web.starts_with("https://") {
            return Err("providers.websiteScheme");
        }

        let cur_models = models.get_untracked();
        let existing_view = existing.get_untracked();
        let primary_model = existing_view
            .as_ref()
            .and_then(|v| {
                cur_models
                    .iter()
                    .find(|m| m.id == v.model)
                    .map(|m| m.id.clone())
            })
            .or_else(|| cur_models.iter().find(|m| m.enabled).map(|m| m.id.clone()))
            .or_else(|| cur_models.first().map(|m| m.id.clone()))
            .unwrap_or_default();

        let clean_headers: HashMap<String, String> = headers
            .get_untracked()
            .into_iter()
            .filter(|(k, _)| !k.trim().is_empty())
            .map(|(k, v)| (k.trim().to_owned(), v))
            .collect();

        let key_val = key_input.get_untracked();
        let api_key = if clear_key.get_untracked() {
            Some(String::new())
        } else if !key_val.trim().is_empty() {
            Some(key_val.trim().to_owned())
        } else {
            None
        };

        Ok(ProviderInput {
            id: existing_view.map(|v| v.id),
            name: Some(n),
            protocol: Some(protocol.get_untracked().as_str().to_owned()),
            base_url: Some(u),
            api_key,
            model: Some(primary_model),
            models: Some(cur_models),
            headers: Some(clean_headers),
            website_url: Some(web),
            notes: Some(notes.get_untracked().trim().to_owned()),
            ..Default::default()
        })
    };

    let persist = {
        let st = state.clone();
        move || {
            let st = st.clone();
            let input_res = build_input();
            async move {
                let input = match input_res {
                    Ok(i) => i,
                    Err(key) => {
                        st.notify_error(st.t_untracked(key));
                        return None;
                    }
                };
                saving.set(true);
                let node = st.node.clone();
                let res =
                    tokio::task::spawn_blocking(move || node.save_provider(gateway, input)).await;
                saving.set(false);
                match res {
                    Ok(Ok(saved)) => {
                        existing.set(Some(saved.clone()));
                        key_input.set(String::new());
                        clear_key.set(false);
                        st.bump_settings();
                        st.refresh_now(false).await;
                        Some(saved)
                    }
                    Ok(Err(err)) => {
                        st.notify_error(err);
                        None
                    }
                    Err(err) => {
                        st.notify_error(err.to_string());
                        None
                    }
                }
            }
        }
    };

    let save_action = {
        let st = state.clone();
        let p = persist.clone();
        primary_button(
            move || i18n::t(locale.get(), "common.saveChanges"),
            move || {
                let st = st.clone();
                let fut = p();
                spawn(async move {
                    if fut.await.is_some() {
                        st.toast(st.t_untracked("providers.saved"), ToastTone::Success);
                    }
                });
            },
        )
        .disabled(saving)
        .into_element()
    };

    let body_state = state.clone();
    let body_persist = persist.clone();
    let body = view().w_full().flex_col().gap_5().child(dynamic(move || {
        let loc = locale.get();
        if loading.get() {
            return Some(empty_card(i18n::t(loc, "common.loading")).into_element());
        }

        let ex = existing.get();
        let st = body_state.clone();

        // 1. Connection group
        let key_hint_text = if clear_key.get() {
            i18n::t(loc, "providers.keyWillClear")
        } else if let Some(ref hint) = ex.as_ref().and_then(|v| v.key_hint.clone()) {
            format!(
                "{} · {}",
                i18n::t_args(loc, "providers.savedHint", &[("hint", hint)]),
                i18n::t(loc, "providers.keyKeepHint")
            )
        } else {
            i18n::t(loc, "providers.keyReplacePlaceholder")
        };

        let key_controls = view()
            .w_full()
            .flex_row()
            .items_center()
            .gap_2()
            .child(
                text_field(
                    move || key_input.get(),
                    move || i18n::t(locale.get(), "providers.keyReplacePlaceholder"),
                    move |v: &str| {
                        clear_key.set(false);
                        key_input.set(v.to_owned());
                    },
                )
                .masked(move || !show_key.get())
                .flex_1(),
            )
            .child(icon_button(
                if show_key.get() { "eye-off" } else { "eye" },
                16.0,
                move || {
                    i18n::t(
                        locale.get(),
                        if show_key.get() {
                            "providers.hideKey"
                        } else {
                            "providers.showKey"
                        },
                    )
                },
                move || show_key.set(!show_key.get_untracked()),
            ))
            .child(when(
                {
                    let has_k = ex.as_ref().is_some_and(|v| v.has_key);
                    move || has_k
                },
                move || {
                    secondary_button(i18n::t(loc, "providers.clearKey"), move || {
                        key_input.set(String::new());
                        clear_key.set(true);
                    })
                },
            ));

        let test_st = st.clone();
        let test_persist = body_persist.clone();
        let on_test = move || {
            let st = test_st.clone();
            let fut = test_persist();
            spawn(async move {
                let Some(saved) = fut.await else { return };
                testing.set(true);
                let node = st.node.clone();
                let pid = saved.id;
                let res =
                    tokio::spawn(async move { node.test_provider(gateway, Some(&pid)).await })
                        .await;
                testing.set(false);
                match res {
                    Ok(report) if report.ok => {
                        let ms = report.latency_ms.to_string();
                        let msg = i18n::t_plural(
                            st.locale.get_untracked(),
                            "providers.connected",
                            report.model_count,
                            &[("ms", &ms)],
                        );
                        st.toast(msg, ToastTone::Success);
                    }
                    Ok(report) => {
                        let err = report
                            .error
                            .unwrap_or_else(|| st.t_untracked("providers.connectionFailed"));
                        st.notify_error(st.t_args_untracked(
                            "providers.connectionFailedWith",
                            &[("error", &err)],
                        ));
                    }
                    Err(err) => st.notify_error(err.to_string()),
                }
            });
        };

        let mut conn_rows = view()
            .w_full()
            .flex_col()
            .child(field_row(
                i18n::t(loc, "providers.name"),
                None,
                text_field(
                    move || name.get(),
                    move || i18n::t(locale.get(), "providers.nameLabel"),
                    move |v: &str| name.set(v.to_owned()),
                )
                .w_full(),
            ))
            .child(row_divider())
            .child(choice_row(
                Some("plug"),
                i18n::t(loc, "providers.protocol"),
                None,
                vec![
                    (
                        ProtocolChoice::Anthropic,
                        i18n::t(loc, "providers.protocolAnthropic"),
                    ),
                    (
                        ProtocolChoice::OpenAiChat,
                        i18n::t(loc, "providers.protocolOpenaiChat"),
                    ),
                    (
                        ProtocolChoice::OpenAiResponses,
                        i18n::t(loc, "providers.protocolOpenaiResponses"),
                    ),
                ],
                move || protocol.get(),
                move |next| protocol.set(next),
            ))
            .child(row_divider())
            .child(field_row(
                i18n::t(loc, "providers.baseUrl"),
                None,
                text_field(
                    move || base_url.get(),
                    || "https://api.openai.com/v1".to_owned(),
                    move |v: &str| base_url.set(v.to_owned()),
                )
                .w_full(),
            ))
            .child(row_divider())
            .child(field_row(
                i18n::t(loc, "providers.apiKey"),
                Some(key_hint_text),
                key_controls,
            ))
            .child(row_divider())
            .child(
                view()
                    .px_4()
                    .py_3()
                    .flex_row()
                    .flex_wrap()
                    .items_center()
                    .gap_2()
                    .child(
                        secondary_button(
                            if testing.get() {
                                i18n::t(loc, "common.loading")
                            } else {
                                i18n::t(loc, "providers.saveAndTest")
                            },
                            on_test,
                        )
                        .disabled(testing),
                    ),
            );

        if let Some(ref cur) = ex {
            if !cur.active {
                let st_act = st.clone();
                let pid = cur.id.clone();
                conn_rows = conn_rows.child(row_divider()).child(
                    view()
                        .px_4()
                        .py_3()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .child(
                            view()
                                .flex_col()
                                .gap(px(2.0))
                                .child(
                                    text(i18n::t(loc, "providers.defaultForPool"))
                                        .text_size(px(13.5))
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(theme::text_primary()),
                                )
                                .child(
                                    text(i18n::t(loc, "providers.defaultForPoolDescription"))
                                        .text_size(px(12.0))
                                        .text_color(theme::text_muted()),
                                ),
                        )
                        .child(secondary_button(
                            i18n::t(loc, "providers.setActive"),
                            move || {
                                let s = st_act.clone();
                                let id = pid.clone();
                                spawn(async move {
                                    let node = s.node.clone();
                                    let res = tokio::task::spawn_blocking(move || {
                                        node.set_active_provider(gateway, &id)
                                    })
                                    .await;
                                    match res {
                                        Ok(Ok(())) => {
                                            existing.update(|opt| {
                                                if let Some(v) = opt {
                                                    v.active = true;
                                                }
                                            });
                                            s.bump_settings();
                                            s.refresh_now(false).await;
                                            s.toast(
                                                s.t_untracked("providers.setActiveDone"),
                                                ToastTone::Success,
                                            );
                                        }
                                        Ok(Err(err)) => s.notify_error(err),
                                        Err(err) => s.notify_error(err.to_string()),
                                    }
                                });
                            },
                        )),
                );
            }
        }

        let conn_group = list_group(Some(i18n::t(loc, "providers.connection")), conn_rows, None);

        // 2. Models group (manual add + live fetch + toggle/remove list)
        let add_model_st = st.clone();
        let on_add_model = move || {
            let raw = new_model_id.get_untracked().trim().to_owned();
            if raw.is_empty() {
                return;
            }
            if models.with_untracked(|list| list.iter().any(|m| m.id.eq_ignore_ascii_case(&raw))) {
                add_model_st.toast(
                    add_model_st.t_untracked("providers.modelExists"),
                    ToastTone::Neutral,
                );
                return;
            }
            new_model_id.set(String::new());
            let node = add_model_st.node.clone();
            spawn(async move {
                let id_copy = raw.clone();
                let described =
                    tokio::task::spawn_blocking(move || node.describe_models(&[id_copy]))
                        .await
                        .ok()
                        .and_then(|mut v| v.pop())
                        .unwrap_or_else(|| ModelSpec::from_id(raw));
                models.update(|list| list.push(described));
            });
        };

        let fetch_st = st.clone();
        let fetch_persist = body_persist.clone();
        let on_fetch_models = move || {
            let st = fetch_st.clone();
            let fut = fetch_persist();
            spawn(async move {
                let Some(saved) = fut.await else { return };
                fetching.set(true);
                let node = st.node.clone();
                let pid = saved.id;
                let res =
                    tokio::spawn(async move { node.preview_models(gateway, Some(&pid)).await })
                        .await;
                fetching.set(false);
                match res {
                    Ok(Ok(ids)) if ids.is_empty() => {
                        st.toast(
                            st.t_untracked("providers.noFetchedModels"),
                            ToastTone::Neutral,
                        );
                    }
                    Ok(Ok(ids)) => {
                        fetched_selected.set(Vec::new());
                        fetch_filter.set(String::new());
                        fetched_models.set(Some(ids));
                    }
                    Ok(Err(err)) => st.notify_error(err),
                    Err(err) => st.notify_error(err.to_string()),
                }
            });
        };

        let mut models_col = view().w_full().flex_col().child(
            view()
                .p_4()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap_2()
                .child(
                    text_field(
                        move || new_model_id.get(),
                        move || i18n::t(locale.get(), "providers.addModelPlaceholder"),
                        move |v: &str| new_model_id.set(v.to_owned()),
                    )
                    .flex_1()
                    .min_w(px(180.0)),
                )
                .child(secondary_button(i18n::t(loc, "common.add"), on_add_model))
                .child(
                    secondary_button(
                        if fetching.get() {
                            i18n::t(loc, "providers.fetchingModels")
                        } else {
                            i18n::t(loc, "providers.saveAndFetch")
                        },
                        on_fetch_models,
                    )
                    .disabled(fetching),
                ),
        );

        // Live fetched model picker panel (inline collapsible box when active).
        if let Some(fetched) = fetched_models.get() {
            let query_low = fetch_filter.get().trim().to_ascii_lowercase();
            let visible: Vec<String> = fetched
                .iter()
                .filter(|id| query_low.is_empty() || id.to_ascii_lowercase().contains(&query_low))
                .take(80)
                .cloned()
                .collect();
            let selected_now = fetched_selected.get();
            let sel_count = selected_now.len();
            let all_visible = visible.clone();
            let add_fetched_st = st.clone();

            let mut picker_rows = view().w_full().flex_col().gap_1();
            for mid in visible {
                let checked = selected_now.contains(&mid);
                let already =
                    models.with_untracked(|m| m.iter().any(|x| x.id.eq_ignore_ascii_case(&mid)));
                let mid_click = mid.clone();
                picker_rows = picker_rows.child(
                    button()
                        .w_full()
                        .h(px(32.0))
                        .px_2()
                        .rounded_md()
                        .flex_row()
                        .items_center()
                        .gap_2()
                        .bg(if checked {
                            theme::accent_tint()
                        } else {
                            AdaptiveColor::TRANSPARENT
                        })
                        .hover(|s| s.bg(theme::fill_hover()))
                        .cursor_pointer()
                        .disabled(already)
                        .on_press(move || {
                            fetched_selected.update(|list| {
                                if let Some(pos) = list.iter().position(|x| x == &mid_click) {
                                    list.remove(pos);
                                } else {
                                    list.push(mid_click.clone());
                                }
                            });
                        })
                        .child(
                            text(mid)
                                .text_size(px(12.5))
                                .font_family("monospace")
                                .text_color(if already {
                                    theme::text_muted()
                                } else {
                                    theme::text_primary()
                                })
                                .truncate()
                                .flex_1(),
                        )
                        .child(when(
                            move || checked || already,
                            || theme::icon_colored("check", 14.0, theme::accent()),
                        )),
                );
            }

            models_col = models_col.child(row_divider()).child(
                view()
                    .p_4()
                    .bg(theme::fill())
                    .flex_col()
                    .gap_3()
                    .child(
                        view()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .gap_2()
                            .child(
                                text(i18n::t(loc, "providers.selectModels"))
                                    .text_size(px(13.0))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(theme::text_primary()),
                            )
                            .child(
                                view()
                                    .flex_row()
                                    .gap_2()
                                    .child(secondary_button(
                                        i18n::t(loc, "providers.selectAll"),
                                        move || fetched_selected.set(all_visible.clone()),
                                    ))
                                    .child(secondary_button(
                                        i18n::t(loc, "providers.selectNone"),
                                        move || fetched_selected.set(Vec::new()),
                                    ))
                                    .child(icon_button(
                                        "x",
                                        14.0,
                                        move || i18n::t(locale.get(), "common.close"),
                                        move || fetched_models.set(None),
                                    )),
                            ),
                    )
                    .child(
                        text_field(
                            move || fetch_filter.get(),
                            move || i18n::t(locale.get(), "providers.searchModels"),
                            move |v: &str| fetch_filter.set(v.to_owned()),
                        )
                        .w_full(),
                    )
                    .child(scroll().max_h(px(220.0)).w_full().child(picker_rows))
                    .child(
                        view().flex_row().justify_end().child(
                            primary_button(
                                i18n::t_plural(loc, "providers.addModels", sel_count, &[]),
                                move || {
                                    let chosen = fetched_selected.get_untracked();
                                    if chosen.is_empty() {
                                        return;
                                    }
                                    let node = add_fetched_st.node.clone();
                                    let st_done = add_fetched_st.clone();
                                    fetched_models.set(None);
                                    spawn(async move {
                                        let described = tokio::task::spawn_blocking(move || {
                                            node.describe_models(&chosen)
                                        })
                                        .await
                                        .unwrap_or_default();
                                        let mut added = 0usize;
                                        models.update(|list| {
                                            for mut spec in described {
                                                if !list
                                                    .iter()
                                                    .any(|m| m.id.eq_ignore_ascii_case(&spec.id))
                                                {
                                                    spec.source = "fetched".to_owned();
                                                    list.push(spec);
                                                    added += 1;
                                                }
                                            }
                                        });
                                        if added > 0 {
                                            let msg = i18n::t_plural(
                                                st_done.locale.get_untracked(),
                                                "providers.addedModels",
                                                added,
                                                &[],
                                            );
                                            st_done.toast(msg, ToastTone::Success);
                                        }
                                    });
                                },
                            )
                            .disabled(sel_count == 0),
                        ),
                    ),
            );
        }

        let current_models = models.get();
        if current_models.is_empty() {
            models_col = models_col
                .child(row_divider())
                .child(empty_card(i18n::t(loc, "providers.noModels")));
        } else {
            for (idx, m) in current_models.into_iter().enumerate() {
                let id_toggle = m.id.clone();
                let id_remove = m.id.clone();
                let is_enabled = m.enabled;
                let meta = m
                    .context_window
                    .filter(|&w| w > 0)
                    .map(format_compact_tokens)
                    .unwrap_or_default();
                let label_name = if !m.name.is_empty() && m.name != m.id {
                    format!("{} ({})", m.name, m.id)
                } else {
                    m.id.clone()
                };
                models_col = models_col.child(row_divider()).child(
                    view()
                        .w_full()
                        .px_4()
                        .py_2()
                        .flex_row()
                        .items_center()
                        .gap_3()
                        .child(
                            text(label_name)
                                .text_size(px(13.0))
                                .font_family("monospace")
                                .text_color(theme::text_primary())
                                .truncate()
                                .flex_1(),
                        )
                        .child(when(
                            {
                                let has_meta = !meta.is_empty();
                                move || has_meta
                            },
                            move || pill_badge(meta.clone(), PillTone::Neutral),
                        ))
                        .child(toggle_switch(
                            move || is_enabled,
                            m.id.clone(),
                            move |next| {
                                models.update(|list| {
                                    if let Some(spec) = list.iter_mut().find(|x| x.id == id_toggle)
                                    {
                                        spec.enabled = next;
                                    }
                                });
                            },
                        ))
                        .child(icon_button(
                            "x",
                            14.0,
                            move || i18n::t(locale.get(), "providers.removeModel"),
                            move || {
                                models.update(|list| {
                                    if idx < list.len() && list[idx].id == id_remove {
                                        list.remove(idx);
                                    } else {
                                        list.retain(|x| x.id != id_remove);
                                    }
                                });
                            },
                        )),
                );
            }
        }

        let models_group = list_group(
            Some(i18n::t(loc, "common.model")),
            models_col,
            Some(i18n::t(loc, "providers.modelsFooter")),
        );

        // 3. Advanced group (headers + website + notes)
        let mut hdr_rows = view().w_full().flex_col().gap_2();
        let current_headers = headers.get();
        for (idx, (hk, hv)) in current_headers.into_iter().enumerate() {
            hdr_rows = hdr_rows.child(
                view()
                    .w_full()
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .child(
                        text_field(
                            move || hk.clone(),
                            move || i18n::t(locale.get(), "providers.header"),
                            move |v: &str| {
                                headers.update(|list| {
                                    if let Some(pair) = list.get_mut(idx) {
                                        pair.0 = v.to_owned();
                                    }
                                });
                            },
                        )
                        .flex_1(),
                    )
                    .child(
                        text_field(
                            move || hv.clone(),
                            move || i18n::t(locale.get(), "providers.value"),
                            move |v: &str| {
                                headers.update(|list| {
                                    if let Some(pair) = list.get_mut(idx) {
                                        pair.1 = v.to_owned();
                                    }
                                });
                            },
                        )
                        .flex_1(),
                    )
                    .child(icon_button(
                        "x",
                        14.0,
                        move || i18n::t(locale.get(), "providers.removeHeader"),
                        move || {
                            headers.update(|list| {
                                if idx < list.len() {
                                    list.remove(idx);
                                }
                            });
                        },
                    )),
            );
        }
        hdr_rows = hdr_rows.child(view().self_start().child(secondary_button(
            i18n::t(loc, "providers.addHeader"),
            move || {
                headers.update(|list| list.push((String::new(), String::new())));
            },
        )));

        let adv_rows = view()
            .w_full()
            .flex_col()
            .child(field_row(
                i18n::t(loc, "providers.customHeaders"),
                Some(i18n::t(loc, "providers.headersDescription")),
                hdr_rows,
            ))
            .child(row_divider())
            .child(field_row(
                i18n::t(loc, "providers.website"),
                None,
                text_field(
                    move || website_url.get(),
                    || "https://".to_owned(),
                    move |v: &str| website_url.set(v.to_owned()),
                )
                .w_full(),
            ))
            .child(row_divider())
            .child(field_row(
                i18n::t(loc, "providers.notes"),
                None,
                text_field(
                    move || notes.get(),
                    move || i18n::t(locale.get(), "providers.notesPlaceholder"),
                    move |v: &str| notes.set(v.to_owned()),
                )
                .w_full(),
            ));

        let adv_group = list_group(Some(i18n::t(loc, "providers.advanced")), adv_rows, None);

        let mut page_col = view()
            .w_full()
            .flex_col()
            .gap_5()
            .child(conn_group)
            .child(models_group)
            .child(adv_group);

        // 4. Delete button for existing providers
        if let Some(cur) = ex {
            let st_del = st.clone();
            let pid = cur.id.clone();
            let pname = cur.name.clone();
            page_col = page_col.child(view().self_start().child(danger_ghost_button(
                i18n::t(loc, "common.delete"),
                move || {
                    let s = st_del.clone();
                    let id = pid.clone();
                    let nm = pname.clone();
                    spawn(async move {
                        let answer = alert_dialog()
                            .title(s.t_untracked("providers.deleteTitle"))
                            .description(
                                s.t_args_untracked("providers.deleteMessage", &[("name", &nm)]),
                            )
                            .cancel("cancel", s.t_untracked("common.cancel"))
                            .destructive("delete", s.t_untracked("common.delete"))
                            .show()
                            .await;
                        if answer.ok().and_then(|r| r.action).as_deref() != Some("delete") {
                            return;
                        }
                        let node = s.node.clone();
                        let res =
                            tokio::task::spawn_blocking(move || node.remove_provider(gateway, &id))
                                .await;
                        match res {
                            Ok(Ok(_)) => {
                                s.toast(s.t_untracked("providers.deleted"), ToastTone::Success);
                                s.bump_settings();
                                s.refresh_now(false).await;
                                s.nav.back(wide.get_untracked());
                            }
                            Ok(Err(err)) => s.notify_error(err),
                            Err(err) => s.notify_error(err.to_string()),
                        }
                    });
                },
            )));
        }

        Some(page_col.into_element())
    }));

    let is_new = provider_id.is_none();
    settings_page_shell(
        state,
        move || {
            let loc = locale.get();
            if is_new {
                i18n::t(loc, "providers.new")
            } else {
                let n = name.get();
                if n.is_empty() {
                    i18n::t(loc, "providers.title")
                } else {
                    n
                }
            }
        },
        None,
        Some(i18n::t(locale.get_untracked(), "providers.title")),
        Some(save_action),
        body,
    )
}
