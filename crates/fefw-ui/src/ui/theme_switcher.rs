//! Supported UI theme definitions.

use crate::theme::ThemeMode;

/// Supported theme appearance options with modes and i18n keys.
pub const AVAILABLE_THEMES: [(ThemeMode, &str); 3] = [
    (ThemeMode::System, "theme.system"),
    (ThemeMode::Light, "theme.light"),
    (ThemeMode::Dark, "theme.dark"),
];
