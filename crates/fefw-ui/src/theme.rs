//! Warm Parchment, Ink and Brass tokens shared by native styles and utility classes.

use nsh_core::element::{Tokens, set_color_scheme, set_tokens};
use nsh_core::platform::Appearance;

/// UI theme appearance mode supporting light, dark, and system preference.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ThemeMode {
    /// Follow the operating system appearance.
    #[default]
    System,
    /// Force warm parchment Light mode.
    Light,
    /// Force night walnut Dark mode.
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

/// Builds the complete dual-appearance palette, leaving font resolution to the platform.
pub fn tokens() -> Tokens {
    let mut tokens = Tokens::default();
    for (name, color) in [
        ("background", colors::BG_APP),
        ("foreground", colors::TEXT_PRIMARY),
        ("card", colors::BG_CARD),
        ("card-foreground", colors::TEXT_PRIMARY),
        ("popover", colors::BG_POPOVER),
        ("popover-foreground", colors::TEXT_PRIMARY),
        ("primary", colors::BG_BTN_PRIMARY),
        ("primary-foreground", colors::TEXT_ON_PRIMARY),
        ("primary-hover", colors::BG_BTN_PRIMARY_HOVER),
        ("primary-active", colors::BG_BTN_PRIMARY_ACTIVE),
        ("secondary", colors::BG_BTN_SECONDARY),
        ("secondary-foreground", colors::TEXT_PRIMARY),
        ("secondary-hover", colors::BG_BTN_SECONDARY_HOVER),
        ("secondary-active", colors::BG_BTN_SECONDARY_ACTIVE),
        ("muted", colors::BG_CONTROL_TRACK),
        ("muted-foreground", colors::TEXT_MUTED),
        ("accent", colors::BG_BTN_GHOST_HOVER),
        ("accent-foreground", colors::TEXT_PRIMARY),
        ("accent-active", colors::BG_BTN_GHOST_ACTIVE),
        ("destructive", colors::TEXT_DANGER),
        ("destructive-fill", colors::BG_BTN_DANGER),
        ("destructive-foreground", colors::TEXT_ON_DANGER),
        ("destructive-hover", colors::BG_BTN_DANGER_HOVER),
        ("destructive-active", colors::BG_BTN_DANGER_ACTIVE),
        ("destructive-ghost-hover", colors::BG_BTN_DANGER_GHOST_HOVER),
        (
            "destructive-ghost-active",
            colors::BG_BTN_DANGER_GHOST_ACTIVE,
        ),
        ("border", colors::BORDER_SUBTLE),
        ("input", colors::BORDER_DEFAULT),
        ("ring", colors::BORDER_FOCUS),
        ("sidebar", colors::BG_SIDEBAR),
        ("sidebar-foreground", colors::TEXT_PRIMARY),
        ("sidebar-primary", colors::BG_BTN_PRIMARY),
        ("sidebar-primary-foreground", colors::TEXT_ON_PRIMARY),
        ("sidebar-accent", colors::BG_SELECTION),
        ("sidebar-accent-foreground", colors::TEXT_PRIMARY),
        ("sidebar-border", colors::BORDER_SUBTLE),
        ("sidebar-ring", colors::BORDER_FOCUS),
        ("selection", colors::BG_SELECTION),
        ("status-success", colors::STATUS_SUCCESS),
        ("status-success-surface", colors::BG_SUCCESS),
        ("status-info", colors::STATUS_INFO),
        ("status-info-surface", colors::BG_INFO),
        ("status-warning", colors::STATUS_WARNING),
        ("status-warning-surface", colors::BG_WARNING),
        ("chart-1", colors::STATUS_INFO),
        ("chart-2", colors::STATUS_SUCCESS),
        ("chart-3", colors::STATUS_WARNING),
        ("chart-4", colors::TEXT_SECONDARY),
        ("chart-5", colors::TEXT_PRIMARY),
    ] {
        tokens.set_color(name, color);
    }
    for (name, number) in [
        ("radius", 6.0),
        ("radius-sm", 4.0),
        ("radius-lg", 8.0),
        ("radius-overlay", 10.0),
    ] {
        tokens.set_number(name, number);
    }
    tokens
}

/// Registers the application palette and applies the user's native appearance preference.
pub fn apply_theme(mode: ThemeMode) {
    set_tokens(tokens());
    set_color_scheme(mode.into());
}

/// Reads a semantic NSH theme role without exposing `nsh_base` to feature code.
pub fn semantic(role: &str) -> nsh_core::element::AdaptiveColor {
    nsh_base::theme()
        .color(role)
        .unwrap_or(colors::TEXT_PRIMARY)
}

/// Semantic palette shared with legacy consumers while views migrate to NSH theme bindings.
#[allow(dead_code)]
pub mod colors {
    use nsh_core::element::AdaptiveColor;

    pub const TRANSPARENT: AdaptiveColor = AdaptiveColor::TRANSPARENT;

