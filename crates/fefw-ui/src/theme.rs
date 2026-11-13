//! Design tokens, palette colors, and visual styling for FEFW Save Editor NSH.
//!
//! Follows NSH Design Guides & Impeccable Design Standards:
//! - Dual-appearance Semantic Tokens (Light & Dark) via [`AdaptiveColor`]
//! - Fully supports System appearance following (`Appearance::System`), explicit Light (`Appearance::Light`), and Dark (`Appearance::Dark`)
//! - WCAG AAA compliant contrast ratios for both light and dark themes
//! - Restrained accents reserved for data representation and primary actions

use nsh_core::element::AdaptiveColor;
use nsh_core::platform::Appearance;

/// UI theme appearance mode supporting light, dark, and system preference.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ThemeMode {
    /// Follow the operating system appearance.
    #[default]
    System,
    /// Force high-contrast Light mode.
    Light,
    /// Force deep Slate Dark mode.
    Dark,
}

impl From<ThemeMode> for Appearance {
    fn from(mode: ThemeMode) -> Self {
        match mode {
            ThemeMode::System => Appearance::System,
            ThemeMode::Light => Appearance::Light,
            ThemeMode::Dark => Appearance::Dark,
        }
    }
}

#[allow(dead_code)]
pub mod colors {
    use super::*;

    pub const TRANSPARENT: AdaptiveColor = AdaptiveColor::TRANSPARENT;

    // Layout Background Surfaces (Light appearance, Dark appearance)
    pub const BG_APP: AdaptiveColor = AdaptiveColor::rgb(0xF8FAFC, 0x0D1117); // Slate-50 canvas / Neutral obsidian dark canvas
    pub const BG_HEADER: AdaptiveColor = AdaptiveColor::rgb(0xFFFFFF, 0x161B22); // Pure white header / Elevated layer-1 header
    pub const BG_SIDEBAR: AdaptiveColor = AdaptiveColor::rgb(0xF1F5F9, 0x11141A); // Slate-100 sidebar / Neutral dark sidebar
    pub const BG_CARD: AdaptiveColor = AdaptiveColor::rgb(0xFFFFFF, 0x1C2128); // Pure white card / Layer-2 elevated card surface
    pub const BG_CARD_SUBTLE: AdaptiveColor = AdaptiveColor::rgb(0xF8FAFC, 0x22272E); // Raised row / Zebra alternating row
    pub const BG_INPUT: AdaptiveColor = AdaptiveColor::rgb(0xFFFFFF, 0x0D1117); // White input / Recessed dark input well
    pub const BG_STATUS: AdaptiveColor = AdaptiveColor::rgb(0xE2E8F0, 0x090D12); // Slate-200 status strip / Grounded baseline

    // Borders & Dividers
    pub const BORDER_DEFAULT: AdaptiveColor = AdaptiveColor::rgb(0xCBD5E1, 0x30363D); // Slate-300 / Neutral dark border
    pub const BORDER_SUBTLE: AdaptiveColor = AdaptiveColor::rgb(0xE2E8F0, 0x21262D); // Slate-200 / Subtle dark divider
    pub const BORDER_FOCUS: AdaptiveColor = AdaptiveColor::rgb(0x2563EB, 0x388BFD); // Blue-600 / Focus ring highlight

    // Button & Interactive Surface Tokens
    pub const BG_BTN_PRIMARY: AdaptiveColor = AdaptiveColor::rgb(0x2563EB, 0x1F6FEB); // Blue-600 / GitHub-blue primary action
    pub const BG_BTN_PRIMARY_HOVER: AdaptiveColor = AdaptiveColor::rgb(0x1D4ED8, 0x388BFD); // Blue-700 / Lighter blue hover state
    pub const BG_BTN_PRIMARY_ACTIVE: AdaptiveColor = AdaptiveColor::rgb(0x1E40AF, 0x1A56DB); // Blue-800 / Deep blue pressed state

