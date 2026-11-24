//! Semantic cross-platform keyboard and interaction helpers for headless UI tests.

#![allow(dead_code)]

use nsh_testing::Headless;

/// Semantic shortcut actions mapped according to the host or target environment.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyAction {
    Save,
    Undo,
    Redo,
    Close,
}

impl KeyAction {
    /// Formats the shortcut string for `headless.press_key(...)` given an OS identifier.
    pub fn for_os(self, os: nsh_core::platform::Os) -> &'static str {
        match (self, os) {
            (KeyAction::Save, nsh_core::platform::Os::MacOs) => "cmd+s",
            (KeyAction::Save, _) => "ctrl+s",
            (KeyAction::Undo, nsh_core::platform::Os::MacOs) => "cmd+z",
            (KeyAction::Undo, _) => "ctrl+z",
            (KeyAction::Redo, nsh_core::platform::Os::MacOs) => "cmd+shift+z",
            (KeyAction::Redo, _) => "ctrl+y",
            (KeyAction::Close, _) => "escape",
        }
    }
}

/// Dispatches a platform-aware keyboard shortcut to the headless runtime.
pub fn trigger_action(headless: &mut Headless, action: KeyAction) -> Result<(), String> {
    let key = match action {
        KeyAction::Save => "mod+s",
        KeyAction::Undo => "mod+z",
        KeyAction::Redo => "mod+shift+z",
        KeyAction::Close => "escape",
    };
    headless.press_key(key)
}
