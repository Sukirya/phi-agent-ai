//! Native GPUI settings content views (General, Providers, Roles, Plugins, Connectors, Memory).

use gpui_kit::{
    Context, Entity, FontWeight, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, Window,
    component::{IconName, button::*},
    div, px,
};

use crate::{
    i18n,
    nav::{Page, SettingsSection},
    state::AppState,
    theme,
};

pub fn render_settings_content(
    state: &Entity<AppState>,
    page: &Page,
    window: &mut Window,
    cx: &mut Context<impl Sized>,
) -> impl IntoElement {
    let palette = theme::palette(cx);
    let wide = window.bounds().size.width >= px(theme::SPLIT_BREAKPOINT);
    let (locale, section) = {
        let s = state.read(cx);
        (s.locale, page.section().unwrap_or(SettingsSection::General))
    };

    let st_back = state.clone();

    let body = match section {
        SettingsSection::General => render_general(state, cx).into_any_element(),
        SettingsSection::Providers => render_providers(state, cx).into_any_element(),
        SettingsSection::Roles => render_roles(state, cx).into_any_element(),
        SettingsSection::Plugins => render_plugins(state, cx).into_any_element(),
        SettingsSection::Connectors => render_connectors(state, cx).into_any_element(),
        SettingsSection::Memory => render_memory(state, cx).into_any_element(),
    };

    div()
        .flex_1()
        .min_w_0()
        .h_full()
        .flex()
        .flex_col()
        .bg(palette.bg_grouped)
        .child(
            div()
                .h(px(52.0))
                .px(px(18.0))
                .flex()
                .items_center()
                .gap(px(10.0))
                .bg(palette.bg)
                .border_b_1()
                .border_color(palette.line)
                .when(!wide, |el| {
                    el.child(
                        Button::new("settings-mobile-back")
                            .ghost()
                            .small()
                            .icon(IconName::ArrowLeft)
                            .on_click(move |_, _, cx| {
                                st_back.update(cx, |s, cx| {
                                    s.nav.back(false);
                                    cx.notify();
                                });
                            }),
                    )
                })
                .child(
                    div()
                        .text_sm()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(palette.text_primary)
                        .child(i18n::t(locale, section.title_key())),
                ),
        )
        .child(
            div()
                .id("settings-scroll")
                .flex_1()
                .overflow_y_scroll()
                .px(px(24.0))
                .py(px(20.0))
                .child(
                    div()
                        .w_full()
                        .max_w(px(theme::SETTINGS_MAX_WIDTH))
                        .mx_auto()
                        .flex()
                        .flex_col()
                        .gap(px(16.0))
                        .child(body),
                ),
        )
}

fn section_card(
    title: String,
    subtitle: Option<String>,
    palette: &theme::Palette,
) -> gpui_kit::Div {
    let mut header = div().flex().flex_col().gap(px(2.0)).child(
        div()
            .text_sm()
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(palette.text_primary)
            .child(title),
    );
    if let Some(sub) = subtitle {
        header = header.child(div().text_xs().text_color(palette.text_muted).child(sub));
    }

    div()
        .p(px(16.0))
        .rounded(px(12.0))
        .bg(palette.surface)
        .border_1()
        .border_color(palette.line)
        .flex()
        .flex_col()
        .gap(px(12.0))
        .child(header)
}

fn render_general(state: &Entity<AppState>, cx: &mut Context<impl Sized>) -> impl IntoElement {
    let palette = theme::palette(cx);
    let (locale, current_theme, current_lang, workspace) = {
        let s = state.read(cx);
        (
            s.locale,
            s.bootstrap.preferences.theme.clone(),
            s.bootstrap.language.clone(),
            s.bootstrap.workspace.clone(),
        )
    };

    let st_light = state.clone();
    let st_dark = state.clone();
    let st_sys = state.clone();
    let st_en = state.clone();
    let st_zh = state.clone();

    div()
        .flex()
        .flex_col()
        .gap(px(16.0))
        .child(
            section_card(
                i18n::t(locale, "settings.appearance"),
                Some(i18n::t(locale, "settings.appearanceDescription")),
                &palette,
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(
                        Button::new("theme-light")
                            .small()
                            .when(current_theme.eq_ignore_ascii_case("light"), |b| b.primary())
                            .when(!current_theme.eq_ignore_ascii_case("light"), |b| {
                                b.outline()
                            })
                            .label(i18n::t(locale, "settings.themeLight"))
                            .on_click(move |_, window, cx| {
                                st_light.update(cx, |s, cx| {
                                    s.set_theme("light".to_string(), window, cx);
                                });
                            }),
                    )
                    .child(
                        Button::new("theme-dark")
                            .small()
                            .when(current_theme.eq_ignore_ascii_case("dark"), |b| b.primary())
                            .when(!current_theme.eq_ignore_ascii_case("dark"), |b| b.outline())
                            .label(i18n::t(locale, "settings.themeDark"))
                            .on_click(move |_, window, cx| {
                                st_dark.update(cx, |s, cx| {
                                    s.set_theme("dark".to_string(), window, cx);
                                });
                            }),
                    )
                    .child(
                        Button::new("theme-system")
                            .small()
                            .when(current_theme.eq_ignore_ascii_case("system"), |b| {
                                b.primary()
                            })
                            .when(!current_theme.eq_ignore_ascii_case("system"), |b| {
                                b.outline()
                            })
                            .label(i18n::t(locale, "settings.themeSystem"))
                            .on_click(move |_, window, cx| {
                                st_sys.update(cx, |s, cx| {
                                    s.set_theme("system".to_string(), window, cx);
                                });
                            }),
                    ),
            ),
        )
        .child(
            section_card(i18n::t(locale, "settings.language"), None, &palette).child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(
                        Button::new("lang-en")
                            .small()
                            .when(!current_lang.starts_with("zh"), |b| b.primary())
                            .when(current_lang.starts_with("zh"), |b| b.outline())
                            .label("English")
                            .on_click(move |_, _, cx| {
                                st_en.update(cx, |s, cx| {
                                    s.set_language("en".to_string(), cx);
                                });
                            }),
                    )
                    .child(
                        Button::new("lang-zh")
                            .small()
                            .when(current_lang.starts_with("zh"), |b| b.primary())
                            .when(!current_lang.starts_with("zh"), |b| b.outline())
                            .label("简体中文")
                            .on_click(move |_, _, cx| {
                                st_zh.update(cx, |s, cx| {
                                    s.set_language("zh-CN".to_string(), cx);
                                });
                            }),
                    ),
            ),
        )
        .child(
            section_card(i18n::t(locale, "settings.workspace"), None, &palette).child(
                div()
                    .px(px(10.0))
                    .py(px(8.0))
                    .rounded(px(8.0))
                    .bg(palette.fill)
                    .text_xs()
                    .text_color(palette.text_secondary)
                    .child(workspace),
            ),
        )
}

