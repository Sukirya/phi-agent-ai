//! General settings: appearance, language, send shortcut, tool approval mode,
//! workspace folder selection, and node/data-directory information.

use std::rc::Rc;

use nsh_base::alert_dialog;
use nsh_core::{file_dialog::OpenDialog, prelude::*};

use crate::{
    i18n::{self, platform_label},
    state::{AppState, ToastTone},
    theme,
    ui::{
        controls::{primary_button, secondary_button, text_field},
        settings_rows::{
            choice_row, field_row, info_row, list_group, row_divider, settings_page_shell,
        },
    },
};

#[derive(Clone, Copy, PartialEq, Eq)]
enum ThemeChoice {
    System,
    Light,
    Dark,
}

impl ThemeChoice {
    fn from_str(s: &str) -> Self {
        match s {
            "light" => Self::Light,
            "dark" => Self::Dark,
            _ => Self::System,
        }
    }
    fn as_str(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::Light => "light",
            Self::Dark => "dark",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum LangChoice {
    Zh,
    En,
}

impl LangChoice {
    fn as_str(self) -> &'static str {
        match self {
            Self::Zh => "zh-CN",
            Self::En => "en",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum SendKeyChoice {
    Enter,
    ModEnter,
}

impl SendKeyChoice {
    fn as_str(self) -> &'static str {
        match self {
            Self::Enter => "enter",
            Self::ModEnter => "mod_enter",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ApprovalChoice {
    Standard,
    FullAccess,
}

impl ApprovalChoice {
    fn as_str(self) -> &'static str {
        match self {
            Self::Standard => "standard",
            Self::FullAccess => "full_access",
        }
    }
}

pub fn general_section_view(state: Rc<AppState>) -> View {
    let locale = state.locale;
    let boot = state.bootstrap;
    let wide = state.wide;

    let workspace_draft = signal(boot.with_untracked(|b| b.workspace.clone().unwrap_or_default()));
    let saving_workspace = signal(false);

    let body_state = state.clone();
    let body = view().w_full().flex_col().gap_5().child(dynamic(move || {
        let loc = locale.get();
        let st = body_state.clone();
        let current_theme = boot.with(|b| ThemeChoice::from_str(&b.preferences.theme));
        let current_lang = if loc >= 1 {
            LangChoice::Zh
        } else {
            LangChoice::En
        };
        let current_send = boot.with(|b| {
            if b.preferences.send_key == "mod_enter" {
                SendKeyChoice::ModEnter
            } else {
                SendKeyChoice::Enter
            }
        });
        let current_approval = boot.with(|b| {
            if b.preferences.approval_mode == "full_access" {
                ApprovalChoice::FullAccess
            } else {
                ApprovalChoice::Standard
            }
        });

        // 1. Interface card
        let st_theme = st.clone();
        let st_lang = st.clone();
        let st_send = st.clone();

        let mut iface_rows = view()
            .w_full()
            .flex_col()
            .child(choice_row(
                Some("sun-moon"),
                i18n::t(loc, "settings.appearance"),
                Some(i18n::t(loc, "settings.appearanceDescription")),
                vec![
                    (
                        ThemeChoice::System,
                        i18n::t(loc, "settings.appearanceSystem"),
                    ),
                    (ThemeChoice::Light, i18n::t(loc, "settings.appearanceLight")),
                    (ThemeChoice::Dark, i18n::t(loc, "settings.appearanceDark")),
                ],
                move || current_theme,
                move |next| {
                    let s = st_theme.clone();
                    theme::apply_appearance(next.as_str());
                    spawn(async move {
                        let node = s.node.clone();
                        let val = next.as_str().to_owned();
                        let res = tokio::task::spawn_blocking(move || node.set_theme(&val)).await;
                        match res {
                            Ok(Ok(_)) => s.refresh_now(false).await,
                            Ok(Err(err)) => s.notify_error(err),
                            Err(err) => s.notify_error(err.to_string()),
                        }
                    });
                },
            ))
            .child(row_divider())
            .child(choice_row(
                Some("languages"),
                i18n::t(loc, "settings.language"),
                Some(i18n::t(loc, "settings.languageDescription")),
                vec![
                    (LangChoice::Zh, i18n::t(loc, "settings.languageChinese")),
                    (LangChoice::En, "English".to_owned()),
                ],
                move || current_lang,
                move |next| {
                    let s = st_lang.clone();
                    spawn(async move {
                        let node = s.node.clone();
                        let code = next.as_str().to_owned();
                        let res =
                            tokio::task::spawn_blocking(move || node.set_language(&code)).await;
                        match res {
                            Ok(Ok(_)) => s.refresh_now(false).await,
                            Ok(Err(err)) => s.notify_error(err),
                            Err(err) => s.notify_error(err.to_string()),
                        }
                    });
                },
            ));

        if os().is_desktop() {
            let mod_label = if apple_keys() {
                "⌘ + Enter".to_owned()
            } else {
                "Ctrl + Enter".to_owned()
            };
            iface_rows = iface_rows.child(row_divider()).child(choice_row(
                Some("corner-down-left"),
                i18n::t(loc, "settings.sendWith"),
                Some(i18n::t(loc, "settings.sendWithDescription")),
                vec![
                    (SendKeyChoice::Enter, "Enter".to_owned()),
                    (SendKeyChoice::ModEnter, mod_label),
                ],
                move || current_send,
                move |next| {
                    let s = st_send.clone();
                    spawn(async move {
                        let node = s.node.clone();
                        let val = next.as_str().to_owned();
                        let res =
                            tokio::task::spawn_blocking(move || node.set_send_key(&val)).await;
                        match res {
                            Ok(Ok(_)) => s.refresh_now(false).await,
                            Ok(Err(err)) => s.notify_error(err),
                            Err(err) => s.notify_error(err.to_string()),
                        }
                    });
                },
            ));
        }

        let iface_group = list_group(Some(i18n::t(loc, "settings.interface")), iface_rows, None);

        // 2. Approvals card
        let st_appr = st.clone();
        let approval_note = if current_approval == ApprovalChoice::FullAccess {
            i18n::t(loc, "settings.approvalFullAccessNote")
        } else {
            i18n::t(loc, "settings.approvalStandardNote")
        };
        let approval_group = list_group(
            Some(i18n::t(loc, "settings.approvals")),
            choice_row(
                Some("shield-check"),
                i18n::t(loc, "settings.approvalMode"),
                Some(i18n::t(loc, "settings.approvalDescription")),
                vec![
                    (
                        ApprovalChoice::Standard,
                        i18n::t(loc, "settings.approvalStandard"),
                    ),
                    (
                        ApprovalChoice::FullAccess,
                        i18n::t(loc, "settings.approvalFullAccess"),
                    ),
                ],
                move || current_approval,
                move |next| {
                    if next == current_approval {
                        return;
                    }
                    let s = st_appr.clone();
                    spawn(async move {
                        if next == ApprovalChoice::FullAccess {
                            let answer = alert_dialog()
                                .title(s.t_untracked("settings.approvalConfirmTitle"))
                                .description(s.t_untracked("settings.approvalConfirmMessage"))
                                .cancel("cancel", s.t_untracked("common.cancel"))
                                .destructive(
                                    "enable",
                                    s.t_untracked("settings.approvalConfirmAction"),
                                )
                                .show()
                                .await;
                            if answer.ok().and_then(|r| r.action).as_deref() != Some("enable") {
                                return;
                            }
                        }
                        let node = s.node.clone();
                        let val = next.as_str().to_owned();
                        let res =
                            tokio::task::spawn_blocking(move || node.set_approval_mode(&val)).await;
                        match res {
                            Ok(Ok(_)) => s.refresh_now(false).await,
                            Ok(Err(err)) => s.notify_error(err),
                            Err(err) => s.notify_error(err.to_string()),
                        }
                    });
                },
            ),
            Some(approval_note),
        );

        // 3. Workspace card
        let st_ws_save = st.clone();
        let st_ws_pick = st.clone();
        let ws_controls = view()
            .w_full()
            .flex_row()
            .flex_wrap()
            .items_center()
            .gap_2()
            .child(
                text_field(
                    move || workspace_draft.get(),
                    move || i18n::t(locale.get(), "settings.workspacePath"),
                    move |v: &str| workspace_draft.set(v.to_owned()),
                )
                .flex_1()
                .min_w(px(220.0)),
            )
            .child(secondary_button(
                i18n::t(loc, "settings.choose"),
                move || {
                    let s = st_ws_pick.clone();
                    spawn(async move {
                        let picked = pick_paths(
                            OpenDialog::folders().title(s.t_untracked("settings.projectFolder")),
                        )
                        .await;
                        if let Ok(Some(paths)) = picked {
                            if let Some(first) = paths.into_iter().next() {
                                let path_str = first.to_string_lossy().into_owned();
                                workspace_draft.set(path_str.clone());
                                save_workspace(s, path_str, saving_workspace).await;
                            }
                        }
                    });
                },
            ))
            .child(
                primary_button(i18n::t(loc, "common.save"), move || {
                    let path = workspace_draft.get_untracked();
                    let s = st_ws_save.clone();
                    spawn(async move {
                        save_workspace(s, path, saving_workspace).await;
                    });
                })
                .disabled(saving_workspace),
            );

        let workspace_group = list_group(
            Some(i18n::t(loc, "settings.workspace")),
            field_row(
                i18n::t(loc, "settings.projectFolder"),
                Some(i18n::t(loc, "settings.workspaceDescription")),
                ws_controls,
            ),
            None,
        );

        // 4. About card
        let version = boot.with(|b| b.version.clone());
        let node_id = boot.with(|b| b.node_id.clone());
        let platform_str = boot.with(|b| platform_label(loc, &b.platform));
        let data_dir = boot.with(|b| b.data_dir.clone());
        let data_dir_open = data_dir.clone();
        let st_open = st.clone();

        let open_dir_action = os().is_desktop().then(|| {
            secondary_button(i18n::t(loc, "common.openFolder"), move || {
                let path = data_dir_open.clone();
                let s = st_open.clone();
                spawn(async move {
                    if let Err(err) = open_path(path).await {
                        s.notify_error(err);
                    }
                });
            })
            .into_element()
        });

        let about_rows = view()
            .w_full()
            .flex_col()
            .child(info_row(
                Some("info"),
                i18n::t(loc, "settings.version"),
                version,
                None,
            ))
            .child(row_divider())
            .child(info_row(
                Some("layers"),
                i18n::t(loc, "settings.platform"),
                platform_str,
                None,
            ))
            .child(row_divider())
            .child(info_row(
                Some("cpu"),
                i18n::t(loc, "settings.node"),
                node_id,
                None,
            ))
            .child(row_divider())
            .child(info_row(
                Some("hard-drive"),
                i18n::t(loc, "settings.dataDirectory"),
                data_dir,
                open_dir_action,
            ));

        let about_group = list_group(Some(i18n::t(loc, "settings.about")), about_rows, None);

        Some(
            view()
                .w_full()
                .flex_col()
                .gap_5()
                .child(iface_group)
                .child(approval_group)
                .child(workspace_group)
                .child(about_group)
                .into_element(),
        )
    }));

    let back_lbl =
        (!wide.get_untracked()).then(|| i18n::t(locale.get_untracked(), "settings.title"));
    settings_page_shell(
        state,
        move || i18n::t(locale.get(), "settings.generalTitle"),
        Some(i18n::t(
            locale.get_untracked(),
            "settings.generalDescription",
        )),
        back_lbl,
        None,
        body,
    )
}

async fn save_workspace(state: Rc<AppState>, path: String, saving: Signal<bool>) {
    let trimmed = path.trim().to_owned();
    if trimmed.is_empty() || saving.get_untracked() {
        return;
    }
    saving.set(true);
    let node = state.node.clone();
    let res = tokio::task::spawn_blocking(move || node.set_workspace(&trimmed)).await;
    saving.set(false);
    match res {
        Ok(Ok(_)) => {
            state.toast(
                state.t_untracked("settings.workspaceUpdated"),
                ToastTone::Success,
            );
            state.refresh_now(false).await;
        }
        Ok(Err(err)) => state.notify_error(err),
        Err(err) => state.notify_error(err.to_string()),
    }
}
