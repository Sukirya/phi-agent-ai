//! Settings navigation (split sidebar + stack index) and page dispatcher.

pub mod connectors;
pub mod general;
pub mod memory;
pub mod plugins;
pub mod providers;
pub mod roles;

use std::rc::Rc;

use nsh_base::button;
use nsh_core::prelude::*;

use crate::{
    i18n,
    nav::{Page, SettingsSection},
    state::AppState,
    theme,
    ui::settings_rows::{info_row, list_group, nav_row, row_divider, settings_page_shell},
};

const GROUPS: [(&str, &[SettingsSection]); 4] = [
    ("settings.group.preferences", &[SettingsSection::General]),
    (
        "settings.group.models",
        &[SettingsSection::Providers, SettingsSection::Roles],
    ),
    (
        "settings.group.extensions",
        &[SettingsSection::Plugins, SettingsSection::Connectors],
    ),
    ("settings.group.data", &[SettingsSection::Memory]),
];

/// Split-mode sidebar replacing the session list while in settings.
pub fn settings_sidebar_view(state: Rc<AppState>) -> View {
    let locale = state.locale;
    let back_state = state.clone();

    let header = view()
        .h(px(52.0))
        .px_3()
        .flex_row()
        .items_center()
        .gap_2()
        .border_b_1()
        .border_color(theme::line())
        .child(
            button()
                .flex_row()
                .items_center()
                .gap_2()
                .px_2()
                .py_1()
                .rounded_lg()
                .hover(|s| s.bg(theme::fill_hover()))
                .cursor_pointer()
                .on_press(move || back_state.nav.close_settings())
                .child(theme::icon_colored(
                    "chevron-left",
                    16.0,
                    theme::text_secondary(),
                ))
                .child(
                    text(move || i18n::t(locale.get(), "settings.title"))
                        .text_size(px(15.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme::text_primary()),
                ),
        );

    let mut nav_col = view().w_full().flex_col().p_3().gap_4();
    for (group_key, sections) in GROUPS {
        let mut grp = view().w_full().flex_col().gap(px(2.0)).child(
            text(move || i18n::t(locale.get(), group_key))
                .text_size(px(11.5))
                .font_weight(FontWeight::MEDIUM)
                .text_color(theme::text_muted())
                .px_2()
                .pb_1(),
        );
        for &sec in sections {
            let st_active = state.clone();
            let st_click = state.clone();
            let active = computed(move || st_active.nav.active_section() == sec);
            grp = grp.child(
                button()
                    .w_full()
                    .h(px(36.0))
                    .px_3()
                    .rounded_lg()
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .bg(move || {
                        if active.get() {
                            theme::accent_tint()
                        } else {
                            AdaptiveColor::TRANSPARENT
                        }
                    })
                    .hover(|s| s.bg(theme::fill_hover()))
                    .cursor_pointer()
                    .transition_colors()
                    .on_press(move || st_click.nav.show_section(sec))
                    .child(dynamic(move || {
                        let col = if active.get() {
                            theme::accent_text()
                        } else {
                            theme::text_secondary()
                        };
                        Some(theme::icon_colored(sec.icon(), 16.0, col).into_element())
                    }))
                    .child(
                        text(move || i18n::t(locale.get(), sec.title_key()))
                            .text_size(px(13.5))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(move || {
                                if active.get() {
                                    theme::accent_text()
                                } else {
                                    theme::text_primary()
                                }
                            }),
                    ),
            );
        }
        nav_col = nav_col.child(grp);
    }

    view()
        .w(px(theme::SIDEBAR_WIDTH))
        .h_full()
        .flex_col()
        .bg(theme::bg_sidebar())
        .border_r_1()
        .border_color(theme::line())
        .child(header)
        .child(scroll().flex_1().w_full().child(nav_col))
}

/// Stack-mode settings index page (grouped cards leading into every section).
pub fn settings_index_view(state: Rc<AppState>) -> View {
    let locale = state.locale;
    let boot = state.bootstrap;
    let body_state = state.clone();

    let body = view().w_full().flex_col().gap_5().child(dynamic(move || {
        let loc = locale.get();
        let st = body_state.clone();
        let version = boot.with(|b| b.version.clone());
        let provider_count = boot.with(|b| b.providers.len());
        let plugin_count = boot.with(|b| b.plugins.len());
        let connector_count = boot.with(|b| b.connectors.len());

        let mut col = view().w_full().flex_col().gap_5();
        for (group_key, sections) in GROUPS {
            let mut rows = view().w_full().flex_col();
            for (idx, &sec) in sections.iter().enumerate() {
                if idx > 0 {
                    rows = rows.child(row_divider());
                }
                let trailing: Option<AnyElement> = match sec {
                    SettingsSection::Providers => Some(
                        text(provider_count.to_string())
                            .text_size(px(13.0))
                            .text_color(theme::text_muted())
                            .into_element(),
                    ),
                    SettingsSection::Plugins => Some(
                        text(plugin_count.to_string())
                            .text_size(px(13.0))
                            .text_color(theme::text_muted())
                            .into_element(),
                    ),
                    SettingsSection::Connectors => Some(
                        text(connector_count.to_string())
                            .text_size(px(13.0))
                            .text_color(theme::text_muted())
                            .into_element(),
                    ),
                    _ => None,
                };
                let nav_st = st.clone();
                rows = rows.child(nav_row(
                    Some(sec.icon()),
                    i18n::t(loc, sec.title_key()),
                    Some(i18n::t(loc, sec.description_key())),
                    trailing,
                    move || nav_st.nav.show_section(sec),
                ));
            }
            col = col.child(list_group(Some(i18n::t(loc, group_key)), rows, None));
        }

        col = col.child(list_group(
            Some(i18n::t(loc, "settings.about")),
            info_row(
                Some("info"),
                i18n::t(loc, "settings.version"),
                version,
                None,
            ),
            None,
        ));
        Some(col.into_element())
    }));

    settings_page_shell(
        state,
        move || i18n::t(locale.get(), "settings.title"),
        None,
        Some(i18n::t(locale.get_untracked(), "common.chat")),
        None,
        body,
    )
}

/// Dispatches the top settings page to the matching scene component.
pub fn settings_content_view(state: Rc<AppState>, page: Page) -> View {
    match page {
        Page::SettingsIndex => {
            if state.wide.get_untracked() {
                general::general_section_view(state)
            } else {
                settings_index_view(state)
            }
        }
        Page::SettingsSection(SettingsSection::General) => general::general_section_view(state),
        Page::SettingsSection(SettingsSection::Providers) => {
            providers::providers_section_view(state)
        }
        Page::ProviderEditor {
            gateway,
            provider_id,
        } => providers::provider_editor_view(state, gateway, provider_id),
        Page::SettingsSection(SettingsSection::Roles) => roles::roles_section_view(state),
        Page::RoleDetail(role) => roles::role_detail_view(state, role),
        Page::SettingsSection(SettingsSection::Plugins) => plugins::plugins_section_view(state),
        Page::PluginDetail(plugin_id) => plugins::plugin_detail_view(state, plugin_id),
        Page::SettingsSection(SettingsSection::Connectors) => {
            connectors::connectors_section_view(state)
        }
        Page::SettingsSection(SettingsSection::Memory) => memory::memory_section_view(state),
        Page::Artifact(_) => general::general_section_view(state),
    }
}
