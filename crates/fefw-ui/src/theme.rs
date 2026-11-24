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

impl ThemeMode {
    pub fn from_config(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "system" => Some(Self::System),
            "light" => Some(Self::Light),
            "dark" => Some(Self::Dark),
            _ => None,
        }
    }

    pub const fn config_value(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::Light => "light",
            Self::Dark => "dark",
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
    // Segmented-control surfaces: the track recedes from the card, and the unselected hover
    // wash sits between the track and the chosen segment, never above it.
    pub const BG_CONTROL_TRACK: AdaptiveColor = AdaptiveColor::rgb(0xF1F5F9, 0x161B22); // Recessed choice track
    pub const BG_CONTROL_HOVER: AdaptiveColor = AdaptiveColor::rgb(0xE4EAF1, 0x252C35); // Unselected option hover
    pub const BG_INPUT: AdaptiveColor = AdaptiveColor::rgb(0xFFFFFF, 0x0D1117); // White input / Recessed dark input well
    pub const BG_STATUS: AdaptiveColor = AdaptiveColor::rgb(0xE2E8F0, 0x090D12); // Slate-200 status strip / Grounded baseline
    pub const BACKDROP: AdaptiveColor = AdaptiveColor::rgb(0x000000, 0x000000);

    // Borders & Dividers
    pub const BORDER_DEFAULT: AdaptiveColor = AdaptiveColor::rgb(0x64748B, 0x707A86); // 4.55:1 / 3.45:1 minimum non-text contrast
    pub const BORDER_SUBTLE: AdaptiveColor = AdaptiveColor::rgb(0xE2E8F0, 0x21262D); // Slate-200 / Subtle dark divider
    pub const BORDER_FOCUS: AdaptiveColor = AdaptiveColor::rgb(0x1D4ED8, 0x79C0FF); // 6.41:1 / 7.72:1 focus ring
    pub const BORDER_ERROR: AdaptiveColor = AdaptiveColor::rgb(0x8F1717, 0xFF9A90); // Error boundary, visible with focus ring
    pub const BORDER_WARNING: AdaptiveColor = AdaptiveColor::rgb(0x783006, 0xE3B341); // Warning boundary
    pub const BORDER_INFO: AdaptiveColor = AdaptiveColor::rgb(0x124484, 0x79C0FF); // Informational boundary

    // Button & Interactive Surface Tokens
    pub const BG_BTN_PRIMARY: AdaptiveColor = AdaptiveColor::rgb(0x1E3A8A, 0x0F3D91); // White text: 10.36:1 / 10.02:1
    pub const BG_BTN_PRIMARY_HOVER: AdaptiveColor = AdaptiveColor::rgb(0x172554, 0x1450B4); // White text: 14.69:1 / 7.40:1
    pub const BG_BTN_PRIMARY_ACTIVE: AdaptiveColor = AdaptiveColor::rgb(0x0F172A, 0x0A2F73); // White text: 17.85:1 / 12.60:1

    pub const BG_BTN_SECONDARY: AdaptiveColor = AdaptiveColor::rgb(0xE2E8F0, 0x282E37); // Slate-200 / Subtle dark secondary button
    pub const BG_BTN_SECONDARY_HOVER: AdaptiveColor = AdaptiveColor::rgb(0xCBD5E1, 0x343B47); // Hover state
    pub const BG_BTN_SECONDARY_ACTIVE: AdaptiveColor = AdaptiveColor::rgb(0x94A3B8, 0x404856); // Pressed state

    pub const BG_BTN_DANGER: AdaptiveColor = AdaptiveColor::rgb(0x991B1B, 0x8E1519); // White text: 8.31:1 / 9.25:1
    pub const BG_BTN_DANGER_HOVER: AdaptiveColor = AdaptiveColor::rgb(0x7F1D1D, 0xA51D1F); // White text: 10.02:1 / 7.51:1
    pub const BG_BTN_DANGER_ACTIVE: AdaptiveColor = AdaptiveColor::rgb(0x641414, 0x7A1013); // White text: 12.71:1 / 10.99:1

    pub const BG_BTN_GHOST_HOVER: AdaptiveColor = AdaptiveColor::rgb(0xF1F5F9, 0x22272E); // Ghost button subtle wash
    pub const BG_BTN_ACTIVE: AdaptiveColor = AdaptiveColor::rgb(0x1E3A8A, 0x0F3D91); // Selected navigation button

    // Transparent (ghost) danger button hover/pressed surfaces chosen so `TEXT_DANGER`
    // keeps WCAG AAA 7:1 in both themes instead of the neutral SECONDARY_HOVER/ACTIVE.
    pub const BG_BTN_DANGER_GHOST_HOVER: AdaptiveColor = AdaptiveColor::rgb(0xFDF2F2, 0x3A1616); // TEXT_DANGER: 8.32:1 / 7.87:1
    pub const BG_BTN_DANGER_GHOST_ACTIVE: AdaptiveColor = AdaptiveColor::rgb(0xFEE2E2, 0x451A1A); // TEXT_DANGER: 7.47:1 / 7.26:1

    // Typography
    pub const TEXT_PRIMARY: AdaptiveColor = AdaptiveColor::rgb(0x0F172A, 0xE6EDF3); // Slate-900 / Crisp high-contrast body text
    pub const TEXT_SECONDARY: AdaptiveColor = AdaptiveColor::rgb(0x334155, 0xC9D1D9); // At least 9.73:1 on shipped dark surfaces
    pub const TEXT_MUTED: AdaptiveColor = AdaptiveColor::rgb(0x3F4C5F, 0xB7C0CB); // At least 7.07:1 / 8.17:1
    pub const TEXT_HEADING: AdaptiveColor = AdaptiveColor::rgb(0x020617, 0xF0F6FC); // Pure white section headings
    pub const TEXT_ON_PRIMARY: AdaptiveColor = AdaptiveColor::rgb(0xFFFFFF, 0xFFFFFF); // High contrast text on primary buttons
    pub const TEXT_ON_DANGER: AdaptiveColor = AdaptiveColor::rgb(0xFFFFFF, 0xFFFFFF); // High contrast text on danger buttons
    pub const TEXT_DANGER: AdaptiveColor = AdaptiveColor::rgb(0x8F1717, 0xFF9A90); // Error labels on neutral surfaces
    pub const TEXT_ACCENT: AdaptiveColor = AdaptiveColor::rgb(0x783006, 0xE3B341); // Amber accent label color

    // Semantic Status Tokens
    pub const STATUS_SUCCESS: AdaptiveColor = AdaptiveColor::rgb(0x05523C, 0x56D364); // Green success on every shipped surface
    pub const STATUS_WARNING: AdaptiveColor = AdaptiveColor::rgb(0x783006, 0xE3B341); // Amber warning on every shipped surface
    pub const STATUS_ERROR: AdaptiveColor = AdaptiveColor::rgb(0x8F1717, 0xFF9A90); // Red error on every shipped surface
    pub const STATUS_INFO: AdaptiveColor = AdaptiveColor::rgb(0x124484, 0x79C0FF); // Blue info on every shipped surface

    // Domain Data Accents (Restrained for weapon types and affinity)
    pub const ACCENT_GOLD: AdaptiveColor = AdaptiveColor::rgb(0x783006, 0xE3B341); // Amber currency & EXP
    pub const ACCENT_BLUE: AdaptiveColor = AdaptiveColor::rgb(0x124484, 0x79C0FF); // Lance & Magic
    pub const ACCENT_GREEN: AdaptiveColor = AdaptiveColor::rgb(0x05523C, 0x56D364); // Staff & Healing
    pub const ACCENT_PURPLE: AdaptiveColor = AdaptiveColor::rgb(0x5B21B6, 0xD2A8FF); // Dark Magic & Special
    pub const ACCENT_PINK: AdaptiveColor = AdaptiveColor::rgb(0x861240, 0xFF9AC9); // Social Support & Affinity
    pub const ACCENT_ROSE: AdaptiveColor = AdaptiveColor::rgb(0x860C2D, 0xFF9AA2); // Sword & Physical Attack
    pub const ACCENT_INDIGO: AdaptiveColor = AdaptiveColor::rgb(0x3730A3, 0xA5B4FC); // Technology & System
}

