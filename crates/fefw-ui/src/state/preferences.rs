//! Reactive interface preferences and localization without borrowing the workspace application.

use std::sync::Arc;

use nsh_core::prelude::*;

use crate::i18n::UiI18n;
use crate::state::AppState;
use crate::theme::ThemeMode;

/// Interface preferences shared by the shell and every mounted view.
#[derive(Clone, Copy)]
pub struct PreferencesStore {
    state: Stored<AppState>,
    i18n: Stored<Arc<UiI18n>>,
    pub language: Signal<String>,
    pub theme: Signal<ThemeMode>,
    pub settings_open: Signal<bool>,
    pub roster_width: Signal<f32>,
}

impl PreferencesStore {
    /// Captures preferences from one app state without retaining its mutable borrow.
    pub fn new(state: Stored<AppState>) -> Self {
        let (i18n, language, theme, roster_width) = state.with(|app| {
            (
                Arc::clone(&app.i18n),
                app.current_language.clone(),
                app.theme_mode.get(),
                app.config.roster_width(),
            )
        });
        Self {
            state,
            i18n: stored(i18n),
            language: signal(language),
            theme: signal(theme),
            settings_open: signal(false),
            roster_width: signal(roster_width),
        }
    }

    /// Saves the preferred width after the native divider finishes a resize gesture.
    pub fn persist_roster_width(self, width: f32) -> Result<(), String> {
        if !width.is_finite() {
            return Ok(());
        }
        let width = width.clamp(
            crate::theme::layout::ROSTER_MIN_WIDTH,
            crate::theme::layout::ROSTER_MAX_WIDTH,
        );
        let outcome = self.state.with(|app| {
            if app.config.roster_width == Some(width) && app.config_save_error.is_none() {
                return Ok(());
            }
            app.config.roster_width = Some(width);
            app.save_config()
        });
        self.roster_width.set(width);
        outcome
    }

    /// Reads the root preference context while constructing a component.
    pub fn get() -> Self {
        use_context().expect("the app root provides PreferencesStore")
    }

    /// Uses the root context, or isolated preferences for directly mounted component tests.
    pub fn for_state(state: Stored<AppState>) -> Self {
        use_context().unwrap_or_else(|| Self::new(state))
    }

    /// Localized text that subscribes only to the interface-language preference.
    pub fn text(self, key: &str) -> String {
        let _ = self.language.get();
        self.i18n.with(|i18n| i18n.t(key).to_string())
    }
}