    pub const BG_APP: AdaptiveColor = AdaptiveColor::rgb(0xF3EDE0, 0x12100E);
    pub const BG_HEADER: AdaptiveColor = AdaptiveColor::rgb(0xFCF9F2, 0x1B1815);
    pub const BG_SIDEBAR: AdaptiveColor = AdaptiveColor::rgb(0xE6DEC9, 0x1B1815);
    pub const BG_CARD: AdaptiveColor = AdaptiveColor::rgb(0xFCF9F2, 0x221E1A);
    pub const BG_POPOVER: AdaptiveColor = AdaptiveColor::rgb(0xFFFEFA, 0x2C2620);
    pub const BG_CARD_SUBTLE: AdaptiveColor = AdaptiveColor::rgb(0xF3EDE0, 0x28231E);
    pub const BG_CONTROL_TRACK: AdaptiveColor = AdaptiveColor::rgb(0xE8E0CE, 0x28231E);
    pub const BG_CONTROL_HOVER: AdaptiveColor = AdaptiveColor::rgb(0xE6DEC9, 0x2A241E);
    pub const BG_SELECTION: AdaptiveColor = AdaptiveColor::rgb(0xD8CCB2, 0x2A241E);
    pub const BG_INPUT: AdaptiveColor = BG_CARD;
    pub const BG_STATUS: AdaptiveColor = BG_APP;
    pub const BACKDROP: AdaptiveColor = AdaptiveColor::rgb(0x000000, 0x000000);

    pub const BORDER_DEFAULT: AdaptiveColor = AdaptiveColor::rgb(0x7E6E58, 0x8A7967);
    pub const BORDER_SUBTLE: AdaptiveColor = AdaptiveColor::rgb(0xCBBFA8, 0x40382F);
    pub const BORDER_FOCUS: AdaptiveColor = AdaptiveColor::rgb(0x986313, 0xECC46B);
    pub const BORDER_ERROR: AdaptiveColor = STATUS_ERROR;
    pub const BORDER_WARNING: AdaptiveColor = STATUS_WARNING;
    pub const BORDER_INFO: AdaptiveColor = STATUS_INFO;

    pub const BG_BTN_PRIMARY: AdaptiveColor = AdaptiveColor::rgb(0x784F10, 0xE4B653);
    pub const BG_BTN_PRIMARY_HOVER: AdaptiveColor = AdaptiveColor::rgb(0x6C450C, 0xECC46B);
    pub const BG_BTN_PRIMARY_ACTIVE: AdaptiveColor = AdaptiveColor::rgb(0x603B0A, 0xD9A941);
    pub const BG_BTN_SECONDARY: AdaptiveColor = BG_CARD;
    pub const BG_BTN_SECONDARY_HOVER: AdaptiveColor = AdaptiveColor::rgb(0xE8E0CE, 0x28231E);
    pub const BG_BTN_SECONDARY_ACTIVE: AdaptiveColor = BG_SELECTION;
    pub const BG_BTN_DANGER: AdaptiveColor = AdaptiveColor::rgb(0x991F18, 0xFFAAA2);
    pub const BG_BTN_DANGER_HOVER: AdaptiveColor = AdaptiveColor::rgb(0x871A14, 0xFFBDB6);
    pub const BG_BTN_DANGER_ACTIVE: AdaptiveColor = AdaptiveColor::rgb(0x731610, 0xF99B92);
    pub const BG_BTN_GHOST_HOVER: AdaptiveColor = BG_BTN_SECONDARY_HOVER;
    pub const BG_BTN_GHOST_ACTIVE: AdaptiveColor = BG_SELECTION;
    pub const BG_BTN_ACTIVE: AdaptiveColor = BG_BTN_PRIMARY;
    pub const BG_BTN_DANGER_GHOST_HOVER: AdaptiveColor = AdaptiveColor::rgb(0xFCECE4, 0x311E15);
    pub const BG_BTN_DANGER_GHOST_ACTIVE: AdaptiveColor = AdaptiveColor::rgb(0xF6DDD1, 0x3C2118);

    pub const TEXT_PRIMARY: AdaptiveColor = AdaptiveColor::rgb(0x1C1915, 0xF2ECE1);
    pub const TEXT_SECONDARY: AdaptiveColor = AdaptiveColor::rgb(0x40382E, 0xC8BFB0);
    pub const TEXT_MUTED: AdaptiveColor = TEXT_SECONDARY;
    pub const TEXT_HEADING: AdaptiveColor = TEXT_PRIMARY;
    pub const TEXT_ON_PRIMARY: AdaptiveColor = AdaptiveColor::rgb(0xFFFDF8, 0x14110D);
    pub const TEXT_ON_DANGER: AdaptiveColor = TEXT_ON_PRIMARY;
    pub const TEXT_DANGER: AdaptiveColor = STATUS_ERROR;
    pub const TEXT_ACCENT: AdaptiveColor = TEXT_SECONDARY;