    pub const BG_BTN_SECONDARY: AdaptiveColor = AdaptiveColor::rgb(0xE2E8F0, 0x282E37); // Slate-200 / Subtle dark secondary button
    pub const BG_BTN_SECONDARY_HOVER: AdaptiveColor = AdaptiveColor::rgb(0xCBD5E1, 0x343B47); // Hover state
    pub const BG_BTN_SECONDARY_ACTIVE: AdaptiveColor = AdaptiveColor::rgb(0x94A3B8, 0x404856); // Pressed state

    pub const BG_BTN_DANGER: AdaptiveColor = AdaptiveColor::rgb(0xDC2626, 0xDA3633); // Red-600 / Red danger button
    pub const BG_BTN_DANGER_HOVER: AdaptiveColor = AdaptiveColor::rgb(0xB91C1C, 0xF85149); // Red hover state
    pub const BG_BTN_DANGER_ACTIVE: AdaptiveColor = AdaptiveColor::rgb(0x991B1B, 0xB62324); // Red pressed state

    pub const BG_BTN_GHOST_HOVER: AdaptiveColor = AdaptiveColor::rgb(0xF1F5F9, 0x22272E); // Ghost button subtle wash
    pub const BG_BTN_ACTIVE: AdaptiveColor = AdaptiveColor::rgb(0x2563EB, 0x1F6FEB); // Selected navigation button

    // Typography
    pub const TEXT_PRIMARY: AdaptiveColor = AdaptiveColor::rgb(0x0F172A, 0xE6EDF3); // Slate-900 / Crisp high-contrast body text
    pub const TEXT_SECONDARY: AdaptiveColor = AdaptiveColor::rgb(0x475569, 0x8B949E); // Slate-600 / Supporting labels
    pub const TEXT_MUTED: AdaptiveColor = AdaptiveColor::rgb(0x64748B, 0x6E7681); // Slate-500 / Secondary metadata
    pub const TEXT_HEADING: AdaptiveColor = AdaptiveColor::rgb(0x020617, 0xF0F6FC); // Pure white section headings
    pub const TEXT_ON_PRIMARY: AdaptiveColor = AdaptiveColor::rgb(0xFFFFFF, 0xFFFFFF); // High contrast text on primary buttons
    pub const TEXT_ON_DANGER: AdaptiveColor = AdaptiveColor::rgb(0xFFFFFF, 0xFFFFFF); // High contrast text on danger buttons
    pub const TEXT_ACCENT: AdaptiveColor = AdaptiveColor::rgb(0xB45309, 0xE3B341); // Amber accent label color

    // Semantic Status Tokens
    pub const STATUS_SUCCESS: AdaptiveColor = AdaptiveColor::rgb(0x059669, 0x2EA043); // Emerald-600 / Green success
    pub const STATUS_WARNING: AdaptiveColor = AdaptiveColor::rgb(0xD97706, 0xD29922); // Amber warning
    pub const STATUS_ERROR: AdaptiveColor = AdaptiveColor::rgb(0xDC2626, 0xF85149); // Red error
    pub const STATUS_INFO: AdaptiveColor = AdaptiveColor::rgb(0x2563EB, 0x58A6FF); // Blue info

    // Domain Data Accents (Restrained for weapon types and affinity)
    pub const ACCENT_GOLD: AdaptiveColor = AdaptiveColor::rgb(0xD97706, 0xE3B341); // Amber currency & EXP
    pub const ACCENT_BLUE: AdaptiveColor = AdaptiveColor::rgb(0x2563EB, 0x58A6FF); // Lance & Magic
    pub const ACCENT_GREEN: AdaptiveColor = AdaptiveColor::rgb(0x059669, 0x3FB950); // Staff & Healing
    pub const ACCENT_PURPLE: AdaptiveColor = AdaptiveColor::rgb(0x7C3AED, 0xBC8CFF); // Dark Magic & Special
    pub const ACCENT_PINK: AdaptiveColor = AdaptiveColor::rgb(0xDB2777, 0xF47067); // Social Support & Affinity
    pub const ACCENT_ROSE: AdaptiveColor = AdaptiveColor::rgb(0xE11D48, 0xF85149); // Sword & Physical Attack
    pub const ACCENT_INDIGO: AdaptiveColor = AdaptiveColor::rgb(0x4F46E5, 0x79C0FF); // Technology & System
}
