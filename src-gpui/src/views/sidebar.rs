//! Native GPUI session sidebar and settings navigation sidebar.

use gpui_kit::{
    Context, Entity, FontWeight, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, Window,
    component::{Icon, IconName, Sizable, button::*},
    div, px,
};

use crate::{
    i18n,
    nav::SettingsSection,
    state::{AppState, filtered_sessions},
    theme,
};

pub fn render_session_sidebar(
    state: &Entity<AppState>,
    is_drawer: bool,
    _window: &mut Window,
    cx: &mut Context<impl Sized>,
) -> impl IntoElement {
    let palette = theme::palette(cx);
    let (locale, sessions, active_id, creating, now_ms, query, theme_pref) = {
        let s = state.read(cx);
        let list = filtered_sessions(&s.bootstrap.sessions, &s.search_query)
            .into_iter()
            .cloned()
            .collect::<Vec<_>>();
        (
            s.locale,
            list,
            s.session_id.clone(),
            s.creating_session,
            s.now_ms,
            s.search_query.clone(),
            s.bootstrap.preferences.theme.clone(),
        )
    };

    let st_new = state.clone();
    let st_settings = state.clone();
    let st_theme = state.clone();

    let mut list_el = div()
        .id("session-list-scroll")
        .flex_1()
        .overflow_y_scroll()
        .px(px(8.0))
        .py(px(6.0))
        .flex()
        .flex_col()
        .gap(px(2.0));

    if sessions.is_empty() {
        let empty_msg = if query.trim().is_empty() {
            i18n::t(locale, "sessions.empty")
        } else {
            i18n::t(locale, "sessions.noMatches")
        };
        list_el = list_el.child(
            div()
                .px(px(12.0))
                .py(px(24.0))
                .text_xs()
                .text_color(palette.text_muted)
                .child(empty_msg),
        );
    } else {
        for session in sessions {
            let is_active = session.id == active_id;
            let sid = session.id.clone();
            let sid_del = session.id.clone();
            let st_sel = state.clone();
            let st_del = state.clone();
            let title = if session.title.trim().is_empty() {
                i18n::t(locale, "sessions.untitled")
            } else {
                session.title.clone()
            };
            let rel_time = i18n::format_relative_time(locale, session.updated_at_ms, now_ms);

            list_el = list_el.child(
                div()
                    .id(("session-row", session.id.clone()))
                    .group("session-row")
                    .px(px(10.0))
                    .py(px(8.0))
                    .rounded(px(8.0))
                    .cursor_pointer()
                    .bg(if is_active {
                        palette.fill
                    } else {
                        gpui_kit::transparent_black()
                    })
                    .hover(|s| s.bg(palette.fill_hover))
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(6.0))
                    .on_click(move |_, _, cx| {
                        st_sel.update(cx, |s, cx| {
                            if is_drawer {
                                s.nav.drawer_open = false;
                            }
                            s.select_session(sid.clone(), cx);
                        });
                    })
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(2.0))
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(if is_active {
                                        FontWeight::MEDIUM
                                    } else {
                                        FontWeight::NORMAL
                                    })
                                    .text_color(palette.text_primary)
                                    .truncate()
                                    .child(title),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(palette.text_muted)
                                    .child(rel_time),
                            ),
                    )
                    .child(
                        Button::new(("del-session", session.id.clone()))
                            .ghost()
                            .xsmall()
                            .icon(IconName::Delete)
                            .on_click(move |_, _, cx| {
                                st_del.update(cx, |s, cx| {
                                    s.delete_session(sid_del.clone(), cx);
                                });
                            }),
                    ),
            );
        }
    }

    let next_theme = if theme_pref.eq_ignore_ascii_case("dark") {
        "light"
    } else {
        "dark"
    };

    div()
        .w(px(theme::SIDEBAR_WIDTH))
        .h_full()
        .flex_shrink_0()
        .flex()
        .flex_col()
        .bg(palette.bg_sidebar)
        .border_r_1()
        .border_color(palette.line)
        // Top brand + new session button
        .child(
            div()
                .h(px(52.0))
                .px(px(12.0))
                .flex()
                .items_center()
                .justify_between()
                .border_b_1()
                .border_color(palette.line)
                .child(
                    div()
                        .text_sm()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(palette.text_primary)
                        .child("Phi Agent"),
                )
                .child(
                    Button::new("new-session-btn")
                        .ghost()
                        .small()
                        .icon(IconName::Plus)
                        .disabled(creating)
                        .on_click(move |_, _, cx| {
                            st_new.update(cx, |s, cx| {
                                if is_drawer {
                                    s.nav.drawer_open = false;
                                }
                                s.create_session(cx);
                            });
                        }),
                ),
        )
        // Session list
        .child(list_el)
        // Bottom footer: theme toggle + settings
        .child(
            div()
                .h(px(48.0))
                .px(px(10.0))
                .flex()
                .items_center()
                .justify_between()
                .border_t_1()
                .border_color(palette.line)
                .child(
                    Button::new("open-settings-btn")
                        .ghost()
                        .small()
                        .icon(IconName::Settings)
                        .label(i18n::t(locale, "nav.settings"))
                        .on_click(move |_, window, cx| {
                            let wide = window.bounds().size.width >= px(theme::SPLIT_BREAKPOINT);
                            st_settings.update(cx, |s, cx| {
                                s.nav.open_settings(wide);
                                cx.notify();
                            });
                        }),
                )
                .child(
                    Button::new("toggle-theme-btn")
                        .ghost()
                        .small()
                        .icon(if next_theme == "dark" {
                            IconName::Moon
                        } else {
                            IconName::Sun
                        })
                        .on_click(move |_, window, cx| {
                            st_theme.update(cx, |s, cx| {
                                s.set_theme(next_theme.to_string(), window, cx);
                            });
                        }),
                ),
        )
}

