//! Connectors settings: lists plugin-declared connectors, connected accounts,
//! test/disconnect actions, and drives API-key / OAuth2 / custom authorization flows.

use std::{collections::BTreeMap, rc::Rc, time::Duration};

use nsh_base::alert_dialog;
use nsh_core::prelude::*;
use phi_contracts::plugin::{ConnectorCompleteInput, ConnectorConnectView, ConnectorView};

use crate::{
    i18n,
    state::{AppState, ToastTone},
    theme,
    ui::{
        controls::{
            PillTone, danger_ghost_button, pill_badge, primary_button, secondary_button, text_field,
        },
        settings_rows::{empty_card, field_row, list_group, row_divider, settings_page_shell},
    },
};

#[derive(Clone)]
struct ActiveFlow {
    connector: ConnectorView,
    view: ConnectorConnectView,
}

pub fn connectors_section_view(state: Rc<AppState>) -> View {
    let locale = state.locale;
    let boot = state.bootstrap;
    let wide = state.wide;

    let active_flow: Signal<Option<ActiveFlow>> = signal_with(None, SignalEquals::Never);
    let field_values: Signal<BTreeMap<String, String>> =
        signal_with(BTreeMap::new(), SignalEquals::Never);
    let conn_label = signal(String::new());
    let callback_code = signal(String::new());
    let flow_error = signal(String::new());
    let busy = signal(false);

    // Poll OAuth2 attempt status while an OAuth flow is active.
    let poll_state = state.clone();
    set_interval(Duration::from_millis(1500), move || {
        let Some(flow) = active_flow.get_untracked() else {
            return;
        };
        if flow.connector.auth_kind != "oauth2" {
            return;
        }
        let status = poll_state.node.connector_status(&flow.view.attempt_id);
        if status == "connected" {
            active_flow.set(None);
            flow_error.set(String::new());
            callback_code.set(String::new());
            conn_label.set(String::new());
            field_values.set(BTreeMap::new());
            let s = poll_state.clone();
            spawn(async move {
                s.refresh_now(false).await;
                s.toast(
                    s.t_untracked("connectors.connectedToast"),
                    ToastTone::Success,
                );
            });
        } else if let Some(err) = status.strip_prefix("error:") {
            flow_error.set(err.to_owned());
        } else if status == "expired" {
            flow_error.set(poll_state.t_untracked("connectors.attemptExpired"));
        }
    });

    let body_state = state.clone();
    let body = view().w_full().flex_col().gap_5().child(dynamic(move || {
        let loc = locale.get();
        let st = body_state.clone();
        let mut col = view().w_full().flex_col().gap_5();

        // Active connection wizard card (if one is in progress)
        if let Some(flow) = active_flow.get() {
            let mut flow_rows = view().w_full().flex_col();

            if !flow.view.instructions.is_empty() {
                flow_rows = flow_rows
                    .child(
                        view().p_4().child(
                            text(flow.view.instructions.clone())
                                .text_size(px(13.0))
                                .line_height(px(19.0))
                                .text_color(theme::text_secondary()),
                        ),
                    )
                    .child(row_divider());
            }

            if let Some(ref url) = flow.view.url {
                let open_str = url.clone();
                flow_rows = flow_rows
                    .child(field_row(
                        i18n::t(loc, "connectors.authUrl"),
                        None,
                        view()
                            .w_full()
                            .flex_row()
                            .items_center()
                            .gap_2()
                            .child(
                                text(url.clone())
                                    .text_size(px(12.0))
                                    .font_family("monospace")
                                    .text_color(theme::text_muted())
                                    .truncate()
                                    .flex_1(),
                            )
                            .child(secondary_button(
                                i18n::t(loc, "connectors.openAuth"),
                                move || {
                                    let u = open_str.clone();
                                    spawn(async move {
                                        let _ = open_url(u).await;
                                    });
                                },
                            )),
                    ))
                    .child(row_divider());
            }

            flow_rows = flow_rows.child(field_row(
                i18n::t(loc, "connectors.label"),
                Some(i18n::t(loc, "connectors.labelHint")),
                text_field(
                    move || conn_label.get(),
                    move || i18n::t(locale.get(), "connectors.labelPlaceholder"),
                    move |v: &str| conn_label.set(v.to_owned()),
                )
                .w_full(),
            ));

            for field in &flow.view.fields {
                let fkey = field.key.clone();
                let fkey_read = fkey.clone();
                let ph = field.placeholder.clone();
                flow_rows = flow_rows.child(row_divider()).child(field_row(
                    field.label.clone(),
                    None,
                    text_field(
                        move || {
                            field_values
                                .with(|m| m.get(&fkey_read).cloned())
                                .unwrap_or_default()
                        },
                        move || ph.clone(),
                        move |v: &str| {
                            field_values.update(|m| {
                                m.insert(fkey.clone(), v.to_owned());
                            });
                        },
                    )
                    .masked(field.secret)
                    .w_full(),
                ));
            }

            if flow.connector.auth_kind == "oauth2" {
                flow_rows = flow_rows.child(row_divider()).child(field_row(
                    i18n::t(loc, "connectors.pasteCode"),
                    Some(i18n::t(loc, "connectors.pasteCodeHint")),
                    text_field(
                        move || callback_code.get(),
                        || "http://127.0.0.1:...".to_owned(),
                        move |v: &str| callback_code.set(v.to_owned()),
                    )
                    .w_full(),
                ));
            }

            let err_msg = flow_error.get();
            if !err_msg.is_empty() {
                flow_rows = flow_rows.child(row_divider()).child(
                    view().px_4().py_3().bg(theme::danger_tint()).child(
                        text(err_msg)
                            .text_size(px(12.5))
                            .text_color(theme::danger_text()),
                    ),
                );
            }

            let st_done = st.clone();
            let flow_submit = flow.clone();
            flow_rows = flow_rows.child(row_divider()).child(
                view()
                    .px_4()
                    .py_3()
                    .flex_row()
                    .items_center()
                    .justify_end()
                    .gap_2()
                    .child(secondary_button(i18n::t(loc, "common.cancel"), move || {
                        active_flow.set(None);
                        flow_error.set(String::new());
                    }))
                    .child(
                        primary_button(i18n::t(loc, "connectors.finishConnect"), move || {
                            let s = st_done.clone();
                            let input = ConnectorCompleteInput {
                                plugin_id: flow_submit.connector.plugin_id.clone(),
                                connector_id: flow_submit.connector.id.clone(),
                                attempt_id: flow_submit.view.attempt_id.clone(),
                                code: Some(callback_code.get_untracked().trim().to_owned())
                                    .filter(|c| !c.is_empty()),
                                fields: field_values.get_untracked(),
                                label: Some(conn_label.get_untracked().trim().to_owned())
                                    .filter(|l| !l.is_empty()),
                            };
                            spawn(async move {
                                busy.set(true);
                                let node = s.node.clone();
                                let res =
                                    tokio::spawn(
                                        async move { node.connector_complete(input).await },
                                    )
                                    .await;
                                busy.set(false);
                                match res {
                                    Ok(Ok(())) => {
                                        active_flow.set(None);
                                        flow_error.set(String::new());
                                        callback_code.set(String::new());
                                        conn_label.set(String::new());
                                        field_values.set(BTreeMap::new());
                                        s.refresh_now(false).await;
                                        s.toast(
                                            s.t_untracked("connectors.connectedToast"),
                                            ToastTone::Success,
                                        );
                                    }
                                    Ok(Err(err)) => flow_error.set(err),
                                    Err(err) => flow_error.set(err.to_string()),
                                }
                            });
                        })
                        .disabled(busy),
                    ),
            );

            let flow_title = i18n::t_args(
                loc,
                "connectors.connectTitle",
                &[("name", &flow.connector.name)],
            );
            col = col.child(list_group(Some(flow_title), flow_rows, None));
        }

        // Declared connectors list
        let connectors = boot.with(|b| b.connectors.clone());
        if connectors.is_empty() {
            col = col.child(list_group(
                None,
                empty_card(i18n::t(loc, "connectors.empty")),
                None,
            ));
            return Some(col.into_element());
        }

        for conn in connectors {
            let auth_lbl = match conn.auth_kind.as_str() {
                "oauth2" => i18n::t(loc, "connectors.authOAuth"),
                "api_key" => i18n::t(loc, "connectors.authApiKey"),
                _ => i18n::t(loc, "connectors.authCustom"),
            };

            let st_begin = st.clone();
            let conn_begin = conn.clone();
            let mut card_rows = view().w_full().flex_col().child(
                view()
                    .w_full()
                    .p_4()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .gap_3()
                    .child(
                        view()
                            .flex_col()
                            .gap_1()
                            .flex_1()
                            .min_w_0()
                            .child(
                                view()
                                    .flex_row()
                                    .items_center()
                                    .gap_2()
                                    .child(
                                        text(conn.name.clone())
                                            .text_size(px(14.5))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(theme::text_primary()),
                                    )
                                    .child(pill_badge(auth_lbl, PillTone::Neutral)),
                            )
                            .child(
                                text(if conn.description.is_empty() {
                                    conn.plugin_name.clone()
                                } else {
                                    format!("{} · {}", conn.plugin_name, conn.description)
                                })
                                .text_size(px(12.5))
                                .text_color(theme::text_muted()),
                            ),
                    )
                    .child(
                        primary_button(i18n::t(loc, "connectors.add"), move || {
                            let s = st_begin.clone();
                            let c = conn_begin.clone();
                            spawn(async move {
                                busy.set(true);
                                let node = s.node.clone();
                                let pid = c.plugin_id.clone();
                                let cid = c.id.clone();
                                let res = tokio::spawn(async move {
                                    node.connector_begin(&pid, &cid, None).await
                                })
                                .await;
                                busy.set(false);
                                match res {
                                    Ok(Ok(view_data)) => {
                                        let mut init_fields = BTreeMap::new();
                                        for f in &view_data.fields {
                                            init_fields.insert(f.key.clone(), String::new());
                                        }
                                        field_values.set(init_fields);
                                        callback_code.set(String::new());
                                        conn_label.set(String::new());
                                        flow_error.set(String::new());
                                        active_flow.set(Some(ActiveFlow {
                                            connector: c,
                                            view: view_data,
                                        }));
                                    }
                                    Ok(Err(err)) => s.notify_error(err),
                                    Err(err) => s.notify_error(err.to_string()),
                                }
                            });
                        })
                        .disabled(busy),
                    ),
            );

            if conn.connections.is_empty() {
                card_rows = card_rows.child(row_divider()).child(
                    view().px_4().py_3().child(
                        text(i18n::t(loc, "connectors.notConnected"))
                            .text_size(px(12.5))
                            .text_color(theme::text_muted()),
                    ),
                );
            } else {
                for instance in &conn.connections {
                    let st_test = st.clone();
                    let st_disc = st.clone();
                    let pid_t = conn.plugin_id.clone();
                    let cid_t = conn.id.clone();
                    let iid_t = instance.id.clone();
                    let pid_d = conn.plugin_id.clone();
                    let iid_d = instance.id.clone();
                    let cname_d = conn.name.clone();
                    let ilabel_d = if instance.label.is_empty() {
                        instance.account.clone()
                    } else {
                        instance.label.clone()
                    };

                    let status_tone = match instance.status.as_str() {
                        "connected" => PillTone::Success,
                        "expired" => PillTone::Warning,
                        _ => PillTone::Danger,
                    };

                    card_rows = card_rows.child(row_divider()).child(
                        view()
                            .w_full()
                            .px_4()
                            .py_3()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .gap_3()
                            .child(
                                view()
                                    .flex_col()
                                    .gap(px(2.0))
                                    .flex_1()
                                    .min_w_0()
                                    .child(
                                        view()
                                            .flex_row()
                                            .items_center()
                                            .gap_2()
                                            .child(
                                                text(ilabel_d.clone())
                                                    .text_size(px(13.5))
                                                    .font_weight(FontWeight::MEDIUM)
                                                    .text_color(theme::text_primary())
                                                    .truncate(),
                                            )
                                            .child(pill_badge(
                                                instance.status.clone(),
                                                status_tone,
                                            )),
                                    )
                                    .child(
                                        text(instance.account.clone())
                                            .text_size(px(12.0))
                                            .text_color(theme::text_muted())
                                            .truncate(),
                                    ),
                            )
                            .child(
                                view()
                                    .flex_row()
                                    .items_center()
                                    .gap_2()
                                    .child(secondary_button(
                                        i18n::t(loc, "common.test"),
                                        move || {
                                            let s = st_test.clone();
                                            let pid = pid_t.clone();
                                            let cid = cid_t.clone();
                                            let iid = iid_t.clone();
                                            spawn(async move {
                                                let node = s.node.clone();
                                                let res = tokio::spawn(async move {
                                                    node.connector_test(&pid, &cid, &iid).await
                                                })
                                                .await;
                                                match res {
                                                    Ok(Ok(msg)) => s.toast(
                                                        msg.unwrap_or_else(|| {
                                                            s.t_untracked("connectors.testOk")
                                                        }),
                                                        ToastTone::Success,
                                                    ),
                                                    Ok(Err(err)) => s.notify_error(err),
                                                    Err(err) => s.notify_error(err.to_string()),
                                                }
                                            });
                                        },
                                    ))
                                    .child(danger_ghost_button(
                                        i18n::t(loc, "connectors.disconnect"),
                                        move || {
                                            let s = st_disc.clone();
                                            let pid = pid_d.clone();
                                            let iid = iid_d.clone();
                                            let nm = cname_d.clone();
                                            let lbl = ilabel_d.clone();
                                            spawn(async move {
                                                let answer = alert_dialog()
                                                    .title(
                                                        s.t_untracked("connectors.disconnectTitle"),
                                                    )
                                                    .description(s.t_args_untracked(
                                                        "connectors.disconnectMessage",
                                                        &[("label", &lbl), ("name", &nm)],
                                                    ))
                                                    .cancel(
                                                        "cancel",
                                                        s.t_untracked("common.cancel"),
                                                    )
                                                    .destructive(
                                                        "disconnect",
                                                        s.t_untracked("connectors.disconnect"),
                                                    )
                                                    .show()
                                                    .await;
                                                if answer.ok().and_then(|r| r.action).as_deref()
                                                    != Some("disconnect")
                                                {
                                                    return;
                                                }
                                                let node = s.node.clone();
                                                let res = tokio::spawn(async move {
                                                    node.connector_disconnect(&pid, &iid).await
                                                })
                                                .await;
                                                match res {
                                                    Ok(Ok(_)) => {
                                                        s.toast(
                                                            s.t_untracked(
                                                                "connectors.disconnected",
                                                            ),
                                                            ToastTone::Success,
                                                        );
                                                        s.refresh_now(false).await;
                                                    }
                                                    Ok(Err(err)) => s.notify_error(err),
                                                    Err(err) => s.notify_error(err.to_string()),
                                                }
                                            });
                                        },
                                    )),
                            ),
                    );
                }
            }

            col = col.child(list_group(None, card_rows, None));
        }

        Some(col.into_element())
    }));

    let back_lbl =
        (!wide.get_untracked()).then(|| i18n::t(locale.get_untracked(), "settings.title"));
    settings_page_shell(
        state,
        move || i18n::t(locale.get(), "connectors.title"),
        Some(i18n::t(locale.get_untracked(), "connectors.description")),
        back_lbl,
        None,
        body,
    )
}