#[allow(dead_code)]
pub mod motion {
    /// Hover wash, instant color changes (120ms).
    pub const DUR_INSTANT: f32 = 120.0;
    /// Control state changes and presses (180ms).
    pub const DUR_FAST: f32 = 180.0;
    /// Standard transitions, selection slides, icon swaps (240ms).
    pub const DUR_BASE: f32 = 240.0;
    /// Surface reveals, dialogs, popovers (360ms).
    pub const DUR_SLOW: f32 = 360.0;
    /// Entrances and list waves (500ms).
    pub const DUR_SLOWER: f32 = 500.0;

    /// Subtle press scale for interactive buttons (0.97).
    pub const SCALE_PRESS: f32 = 0.97;
    /// Compact icon button press scale (0.95).
    pub const SCALE_ICON_PRESS: f32 = 0.95;

    /// Small label rise distance (4pt).
    pub const DISTANCE_SM: f32 = 4.0;
    /// Popup / dialog slide distance (8pt).
    pub const DISTANCE_MD: f32 = 8.0;
    /// Large entrance slide distance (16pt).
    pub const DISTANCE_LG: f32 = 16.0;
}

/// Shared layout spacing for overlays and dense editor surfaces.
#[allow(dead_code)]
pub mod spacing {
    /// Inset around a picker, dialog or sheet surface.
    pub const SURFACE_INSET: f32 = 16.0;
    /// Gap between a control and its adjacent helper/status row.
    pub const CONTROL_GAP: f32 = 8.0;
    /// Gap between sections in a compact editor surface.
    pub const SECTION_GAP: f32 = 12.0;
    /// Minimum result row padding on pointer and keyboard targets.
    pub const ROW_INSET: f32 = 8.0;
}

