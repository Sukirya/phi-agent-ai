use gpui_kit::{
    App, Hsla,
    component::theme::{Theme, ThemeMode},
    rgb, rgba,
};

pub const SIDEBAR_WIDTH: f32 = 268.0;
pub const ARTIFACT_WIDTH: f32 = 460.0;
pub const CHAT_MAX_WIDTH: f32 = 760.0;
pub const SETTINGS_MAX_WIDTH: f32 = 680.0;

#[derive(Clone, Copy, Debug)]
pub struct Palette {
    pub bg: Hsla,
    pub bg_sidebar: Hsla,
    pub bg_grouped: Hsla,
    pub surface: Hsla,
    pub surface_raised: Hsla,
    pub fill: Hsla,
    pub fill_strong: Hsla,
    pub fill_hover: Hsla,
    pub line: Hsla,
    pub line_strong: Hsla,
    pub text_primary: Hsla,
    pub text_secondary: Hsla,
    pub text_muted: Hsla,
    pub text_placeholder: Hsla,
    pub accent: Hsla,
    pub accent_text: Hsla,
    pub accent_tint: Hsla,
    pub danger: Hsla,
    pub danger_text: Hsla,
    pub danger_tint: Hsla,
    pub warning: Hsla,
    pub warning_text: Hsla,
    pub warning_tint: Hsla,
    pub success: Hsla,
    pub success_tint: Hsla,
}

impl Palette {
    pub fn for_mode(dark: bool) -> Self {
        if dark {
            Self {
                bg: rgb(0x18181B).into(),
                bg_sidebar: rgb(0x141417).into(),
                bg_grouped: rgb(0x111113).into(),
                surface: rgb(0x1F1F23).into(),
                surface_raised: rgb(0x26262B).into(),
                fill: rgb(0x26262B).into(),
                fill_strong: rgb(0x303036).into(),
                fill_hover: rgba(0xFFFFFF0D).into(),
                line: rgb(0x2A2A30).into(),
                line_strong: rgb(0x3A3A42).into(),
                text_primary: rgb(0xEDEDF0).into(),
                text_secondary: rgb(0xB6B6BE).into(),
                text_muted: rgb(0x8E8E98).into(),
                text_placeholder: rgb(0x62626B).into(),
                accent: rgb(0x5B8CFF).into(),
                accent_text: rgb(0x93B2FF).into(),
                accent_tint: rgba(0x5B8CFF24).into(),
                danger: rgb(0xF87171).into(),
                danger_text: rgb(0xFCA5A5).into(),
                danger_tint: rgba(0xE5484D22).into(),
                warning: rgb(0xFBBF24).into(),
                warning_text: rgb(0xFCD34D).into(),
                warning_tint: rgba(0xD9770624).into(),
                success: rgb(0x34D399).into(),
                success_tint: rgba(0x10B98124).into(),
            }
        } else {
            Self {
                bg: rgb(0xFFFFFF).into(),
                bg_sidebar: rgb(0xF7F8FA).into(),
                bg_grouped: rgb(0xF3F4F6).into(),
                surface: rgb(0xFFFFFF).into(),
                surface_raised: rgb(0xFFFFFF).into(),
                fill: rgb(0xF1F2F4).into(),
                fill_strong: rgb(0xE8E9EC).into(),
                fill_hover: rgba(0x0000000C).into(),
                line: rgb(0xECECEF).into(),
                line_strong: rgb(0xDCDDE2).into(),
                text_primary: rgb(0x18181B).into(),
                text_secondary: rgb(0x52525B).into(),
                text_muted: rgb(0x71717A).into(),
                text_placeholder: rgb(0xA1A1AA).into(),
                accent: rgb(0x3B6CF6).into(),
                accent_text: rgb(0x2D5BE3).into(),
                accent_tint: rgba(0xEEF3FFFF).into(),
                danger: rgb(0xE5484D).into(),
                danger_text: rgb(0xC62A2F).into(),
                danger_tint: rgba(0xFEF2F2FF).into(),
                warning: rgb(0xD97706).into(),
                warning_text: rgb(0xB45309).into(),
                warning_tint: rgba(0xFFFBEB).into(),
                success: rgb(0x10B981).into(),
                success_tint: rgba(0xECFDF5FF).into(),
            }
        }
    }
}

pub fn resolve_dark(theme_pref: &str) -> bool {
    theme_pref.eq_ignore_ascii_case("dark")
}

pub fn apply_theme(theme_pref: &str, cx: &mut App) -> bool {
    let dark = resolve_dark(theme_pref);
    let mode = if dark {
        ThemeMode::Dark
    } else {
        ThemeMode::Light
    };
    Theme::change(mode, None, cx);
    dark
}