pub fn render_settings_sidebar(
    state: &Entity<AppState>,
    _window: &mut Window,
    cx: &mut Context<impl Sized>,
) -> impl IntoElement {
    let palette = theme::palette(cx);
    let (locale, active_section) = {
        let s = state.read(cx);
        (s.locale, s.nav.active_section())
    };
    let st_back = state.clone();

    let mut nav_list = div()
        .flex_1()
        .px(px(8.0))
        .py(px(8.0))
        .flex()
        .flex_col()
        .gap(px(2.0));

    for section in SettingsSection::ALL {
        let is_active = section == active_section;
        let st_sec = state.clone();
        let icon = match section {
            SettingsSection::General => IconName::Settings,
            SettingsSection::Providers => IconName::Globe,
            SettingsSection::Roles => IconName::Bot,
            SettingsSection::Plugins => IconName::LayoutDashboard,
            SettingsSection::Connectors => IconName::ExternalLink,
            SettingsSection::Memory => IconName::Folder,
        };

        nav_list = nav_list.child(
            div()
                .id(("settings-nav", section.title_key()))
                .px(px(10.0))
                .py(px(8.0))
                .rounded(px(8.0))
                .cursor_pointer()
                .bg(if is_active {
                    palette.fill
                } else {
                    gpui_kit::transparent_black()
                })
                .hover(|s| s.bg(palette.fill_hover))
                .flex()
                .items_center()
                .gap(px(8.0))
                .on_click(move |_, _, cx| {
                    st_sec.update(cx, |s, cx| {
                        s.nav.show_section(section);
                        cx.notify();
                    });
                })
                .child(Icon::new(icon).small().text_color(if is_active {
                    palette.accent_text
                } else {
                    palette.text_muted
                }))
                .child(
                    div()
                        .text_sm()
                        .font_weight(if is_active {
                            FontWeight::MEDIUM
                        } else {
                            FontWeight::NORMAL
                        })
                        .text_color(palette.text_primary)
                        .child(i18n::t(locale, section.title_key())),
                ),
        );
    }

    div()
        .w(px(theme::SIDEBAR_WIDTH))
        .h_full()
        .flex_shrink_0()
        .flex()
        .flex_col()
        .bg(palette.bg_sidebar)
        .border_r_1()
        .border_color(palette.line)
        .child(
            div()
                .h(px(52.0))
                .px(px(10.0))
                .flex()
                .items_center()
                .gap(px(8.0))
                .border_b_1()
                .border_color(palette.line)
                .child(
                    Button::new("settings-back-to-chat")
                        .ghost()
                        .small()
                        .icon(IconName::ArrowLeft)
                        .label(i18n::t(locale, "nav.backToChat"))
                        .on_click(move |_, _, cx| {
                            st_back.update(cx, |s, cx| {
                                s.nav.close_settings();
                                cx.notify();
                            });
                        }),
                ),
        )
        .child(nav_list)
}