#[cfg(test)]
mod tests {
    use super::{ThemeMode, colors};
    use nsh_core::color::Hsla;

    #[test]
    fn config_values_round_trip_case_insensitively() {
        for mode in [ThemeMode::System, ThemeMode::Light, ThemeMode::Dark] {
            assert_eq!(
                ThemeMode::from_config(&mode.config_value().to_ascii_uppercase()),
                Some(mode)
            );
        }
        assert_eq!(ThemeMode::from_config("sepia"), None);
    }

    fn linear_channel(value: f32) -> f64 {
        let value = f64::from(value);
        if value <= 0.04045 {
            value / 12.92
        } else {
            ((value + 0.055) / 1.055).powf(2.4)
        }
    }

    fn rgb(color: Hsla) -> [f64; 3] {
        let hue = f64::from(color.h) * 6.0;
        let saturation = f64::from(color.s);
        let lightness = f64::from(color.l);
        let chroma = (1.0 - (2.0 * lightness - 1.0).abs()) * saturation;
        let x = chroma * (1.0 - (hue.rem_euclid(2.0) - 1.0).abs());
        let (red, green, blue) = match hue.floor() as u32 {
            0 => (chroma, x, 0.0),
            1 => (x, chroma, 0.0),
            2 => (0.0, chroma, x),
            3 => (0.0, x, chroma),
            4 => (x, 0.0, chroma),
            _ => (chroma, 0.0, x),
        };
        let offset = lightness - chroma / 2.0;
        [red + offset, green + offset, blue + offset]
    }

    fn luminance(color: Hsla) -> f64 {
        let [red, green, blue] = rgb(color);
        0.2126 * linear_channel(red as f32)
            + 0.7152 * linear_channel(green as f32)
            + 0.0722 * linear_channel(blue as f32)
    }

    fn contrast(foreground: Hsla, background: Hsla) -> f64 {
        let (lighter, darker) = {
            let foreground = luminance(foreground);
            let background = luminance(background);
            if foreground > background {
                (foreground, background)
            } else {
                (background, foreground)
            }
        };
        (lighter + 0.05) / (darker + 0.05)
    }