    pub const STATUS_SUCCESS: AdaptiveColor = AdaptiveColor::rgb(0x134027, 0x74C998);
    pub const STATUS_WARNING: AdaptiveColor = AdaptiveColor::rgb(0x672806, 0xF9A97D);
    pub const STATUS_ERROR: AdaptiveColor = AdaptiveColor::rgb(0x731610, 0xFFAAA2);
    pub const STATUS_INFO: AdaptiveColor = AdaptiveColor::rgb(0x173E56, 0x82C0E6);
    pub const BG_SUCCESS: AdaptiveColor = AdaptiveColor::rgb(0xE4F1E9, 0x172A1F);
    pub const BG_INFO: AdaptiveColor = AdaptiveColor::rgb(0xE4EFF6, 0x162531);
    pub const BG_WARNING: AdaptiveColor = AdaptiveColor::rgb(0xFCECE4, 0x311E15);

    pub const ACCENT_GOLD: AdaptiveColor = STATUS_WARNING;
    pub const ACCENT_BLUE: AdaptiveColor = STATUS_INFO;
    pub const ACCENT_GREEN: AdaptiveColor = STATUS_SUCCESS;
    pub const ACCENT_PURPLE: AdaptiveColor = AdaptiveColor::rgb(0x3F2A63, 0xC7A6FF);
    pub const ACCENT_PINK: AdaptiveColor = AdaptiveColor::rgb(0x63203D, 0xF4A7C6);
    pub const ACCENT_ROSE: AdaptiveColor = STATUS_ERROR;
    pub const ACCENT_INDIGO: AdaptiveColor = AdaptiveColor::rgb(0x25295F, 0xB3BDFF);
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

/// Logical desktop geometry shared by feature compositions and their layout contracts.
pub mod layout {
    pub const FORM_MAX_WIDTH: f32 = 680.0;
    pub const WELCOME_MAX_WIDTH: f32 = 580.0;
    pub const HISTORY_ROW_HEIGHT: f32 = 64.0;
    pub const FILE_ROW_HEIGHT: f32 = 80.0;
    pub const DIFF_ROW_HEIGHT: f32 = 68.0;
    pub const RESTORE_ROW_HEIGHT: f32 = 34.0;
    pub const PREVIEW_LIST_HEIGHT: f32 = 220.0;
    pub const COMPARE_LIST_HEIGHT: f32 = 360.0;
    pub const SIDEBAR_WIDTH: f32 = 204.0;
    pub const VIEW_HEADER_HEIGHT: f32 = 44.0;
    pub const TABLE_ROW_HEIGHT: f32 = 34.0;
    pub const ROSTER_ROW_HEIGHT: f32 = 50.0;
    pub const ROSTER_MIN_WIDTH: f32 = 210.0;
    pub const ROSTER_MAX_WIDTH: f32 = 360.0;
    pub const INSPECTOR_WIDTH: f32 = 300.0;
    pub const CONTROL_HEIGHT: f32 = 32.0;
    pub const NAV_ROW_HEIGHT: f32 = 36.0;
    /// Compact preferences dialog with room for the three-option appearance control.
    pub const PREFERENCES_WIDTH: f32 = 560.0;
    pub const PREFERENCES_CONTROL_WIDTH: f32 = 286.0;
}

#[cfg(test)]
mod tests {
    use super::{ThemeMode, colors};
    use nsh_core::color::Hsla;
    use nsh_core::element::AdaptiveColor;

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

    const SURFACES: [AdaptiveColor; 10] = [
        colors::BG_APP,
        colors::BG_HEADER,
        colors::BG_CARD,
        colors::BG_CARD_SUBTLE,
        colors::BG_INPUT,
        colors::BG_STATUS,
        colors::BG_POPOVER,
        colors::BG_SIDEBAR,
        colors::BG_CONTROL_TRACK,
        colors::BG_SELECTION,
    ];

    #[test]
    fn wcag_aaa_contrast_on_data_and_interaction_surfaces() {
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
        let surfaces = SURFACES
            .into_iter()
            .chain([colors::BG_BTN_GHOST_HOVER, colors::BG_BTN_GHOST_ACTIVE]);
        for (foreground_index, foreground) in text.into_iter().enumerate() {
            for (surface_index, surface) in surfaces.clone().enumerate() {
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
        let foreground = colors::TEXT_ON_PRIMARY;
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
                contrast(foreground.light, button.light) >= 7.0,
                "light button {index}"
            );
            assert!(
                contrast(foreground.dark, button.dark) >= 7.0,
                "dark button {index}"
            );
        }

        for (index, surface) in SURFACES.into_iter().enumerate() {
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
    fn wcag_aaa_contrast_on_status_surfaces() {
        for (name, foreground, surface) in [
            ("success", colors::STATUS_SUCCESS, colors::BG_SUCCESS),
            ("info", colors::STATUS_INFO, colors::BG_INFO),
            ("warning", colors::STATUS_WARNING, colors::BG_WARNING),
        ] {
            for (appearance, foreground, surface) in [
                ("light", foreground.light, surface.light),
                ("dark", foreground.dark, surface.dark),
            ] {
                let ratio = contrast(foreground, surface);
                assert!(ratio >= 7.0, "{appearance} {name} contrast {ratio:.2}:1");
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
