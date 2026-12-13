//! Plugins settings: catalog list (enable/disable, install from folder) and
//! plugin detail inspector (trust consent, permissions, config editor, skills,
//! tools, hooks, uninstall).

use std::{collections::BTreeMap, rc::Rc};

use nsh_base::alert_dialog;
use nsh_core::{file_dialog::OpenDialog, prelude::*};
use phi_contracts::plugin::PluginDetailView;
use serde_json::Value;

use crate::{
    i18n::{self, capability_label},
    state::{AppState, ToastTone},
    theme,
    ui::{
        controls::{PillTone, danger_ghost_button, pill_badge, primary_button, text_field},
        settings_rows::{
            choice_row, empty_card, field_row, info_row, list_group, nav_row, row_divider,
            settings_page_shell, switch_row,
        },
    },
};

pub fn plugins_section_view(state: Rc<AppState>) -> View {
    let locale = state.locale;
    let boot = state.bootstrap;
    let wide = state.wide;
    let busy = signal(false);

    let install_action = os().is_desktop().then(|| {
        let st = state.clone();
        primary_button(
            move || i18n::t(locale.get(), "plugins.install"),
            move || {
                if busy.get_untracked() {
                    return;
                }
                let s = st.clone();
                spawn(async move {
                    let picked =
                        pick_paths(OpenDialog::folders().title(s.t_untracked("plugins.install")))
                            .await;
                    let Ok(Some(paths)) = picked else { return };
                    let Some(folder) = paths.into_iter().next() else {
                        return;
                    };
                    busy.set(true);
                    let node = s.node.clone();
                    let path_str = folder.to_string_lossy().into_owned();
                    let res =
                        tokio::spawn(async move { node.plugin_install(&path_str).await }).await;
                    busy.set(false);
                    match res {
                        Ok(Ok(installed)) => {
                            s.toast(
                                s.t_args_untracked(
                                    "plugins.installed",
                                    &[("name", &installed.name)],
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
        )
        .disabled(busy)
        .into_element()
    });

    let body_state = state.clone();
    let body = view().w_full().flex_col().gap_5().child(dynamic(move || {
        let loc = locale.get();
        let plugins = boot.with(|b| b.plugins.clone());
        if plugins.is_empty() {
            return Some(
                list_group(
                    Some(i18n::t(loc, "plugins.installedGroup")),
                    empty_card(i18n::t(loc, "plugins.empty")),
                    None,
                )
                .into_element(),
            );
        }

        let mut rows = view().w_full().flex_col();
        for (idx, plugin) in plugins.into_iter().enumerate() {
            if idx > 0 {
                rows = rows.child(row_divider());
            }
            let pid_nav = plugin.id.clone();
            let pid_toggle = plugin.id.clone();
            let st_nav = body_state.clone();
            let st_toggle = body_state.clone();
            let enabled = plugin.enabled;
            let is_invalid = plugin.status == "invalid";

            let mut badges = view().flex_row().items_center().gap_2();
            if !plugin.version.is_empty() {
                badges = badges.child(
                    text(plugin.version.clone())
                        .text_size(px(11.5))
                        .font_family("monospace")
                        .text_color(theme::text_muted()),
                );
            }
            if plugin.builtin {
                badges = badges.child(pill_badge(
                    i18n::t(loc, "plugins.builtin"),
                    PillTone::Neutral,
                ));
            }
            if plugin.status == "running" {
                badges = badges.child(pill_badge(
                    i18n::t(loc, "plugins.statusRunning"),
                    PillTone::Success,
                ));
            } else if plugin.status == "error" || is_invalid {
                badges = badges.child(pill_badge(i18n::t(loc, "status.failed"), PillTone::Danger));
            }

            let desc = if !plugin.description.is_empty() {
                plugin.description.clone()
            } else if let Some(ref author) = plugin.author {
                i18n::t_args(loc, "plugins.by", &[("author", author)])
            } else {
                String::new()
            };

            let mut block = view().w_full().flex_col().child(nav_row(
                Some("blocks"),
                plugin.name.clone(),
                (!desc.is_empty()).then_some(desc),
                Some(badges.into_element()),
                move || st_nav.nav.open_plugin(pid_nav.clone()),
            ));

            if !plugin.capabilities.is_empty() {
                let mut caps = view().px_4().pb_2().flex_row().flex_wrap().gap_1();
                for cap in &plugin.capabilities {
                    caps = caps.child(pill_badge(capability_label(loc, cap), PillTone::Neutral));
                }
                block = block.child(caps);
            }

            if !is_invalid {
                let hint = if plugin.has_code {
                    i18n::t(loc, "plugins.enabledCodeHint")
                } else {
                    i18n::t(loc, "plugins.enabledHint")
                };
                block = block.child(switch_row(
                    None,
                    i18n::t(loc, "plugins.enabled"),
                    Some(hint),
                    move || enabled,
                    move |next| {
                        let s = st_toggle.clone();
                        let id = pid_toggle.clone();
                        spawn(async move {
                            busy.set(true);
                            let node = s.node.clone();
                            let res = tokio::task::spawn_blocking(move || {
                                node.plugin_set_enabled(&id, next)
                            })
                            .await;
                            busy.set(false);
                            match res {
                                Ok(Ok(_)) => s.refresh_now(false).await,
                                Ok(Err(err)) => s.notify_error(err),
                                Err(err) => s.notify_error(err.to_string()),
                            }
                        });
                    },
                ));
            }

            if let Some(err) = plugin.error {
                block = block.child(
                    view().px_4().pb_3().child(
                        text(err)
                            .text_size(px(12.0))
                            .text_color(theme::danger_text()),
                    ),
                );
            }

            rows = rows.child(block);
        }

        Some(list_group(Some(i18n::t(loc, "plugins.installedGroup")), rows, None).into_element())
    }));

    let back_lbl =
        (!wide.get_untracked()).then(|| i18n::t(locale.get_untracked(), "settings.title"));
    settings_page_shell(
        state,
        move || i18n::t(locale.get(), "plugins.title"),
        Some(i18n::t(locale.get_untracked(), "plugins.description")),
        back_lbl,
        install_action,
        body,
    )
}

pub fn plugin_detail_view(state: Rc<AppState>, plugin_id: String) -> View {
    let locale = state.locale;
    let wide = state.wide;
    let detail: Signal<Option<PluginDetailView>> = signal_with(None, SignalEquals::Never);
    let config_draft: Signal<BTreeMap<String, Value>> =
        signal_with(BTreeMap::new(), SignalEquals::Never);
    let loading = signal(true);
    let busy = signal(false);

    let reload = {
        let node = state.node.clone();
        let pid = plugin_id.clone();
        move || {
            let node = node.clone();
            let pid = pid.clone();
            spawn(async move {
                let loaded = tokio::task::spawn_blocking(move || node.plugin_detail(&pid))
                    .await
                    .ok()
                    .flatten();
                if let Some(ref d) = loaded {
                    config_draft.set(d.config_values.clone());
                }
                detail.set(loaded);
                loading.set(false);
            });
        }
    };
    reload();

    let body_state = state.clone();
    let body_reload = reload.clone();
    let body = view().w_full().flex_col().gap_5().child(dynamic(move || {
        let loc = locale.get();
        if loading.get() {
            return Some(empty_card(i18n::t(loc, "common.loading")).into_element());
        }
        let Some(d) = detail.get() else {
            return Some(empty_card(i18n::t(loc, "common.noResultRecorded")).into_element());
        };
        let st = body_state.clone();
        let pid = d.summary.id.clone();

        // 1. Control group (enabled + trust)
        let st_en = st.clone();
        let rl_en = body_reload.clone();
        let pid_en = pid.clone();
        let is_enabled = d.summary.enabled;

        let st_tr = st.clone();
        let rl_tr = body_reload.clone();
        let pid_tr = pid.clone();
        let pname_tr = d.summary.name.clone();
        let is_trusted = d.summary.trusted;

        let mut control_rows = view().w_full().flex_col().child(switch_row(
            None,
            i18n::t(loc, "plugins.enabled"),
            Some(i18n::t(
                loc,
                if d.summary.has_code {
                    "plugins.enabledCodeHint"
                } else {
                    "plugins.enabledHint"
                },
            )),
            move || is_enabled,
            move |next| {
                let s = st_en.clone();
                let rl = rl_en.clone();
                let id = pid_en.clone();
                spawn(async move {
                    busy.set(true);
                    let node = s.node.clone();
                    let res =
                        tokio::task::spawn_blocking(move || node.plugin_set_enabled(&id, next))
                            .await;
                    busy.set(false);
                    match res {
                        Ok(Ok(_)) => {
                            s.refresh_now(false).await;
                            rl();
                        }
                        Ok(Err(err)) => s.notify_error(err),
                        Err(err) => s.notify_error(err.to_string()),
                    }
                });
            },
        ));

        if !d.summary.builtin {
            control_rows = control_rows.child(row_divider()).child(switch_row(
                Some("shield-check"),
                i18n::t(loc, "plugins.trust"),
                Some(i18n::t(
                    loc,
                    if is_trusted {
                        "plugins.trustedHint"
                    } else {
                        "plugins.untrustedHint"
                    },
                )),
                move || is_trusted,
                move |next| {
                    let s = st_tr.clone();
                    let rl = rl_tr.clone();
                    let id = pid_tr.clone();
                    let nm = pname_tr.clone();
                    spawn(async move {
                        if next {
                            let answer = alert_dialog()
                                .title(s.t_untracked("plugins.trustTitle"))
                                .description(
                                    s.t_args_untracked("plugins.trustMessage", &[("name", &nm)]),
                                )
                                .cancel("cancel", s.t_untracked("common.cancel"))
                                .action("trust", s.t_untracked("plugins.trustConfirm"))
                                .show()
                                .await;
                            if answer.ok().and_then(|r| r.action).as_deref() != Some("trust") {
                                return;
                            }
                        }
                        busy.set(true);
                        let node = s.node.clone();
                        let res =
                            tokio::task::spawn_blocking(move || node.plugin_set_trusted(&id, next))
                                .await;
                        busy.set(false);
                        match res {
                            Ok(Ok(_)) => {
                                s.refresh_now(false).await;
                                rl();
                            }
                            Ok(Err(err)) => s.notify_error(err),
                            Err(err) => s.notify_error(err.to_string()),
                        }
                    });
                },
            ));
        }

        let mut col = view().w_full().flex_col().gap_5().child(list_group(
            Some(i18n::t(loc, "plugins.control")),
            control_rows,
            None,
        ));

        // 2. Config fields (if plugin defines configuration)
        if !d.config.is_empty() {
            let mut cfg_rows = view().w_full().flex_col();
            for (idx, field) in d.config.iter().enumerate() {
                if idx > 0 {
                    cfg_rows = cfg_rows.child(row_divider());
                }
                let fkey = field.key.clone();
                let current_val = config_draft
                    .with(|map| map.get(&fkey).cloned())
                    .unwrap_or_else(|| field.default.clone());

                match field.field_type.as_str() {
                    "boolean" => {
                        let checked = current_val.as_bool().unwrap_or(false);
                        let k = fkey.clone();
                        cfg_rows = cfg_rows.child(switch_row(
                            None,
                            field.label.clone(),
                            (!field.description.is_empty()).then(|| field.description.clone()),
                            move || checked,
                            move |next| {
                                config_draft.update(|m| {
                                    m.insert(k.clone(), Value::Bool(next));
                                });
                            },
                        ));
                    }
                    "select" if !field.options.is_empty() => {
                        let cur_s = current_val.as_str().unwrap_or("").to_owned();
                        let opts: Vec<(usize, String)> = field
                            .options
                            .iter()
                            .enumerate()
                            .map(|(i, o)| (i, o.label.clone()))
                            .collect();
                        let vals: Vec<String> =
                            field.options.iter().map(|o| o.value.clone()).collect();
                        let cur_idx = vals.iter().position(|v| v == &cur_s).unwrap_or(0);
                        let k = fkey.clone();
                        cfg_rows = cfg_rows.child(choice_row(
                            None,
                            field.label.clone(),
                            (!field.description.is_empty()).then(|| field.description.clone()),
                            opts,
                            move || cur_idx,
                            move |idx| {
                                if let Some(val) = vals.get(idx) {
                                    config_draft.update(|m| {
                                        m.insert(k.clone(), Value::String(val.clone()));
                                    });
                                }
                            },
                        ));
                    }
                    other => {
                        let is_secret = other == "secret";
                        let is_num = other == "number";
                        let cur_str = match &current_val {
                            Value::String(s) => s.clone(),
                            Value::Number(n) => n.to_string(),
                            Value::Null => String::new(),
                            v => v.to_string(),
                        };
                        let ph = field.placeholder.clone();
                        let k = fkey.clone();
                        cfg_rows = cfg_rows.child(field_row(
                            field.label.clone(),
                            (!field.description.is_empty()).then(|| field.description.clone()),
                            text_field(
                                move || cur_str.clone(),
                                move || ph.clone(),
                                move |v: &str| {
                                    let val = if is_num {
                                        v.trim()
                                            .parse::<f64>()
                                            .ok()
                                            .and_then(serde_json::Number::from_f64)
                                            .map(Value::Number)
                                            .unwrap_or_else(|| Value::String(v.to_owned()))
                                    } else {
                                        Value::String(v.to_owned())
                                    };
                                    config_draft.update(|m| {
                                        m.insert(k.clone(), val);
                                    });
                                },
                            )
                            .masked(is_secret)
                            .w_full(),
                        ));
                    }
                }
            }

            let st_save_cfg = st.clone();
            let pid_cfg = pid.clone();
            cfg_rows = cfg_rows.child(row_divider()).child(
                view().px_4().py_3().flex_row().justify_end().child(
                    primary_button(i18n::t(loc, "common.save"), move || {
                        let s = st_save_cfg.clone();
                        let id = pid_cfg.clone();
                        let values = config_draft.get_untracked();
                        spawn(async move {
                            busy.set(true);
                            let node = s.node.clone();
                            let res = tokio::task::spawn_blocking(move || {
                                node.plugin_set_config(&id, values)
                            })
                            .await;
                            busy.set(false);
                            match res {
                                Ok(Ok(_)) => {
                                    s.toast(
                                        s.t_untracked("plugins.configSaved"),
                                        ToastTone::Success,
                                    );
                                    s.refresh_now(false).await;
                                }
                                Ok(Err(err)) => s.notify_error(err),
                                Err(err) => s.notify_error(err.to_string()),
                            }
                        });
                    })
                    .disabled(busy),
                ),
            );

            col = col.child(list_group(
                Some(i18n::t(loc, "plugins.settings")),
                cfg_rows,
                None,
            ));
        }

        // 3. Permissions, Skills, Tools, Hooks
        if !d.summary.permissions.is_empty() {
            let mut perms = view().p_4().flex_row().flex_wrap().gap_2();
            for p in &d.summary.permissions {
                perms = perms.child(pill_badge(p.clone(), PillTone::Warning));
            }
            col = col.child(list_group(
                Some(i18n::t(loc, "plugins.permissions")),
                perms,
                None,
            ));
        }

        if !d.skills.is_empty() {
            let mut sk = view().w_full().flex_col();
            for (idx, skill) in d.skills.iter().enumerate() {
                if idx > 0 {
                    sk = sk.child(row_divider());
                }
                sk = sk.child(info_row(
                    Some("sparkles"),
                    format!("/{}", skill.name),
                    skill.description.clone(),
                    None,
                ));
            }
            col = col.child(list_group(Some(i18n::t(loc, "plugins.skills")), sk, None));
        }

        if !d.tools.is_empty() {
            let mut tl = view().w_full().flex_col();
            for (idx, tool) in d.tools.iter().enumerate() {
                if idx > 0 {
                    tl = tl.child(row_divider());
                }
                tl = tl.child(info_row(
                    Some("terminal"),
                    tool.name.clone(),
                    tool.description.clone(),
                    None,
                ));
            }
            col = col.child(list_group(Some(i18n::t(loc, "plugins.tools")), tl, None));
        }

        // 4. About group
        let mut about = view()
            .w_full()
            .flex_col()
            .child(info_row(
                None,
                i18n::t(loc, "plugins.version"),
                d.summary.version.clone(),
                None,
            ))
            .child(row_divider())
            .child(info_row(
                None,
                i18n::t(loc, "plugins.apiVersion"),
                d.summary.api_version.to_string(),
                None,
            ))
            .child(row_divider())
            .child(info_row(
                None,
                i18n::t(loc, "plugins.source"),
                i18n::t(
                    loc,
                    if d.summary.builtin {
                        "plugins.builtin"
                    } else {
                        "plugins.thirdParty"
                    },
                ),
                None,
            ));
        if let Some(ref dir) = d.install_dir {
            about = about.child(row_divider()).child(info_row(
                None,
                i18n::t(loc, "plugins.installDir"),
                dir.clone(),
                None,
            ));
        }
        col = col.child(list_group(Some(i18n::t(loc, "plugins.about")), about, None));

        // 5. Uninstall (non-builtin only)
        if !d.summary.builtin {
            let st_un = st.clone();
            let pid_un = pid.clone();
            let pname_un = d.summary.name.clone();
            col = col.child(view().self_start().child(danger_ghost_button(
                i18n::t(loc, "plugins.uninstall"),
                move || {
                    let s = st_un.clone();
                    let id = pid_un.clone();
                    let nm = pname_un.clone();
                    spawn(async move {
                        let answer = alert_dialog()
                            .title(s.t_untracked("plugins.uninstallTitle"))
                            .description(
                                s.t_args_untracked("plugins.uninstallMessage", &[("name", &nm)]),
                            )
                            .cancel("cancel", s.t_untracked("common.cancel"))
                            .destructive("uninstall", s.t_untracked("plugins.uninstall"))
                            .show()
                            .await;
                        if answer.ok().and_then(|r| r.action).as_deref() != Some("uninstall") {
                            return;
                        }
                        let node = s.node.clone();
                        let res =
                            tokio::spawn(async move { node.plugin_uninstall(&id).await }).await;
                        match res {
                            Ok(Ok(_)) => {
                                s.toast(
                                    s.t_args_untracked("plugins.uninstalled", &[("name", &nm)]),
                                    ToastTone::Success,
                                );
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

        Some(col.into_element())
    }));

    let fallback_id = plugin_id;
    settings_page_shell(
        state,
        move || {
            detail.with(|d| {
                d.as_ref()
                    .map(|v| v.summary.name.clone())
                    .unwrap_or_else(|| fallback_id.clone())
            })
        },
        None,
        Some(i18n::t(locale.get_untracked(), "plugins.title")),
        None,
        body,
    )
}