    #[test]
    fn shipped_text_tokens_meet_wcag_aaa_on_data_surfaces() {
        let text = [
            colors::TEXT_PRIMARY,
            colors::TEXT_SECONDARY,
            colors::TEXT_MUTED,
            colors::TEXT_HEADING,
            colors::TEXT_DANGER,
            colors::TEXT_ACCENT,
            colors::STATUS_SUCCESS,
            colors::STATUS_WARNING,
            colors::STATUS_ERROR,
            colors::STATUS_INFO,
            colors::ACCENT_GOLD,
            colors::ACCENT_BLUE,
            colors::ACCENT_GREEN,
            colors::ACCENT_PURPLE,
            colors::ACCENT_PINK,
            colors::ACCENT_ROSE,
            colors::ACCENT_INDIGO,
        ];
        let surfaces = [
            colors::BG_APP,
            colors::BG_HEADER,
            colors::BG_CARD,
            colors::BG_CARD_SUBTLE,
            colors::BG_INPUT,
            colors::BG_STATUS,
        ];
        for (foreground_index, foreground) in text.into_iter().enumerate() {
            for (surface_index, surface) in surfaces.into_iter().enumerate() {
                for (appearance, foreground, surface) in [
                    ("light", foreground.light, surface.light),
                    ("dark", foreground.dark, surface.dark),
                ] {
                    let ratio = contrast(foreground, surface);
                    assert!(
                        ratio >= 7.0,
                        "text token {foreground_index} on surface {surface_index} \
                         has {appearance} contrast {ratio:.2}:1"
                    );
                }
            }
        }
    }

    #[test]
    fn button_labels_and_boundaries_meet_contrast_contracts() {
        let white = colors::TEXT_ON_PRIMARY;
        for (index, button) in [
            colors::BG_BTN_PRIMARY,
            colors::BG_BTN_PRIMARY_HOVER,
            colors::BG_BTN_PRIMARY_ACTIVE,
            colors::BG_BTN_DANGER,
            colors::BG_BTN_DANGER_HOVER,
            colors::BG_BTN_DANGER_ACTIVE,
        ]
        .into_iter()
        .enumerate()
        {
            assert!(
                contrast(white.light, button.light) >= 7.0,
                "light button {index}"
            );
            assert!(
                contrast(white.dark, button.dark) >= 7.0,
                "dark button {index}"
            );
        }

        for (index, surface) in [
            colors::BG_APP,
            colors::BG_HEADER,
            colors::BG_CARD,
            colors::BG_CARD_SUBTLE,
            colors::BG_INPUT,
            colors::BG_STATUS,
        ]
        .into_iter()
        .enumerate()
        {
            assert!(
                contrast(colors::BORDER_DEFAULT.light, surface.light) >= 3.0,
                "light border on surface {index}"
            );
            assert!(
                contrast(colors::BORDER_DEFAULT.dark, surface.dark) >= 3.0,
                "dark border on surface {index}"
            );
            assert!(
                contrast(colors::BORDER_FOCUS.light, surface.light) >= 3.0,
                "light focus ring on surface {index}"
            );
            assert!(
                contrast(colors::BORDER_FOCUS.dark, surface.dark) >= 3.0,
                "dark focus ring on surface {index}"
            );
            for (name, border) in [
                ("error", colors::BORDER_ERROR),
                ("warning", colors::BORDER_WARNING),
                ("info", colors::BORDER_INFO),
            ] {
                assert!(
                    contrast(border.light, surface.light) >= 3.0,
                    "light {name} boundary on surface {index}"
                );
                assert!(
                    contrast(border.dark, surface.dark) >= 3.0,
                    "dark {name} boundary on surface {index}"
                );
            }
        }
    }

    #[test]
    fn danger_ghost_label_meets_contrast_across_states() {
        // Transparent danger buttons show TEXT_DANGER over the card (normal) and over their
        // dedicated hover/pressed washes; all must keep WCAG AAA 7:1 in both appearances.
        for (appearance, foreground, surfaces) in [
            (
                "light",
                colors::TEXT_DANGER.light,
                [
                    colors::BG_CARD.light,
                    colors::BG_BTN_DANGER_GHOST_HOVER.light,
                    colors::BG_BTN_DANGER_GHOST_ACTIVE.light,
                ],
            ),
            (
                "dark",
                colors::TEXT_DANGER.dark,
                [
                    colors::BG_CARD.dark,
                    colors::BG_BTN_DANGER_GHOST_HOVER.dark,
                    colors::BG_BTN_DANGER_GHOST_ACTIVE.dark,
                ],
            ),
        ] {
            for surface in surfaces {
                let ratio = contrast(foreground, surface);
                assert!(
                    ratio >= 7.0,
                    "{appearance} DangerGhost label contrast {ratio:.2}:1"
                );
            }
        }
    }
}
