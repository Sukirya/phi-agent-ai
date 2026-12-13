//! UI v2 design tokens for Native Shell: neutral surfaces paired with a single
//! restrained blue accent (`#3B6CF6` light / `#5B8CFF` dark) and semantic status
//! tones. Appearance switching is driven natively via `set_color_scheme`, so
//! every `AdaptiveColor` updates without rebuilding the tree.

use nsh_core::{element::ImageSrc, prelude::*};

use crate::i18n::icon_paths;

/// Breakpoint matching UI v2 (`>= 760px` uses `SplitFrame`, `< 760px` uses `StackFrame`).
pub const SPLIT_BREAKPOINT: f32 = 760.0;
pub const SIDEBAR_WIDTH: f32 = 268.0;
pub const CHAT_MAX_WIDTH: f32 = 760.0;
pub const SETTINGS_MAX_WIDTH: f32 = 680.0;

// ── Surfaces ─────────────────────────────────────────────────────────────

pub fn bg() -> AdaptiveColor {
    AdaptiveColor::rgb(0xFFFFFF, 0x18181B)
}

pub fn bg_sidebar() -> AdaptiveColor {
    AdaptiveColor::rgb(0xF7F8FA, 0x141417)
}

pub fn bg_grouped() -> AdaptiveColor {
    AdaptiveColor::rgb(0xF3F4F6, 0x111113)
}

pub fn surface() -> AdaptiveColor {
    AdaptiveColor::rgb(0xFFFFFF, 0x1F1F23)
}

pub fn surface_raised() -> AdaptiveColor {
    AdaptiveColor::rgb(0xFFFFFF, 0x26262B)
}

pub fn fill() -> AdaptiveColor {
    AdaptiveColor::rgb(0xF1F2F4, 0x26262B)
}

pub fn fill_strong() -> AdaptiveColor {
    AdaptiveColor::rgb(0xE8E9EC, 0x303036)
}

pub fn fill_hover() -> AdaptiveColor {
    AdaptiveColor::new(rgba(0x0000000C), rgba(0xFFFFFF0D))
}

pub fn fill_press() -> AdaptiveColor {
    AdaptiveColor::new(rgba(0x00000016), rgba(0xFFFFFF17))
}

pub fn backdrop() -> AdaptiveColor {
    AdaptiveColor::new(rgba(0x00000055), rgba(0x00000088))
}

// ── Hairlines ────────────────────────────────────────────────────────────

pub fn line() -> AdaptiveColor {
    AdaptiveColor::rgb(0xECECEF, 0x2A2A30)
}

pub fn line_strong() -> AdaptiveColor {
    AdaptiveColor::rgb(0xDCDDE2, 0x3A3A42)
}

// ── Typography ───────────────────────────────────────────────────────────

pub fn text_primary() -> AdaptiveColor {
    AdaptiveColor::rgb(0x18181B, 0xEDEDF0)
}

pub fn text_secondary() -> AdaptiveColor {
    AdaptiveColor::rgb(0x52525B, 0xB6B6BE)
}

pub fn text_muted() -> AdaptiveColor {
    AdaptiveColor::rgb(0x71717A, 0x8E8E98)
}

pub fn text_placeholder() -> AdaptiveColor {
    AdaptiveColor::rgb(0xA1A1AA, 0x62626B)
}

// ── Accent & Semantic Status ─────────────────────────────────────────────

pub fn accent() -> AdaptiveColor {
    AdaptiveColor::rgb(0x3B6CF6, 0x5B8CFF)
}

pub fn accent_text() -> AdaptiveColor {
    AdaptiveColor::rgb(0x2D5BE3, 0x93B2FF)
}

pub fn accent_tint() -> AdaptiveColor {
    AdaptiveColor::new(rgba(0xEEF3FFFF), rgba(0x5B8CFF24))
}

pub fn danger() -> AdaptiveColor {
    AdaptiveColor::rgb(0xE5484D, 0xF87171)
}

pub fn danger_text() -> AdaptiveColor {
    AdaptiveColor::rgb(0xC62A2F, 0xFCA5A5)
}

pub fn danger_tint() -> AdaptiveColor {
    AdaptiveColor::new(rgba(0xFEF2F2FF), rgba(0xE5484D22))
}

pub fn warning() -> AdaptiveColor {
    AdaptiveColor::rgb(0xD97706, 0xFBBF24)
}

pub fn warning_text() -> AdaptiveColor {
    AdaptiveColor::rgb(0xB45309, 0xFCD34D)
}

pub fn warning_tint() -> AdaptiveColor {
    AdaptiveColor::new(rgba(0xFFFBEBFE), rgba(0xF59E0B22))
}

pub fn success() -> AdaptiveColor {
    AdaptiveColor::rgb(0x1F9D63, 0x34D399)
}

pub fn success_text() -> AdaptiveColor {
    AdaptiveColor::rgb(0x15803D, 0x6EE7B7)
}

pub fn success_tint() -> AdaptiveColor {
    AdaptiveColor::new(rgba(0xECFDF5FF), rgba(0x1F9D6322))
}

/// Applies the user's persisted theme preference (`system`, `light`, `dark`)
/// to the NSH surface so native chrome and `AdaptiveColor` stay synchronized.
pub fn apply_appearance(mode: &str) {
    let appearance = match mode {
        "dark" => Appearance::Dark,
        "light" => Appearance::Light,
        _ => Appearance::System,
    };
    set_color_scheme(appearance);
}

/// Renders a Lucide SVG icon from the generated icon catalog.
pub fn icon(id: &'static str, size_px: f32) -> Svg {
    let source = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.8\" stroke-linecap=\"round\" stroke-linejoin=\"round\">{}</svg>",
        icon_paths(id)
    );
    svg(ImageSrc::svg_markup(&source))
        .w(px(size_px))
        .h(px(size_px))
}

/// Renders an SVG icon with an explicit stroke color.
pub fn icon_colored(id: &'static str, size_px: f32, col: AdaptiveColor) -> Svg {
    icon(id, size_px).text_color(col)
}
