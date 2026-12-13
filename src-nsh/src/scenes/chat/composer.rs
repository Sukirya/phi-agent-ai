//! Multiline chat composer with IME composition protection, send-key preference,
//! image/file pickers, clipboard paste handling, skill invocation chip, model
//! picker, context meter, and send/stop button.

use std::rc::Rc;

use nsh_base::{PopoverEvent, button, input, popover};
use nsh_core::{
    keymap::{OverFocused, When},
    picker::{FilePickRequest, PickRequest, PickedStatus},
    prelude::*,
};

use crate::{
    i18n,
    scenes::chat::{context_meter::context_meter_view, model_menu::model_menu_view},
    state::{AppState, MAX_ATTACHMENT_BYTES},
    theme,
};

pub fn composer_view(state: Rc<AppState>) -> View {
    let locale = state.locale;
    let boot = state.bootstrap;
    let composing = signal(false);
    let attach_open = signal(false);

    // Mod+Enter always sends when the user is on the chat root and not composing.
    let mod_send_state = state.clone();
    on_key_with(
        "mod+enter",
        KeyOptions {
            when: When::Always,
            over_focused: OverFocused::Always,
            ..KeyOptions::default()
        },
        move |_| {
            if !composing.get_untracked() && !mod_send_state.nav.in_settings() {
                mod_send_state.send_draft();
            }
        },
    );

    let draft_state = state.clone();
    let change_state = state.clone();
    let submit_state = state.clone();
    let paste_state = state.clone();
    let chips_state = state.clone();
    let send_state = state.clone();
    let running_state = state.clone();
    let can_send_state = state.clone();
    let attach_menu_state = state.clone();

    let submit_behavior = computed(move || {
        let pref = boot.with(|b| b.preferences.send_key.clone());
        if os().is_desktop() && pref == "enter" {
            SubmitBehavior::Submit
        } else {
            SubmitBehavior::Newline
        }
    });

    let can_send = computed(move || {
        if can_send_state.is_running() || !can_send_state.mode_ok() {
            return false;
        }
        if can_send_state.selection.get().is_none() {
            return false;
        }
        let d = can_send_state.current_draft();
        !d.sending && (!d.text.trim().is_empty() || !d.images.is_empty() || !d.files.is_empty())
    });

    // Attachment & invoked-skill strip above the input.
    let attachment_strip = dynamic(move || {
        let d = chips_state.current_draft();
        if d.images.is_empty() && d.files.is_empty() && d.skill.is_none() {
            return None;
        }
        let mut row = view()
            .w_full()
            .flex_row()
            .flex_wrap()
            .items_center()
            .gap_2()
            .px_2()
            .pb_2();

        if let Some(skill_name) = d.skill {
            let st = chips_state.clone();
            let loc = locale.get();
            row = row.child(
                view()
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .px_3()
                    .py_1()
                    .rounded_full()
                    .bg(theme::accent_tint())
                    .child(theme::icon_colored("sparkles", 13.0, theme::accent_text()))
                    .child(
                        text(i18n::t_args(
                            loc,
                            "plugins.usingSkill",
                            &[("name", &skill_name)],
                        ))
                        .text_size(px(12.0))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(theme::accent_text()),
                    )
                    .child(
                        button()
                            .p(px(2.0))
                            .rounded_full()
                            .hover(|s| s.bg(theme::fill_hover()))
                            .cursor_pointer()
                            .on_press(move || st.update_draft(|draft| draft.skill = None))
                            .child(theme::icon_colored("x", 12.0, theme::accent_text())),
                    ),
            );
        }

        for img in d.images {
            let st = chips_state.clone();
            let id = img.asset_id.clone();
            let urls = chips_state.image_urls;
            let url_id = id.clone();
            chips_state.ensure_image_url(id.clone());
            row = row.child(
                view()
                    .relative()
                    .w(px(56.0))
                    .h(px(56.0))
                    .rounded_lg()
                    .overflow_hidden()
                    .bg(theme::fill())
                    .border_1()
                    .border_color(theme::line())
                    .child(dynamic(move || {
                        let maybe = urls.with(|m| m.get(&url_id).cloned());
                        match maybe {
                            Some(url) => Some(
                                image(url)
                                    .w_full()
                                    .h_full()
                                    .object_fit(ResizeMode::Cover)
                                    .into_element(),
                            ),
                            None => Some(
                                view()
                                    .w_full()
                                    .h_full()
                                    .items_center()
                                    .justify_center()
                                    .child(theme::icon_colored("image", 18.0, theme::text_muted()))
                                    .into_element(),
                            ),
                        }
                    }))
                    .child(
                        button()
                            .absolute()
                            .top(px(2.0))
                            .right(px(2.0))
                            .w(px(18.0))
                            .h(px(18.0))
                            .rounded_full()
                            .bg(AdaptiveColor::new(rgba(0x18181BCC), rgba(0x18181BCC)))
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .on_press(move || {
                                st.update_draft(|draft| {
                                    draft.images.retain(|item| item.asset_id != id);
                                });
                            })
                            .child(theme::icon_colored(
                                "x",
                                11.0,
                                AdaptiveColor::rgb(0xFFFFFF, 0xFFFFFF),
                            )),
                    ),
            );
        }

        for file in d.files {
            let st = chips_state.clone();
            let path = file.path.clone();
            row = row.child(
                view()
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .px_3()
                    .py_1()
                    .rounded_lg()
                    .bg(theme::fill())
                    .border_1()
                    .border_color(theme::line())
                    .child(theme::icon_colored(
                        "file-text",
                        13.0,
                        theme::text_secondary(),
                    ))
                    .child(
                        text(file.name)
                            .text_size(px(12.0))
                            .text_color(theme::text_primary())
                            .max_w(px(160.0))
                            .truncate(),
                    )
                    .child(
                        button()
                            .p(px(2.0))
                            .rounded_full()
                            .hover(|s| s.bg(theme::fill_hover()))
                            .cursor_pointer()
                            .on_press(move || {
                                st.update_draft(|draft| {
                                    draft.files.retain(|f| f.path != path);
                                });
                            })
                            .child(theme::icon_colored("x", 12.0, theme::text_muted())),
                    ),
            );
        }

        Some(row.into_element())
    });

    // Plus / Attachments + Skills popover.
    let attach_trigger = button()
        .w(px(30.0))
        .h(px(30.0))
        .rounded_full()
        .items_center()
        .justify_center()
        .bg(theme::fill())
        .hover(|s| s.bg(theme::fill_strong()))
        .cursor_pointer()
        .transition_colors()
        .accessibility_label(move || {
            SharedString::from(i18n::t(locale.get(), "composer.attachImages"))
        })
        .child(theme::icon_colored("plus", 16.0, theme::text_secondary()));

    let attach_popover = popover()
        .open(move || Some(attach_open.get()))
        .on_open_change(move |ev: &PopoverEvent| {
            if let PopoverEvent::OpenChange(next, _) = ev {
                attach_open.set(*next);
            }
        })
        .placement(Placement::Top)
        .align(Align::Start)
        .offset(px(8.0))
        .trigger(attach_trigger)
        .child(
            view()
                .w(px(220.0))
                .p_2()
                .rounded_xl()
                .bg(theme::surface_raised())
                .border_1()
                .border_color(theme::line_strong())
                .shadow_lg()
                .flex_col()
                .gap_1()
                .child(dynamic(move || {
                    let loc = locale.get();
                    let st_img = attach_menu_state.clone();
                    let st_file = attach_menu_state.clone();
                    let mut menu = view()
                        .flex_col()
                        .gap_1()
                        .child(attach_menu_row(
                            "image",
                            i18n::t(loc, "composer.photos"),
                            move || {
                                attach_open.set(false);
                                let st = st_img.clone();
                                spawn(async move {
                                    let picked = pick_images(PickRequest::new(true, 8)).await;
                                    for item in picked {
                                        if item.status == PickedStatus::TooLarge {
                                            st.notify_error(
                                                st.t_untracked("composer.fileTooLarge"),
                                            );
                                        } else {
                                            st.attach_image_bytes(
                                                item.name,
                                                item.data.bytes().to_vec(),
                                            );
                                        }
                                    }
                                });
                            },
                        ))
                        .child(attach_menu_row(
                            "paperclip",
                            i18n::t(loc, "composer.files"),
                            move || {
                                attach_open.set(false);
                                let st = st_file.clone();
                                spawn(async move {
                                    let picked = pick_files(
                                        FilePickRequest::new(true, 8)
                                            .max_size(MAX_ATTACHMENT_BYTES as u64),
                                    )
                                    .await;
                                    for item in picked {
                                        if item.status == PickedStatus::TooLarge {
                                            st.notify_error(
                                                st.t_untracked("composer.fileTooLarge"),
                                            );
                                        } else if item.mime.starts_with("image/") {
                                            st.attach_image_bytes(
                                                item.name,
                                                item.data.bytes().to_vec(),
                                            );
                                        } else {
                                            st.attach_file_bytes(
                                                item.name,
                                                item.data.bytes().to_vec(),
                                            );
                                        }
                                    }
                                });
                            },
                        ));

                    let skills: Vec<_> = boot.with(|b| {
                        b.skills
                            .iter()
                            .filter(|s| s.invocation != "model")
                            .cloned()
                            .collect()
                    });
                    if !skills.is_empty() {
                        menu = menu.child(view().my_1().h(px(1.0)).w_full().bg(theme::line()));
                        menu = menu.child(
                            text(i18n::t(loc, "plugins.skillMenu"))
                                .text_size(px(11.0))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(theme::text_muted())
                                .px_2()
                                .py(px(2.0)),
                        );
                        for skill in skills {
                            let st_skill = attach_menu_state.clone();
                            let name = skill.name.clone();
                            menu = menu.child(attach_menu_row(
                                "sparkles",
                                format!("/{}", skill.name),
                                move || {
                                    attach_open.set(false);
                                    st_skill.update_draft(|d| d.skill = Some(name.clone()));
                                },
                            ));
                        }
                    }

                    Some(menu.into_element())
                })),
        );

    // Send or Stop circular action button.
    let send_label_state = state.clone();
    let send_icon_state = state.clone();
    let send_btn = button()
        .w(px(32.0))
        .h(px(32.0))
        .rounded_full()
        .items_center()
        .justify_center()
        .bg(move || {
            if running_state.is_running() {
                theme::fill_strong()
            } else if can_send.get() {
                theme::accent()
            } else {
                theme::fill()
            }
        })
        .cursor_pointer()
        .transition_colors()
        .accessibility_label(move || {
            let loc = locale.get();
            if send_label_state.is_running() {
                SharedString::from(i18n::t(loc, "composer.stop"))
            } else {
                SharedString::from(i18n::t(loc, "composer.send"))
            }
        })
        .on_press(move || {
            if send_state.is_running() {
                send_state.stop_current_run();
            } else {
                send_state.send_draft();
            }
        })
        .child(dynamic(move || {
            if send_icon_state.is_running() {
                Some(theme::icon_colored("square", 14.0, theme::text_primary()).into_element())
            } else {
                let col = if can_send.get() {
                    AdaptiveColor::rgb(0xFFFFFF, 0xFFFFFF)
                } else {
                    theme::text_muted()
                };
                Some(theme::icon_colored("arrow-up", 16.0, col).into_element())
            }
        }));

    let text_input = input()
        .value(move || draft_state.current_draft().text)
        .on_change(move |val: &str| {
            change_state.update_draft(|d| d.text = val.to_owned());
        })
        .on_composition_change(move |comp: &Composition| {
            composing.set(!comp.text.is_empty());
        })
        .on_submit(move |_: &str| {
            // Never submit while an IME (such as Pinyin) is composing candidates.
            if !composing.get_untracked() {
                submit_state.send_draft();
            }
        })
        .paste_max_size(MAX_ATTACHMENT_BYTES as u64)
        .on_paste(move |ev: &PasteEvent| {
            for too_big in &ev.too_large {
                let _ = too_big;
                paste_state.notify_error(paste_state.t_untracked("composer.fileTooLarge"));
            }
            for file in &ev.files {
                if file.mime.starts_with("image/") {
                    paste_state.attach_image_bytes(file.name.clone(), file.data.clone());
                } else {
                    paste_state.attach_file_bytes(file.name.clone(), file.data.clone());
                }
            }
        })
        .multiline(true)
        .submit_behavior(submit_behavior)
        .placeholder(move || i18n::t(locale.get(), "composer.placeholder"))
        .text_size(px(15.0))
        .line_height(px(22.0))
        .text_color(theme::text_primary())
        .px_2()
        .py_2()
        .min_h(px(40.0))
        .max_h(px(180.0));

    let toolbar = view()
        .w_full()
        .flex_row()
        .items_center()
        .justify_between()
        .gap_2()
        .px_1()
        .pt_1()
        .child(
            view()
                .flex_row()
                .items_center()
                .gap_2()
                .flex_1()
                .min_w_0()
                .child(attach_popover)
                .child(model_menu_view(state.clone())),
        )
        .child(
            view()
                .flex_row()
                .items_center()
                .gap_2()
                .child(context_meter_view(state.clone()))
                .child(send_btn),
        );

    view().w_full().px_4().pb_4().pt_2().child(
        view()
            .w_full()
            .max_w(px(theme::CHAT_MAX_WIDTH))
            .self_center()
            .p_3()
            .rounded_2xl()
            .bg(theme::surface())
            .border_1()
            .border_color(theme::line_strong())
            .shadow_md()
            .flex_col()
            .child(attachment_strip)
            .child(text_input)
            .child(toolbar),
    )
}

fn attach_menu_row(
    icon_id: &'static str,
    label: String,
    on_press: impl Fn() + 'static,
) -> impl IntoElement {
    button()
        .w_full()
        .h(px(34.0))
        .px_2()
        .rounded_lg()
        .flex_row()
        .items_center()
        .gap_2()
        .hover(|s| s.bg(theme::fill_hover()))
        .cursor_pointer()
        .on_press(on_press)
        .child(theme::icon_colored(icon_id, 15.0, theme::text_secondary()))
        .child(
            text(label)
                .text_size(px(13.0))
                .text_color(theme::text_primary())
                .truncate(),
        )
}