fn render_providers(state: &Entity<AppState>, cx: &mut Context<impl Sized>) -> impl IntoElement {
    let palette = theme::palette(cx);
    let (locale, providers) = {
        let s = state.read(cx);
        (s.locale, s.bootstrap.providers.clone())
    };

    let mut card = section_card(
        i18n::t(locale, "providers.title"),
        Some(i18n::t(locale, "providers.description")),
        &palette,
    );

    if providers.is_empty() {
        card = card.child(
            div()
                .text_xs()
                .text_color(palette.text_muted)
                .child(i18n::t(locale, "providers.empty")),
        );
    } else {
        for p in providers {
            card = card.child(
                div()
                    .px(px(12.0))
                    .py(px(10.0))
                    .rounded(px(8.0))
                    .bg(palette.fill)
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(2.0))
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(palette.text_primary)
                                    .child(p.name.clone()),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(palette.text_muted)
                                    .child(format!("{} models", p.models.len())),
                            ),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(if p.enabled {
                                palette.success_text
                            } else {
                                palette.text_muted
                            })
                            .child(if p.enabled { "Enabled" } else { "Disabled" }),
                    ),
            );
        }
    }

    card
}

fn render_roles(state: &Entity<AppState>, cx: &mut Context<impl Sized>) -> impl IntoElement {
    let palette = theme::palette(cx);
    let locale = state.read(cx).locale;
    let mut card = section_card(
        i18n::t(locale, "roles.title"),
        Some(i18n::t(locale, "roles.description")),
        &palette,
    );

    for role in crate::nav::RoleId::ALL {
        card = card.child(
            div()
                .px(px(12.0))
                .py(px(10.0))
                .rounded(px(8.0))
                .bg(palette.fill)
                .flex()
                .flex_col()
                .gap(px(2.0))
                .child(
                    div()
                        .text_sm()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(palette.text_primary)
                        .child(i18n::t(locale, role.title_key())),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(palette.text_muted)
                        .child(i18n::t(locale, role.description_key())),
                ),
        );
    }

    card
}

fn render_plugins(state: &Entity<AppState>, cx: &mut Context<impl Sized>) -> impl IntoElement {
    let palette = theme::palette(cx);
    let (locale, plugins) = {
        let s = state.read(cx);
        (s.locale, s.node.list_plugins().unwrap_or_default())
    };

    let mut card = section_card(
        i18n::t(locale, "plugins.title"),
        Some(i18n::t(locale, "plugins.description")),
        &palette,
    );

    if plugins.is_empty() {
        card = card.child(
            div()
                .text_xs()
                .text_color(palette.text_muted)
                .child(i18n::t(locale, "plugins.empty")),
        );
    } else {
        for plugin in plugins {
            card = card.child(
                div()
                    .px(px(12.0))
                    .py(px(10.0))
                    .rounded(px(8.0))
                    .bg(palette.fill)
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_sm()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(palette.text_primary)
                            .child(plugin.manifest.name.clone()),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(palette.text_muted)
                            .child(plugin.manifest.version.clone()),
                    ),
            );
        }
    }

    card
}

fn render_connectors(state: &Entity<AppState>, cx: &mut Context<impl Sized>) -> impl IntoElement {
    let palette = theme::palette(cx);
    let locale = state.read(cx).locale;
    section_card(
        i18n::t(locale, "connectors.title"),
        Some(i18n::t(locale, "connectors.description")),
        &palette,
    )
}

fn render_memory(state: &Entity<AppState>, cx: &mut Context<impl Sized>) -> impl IntoElement {
    let palette = theme::palette(cx);
    let locale = state.read(cx).locale;
    section_card(
        i18n::t(locale, "memory.title"),
        Some(i18n::t(locale, "memory.description")),
        &palette,
    )
}
