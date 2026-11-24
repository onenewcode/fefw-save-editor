//! Low-frequency editor commands exposed from one keyboard-reachable menu.
//!
//! The menu is deliberately independent from workspace state.  The owner supplies localized
//! labels and handles the typed action after the native select closes.  Keeping the action model
//! here gives the root a stable contract while the menu presentation can be replaced by a native
//! menu on platforms that provide one.

use nsh_base::SelectItem;
use nsh_core::prelude::*;

use crate::theme::colors;
use crate::ui::{workspace_slot_select, workspace_tooltip};

/// Commands that are useful while editing, but do not belong in the five primary domains.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EditorMenuAction {
    /// Browse committed versions and recovery actions.
    History,
    /// Inspect the selected file's path, capability and raw bytes.
    FileDetails,
    /// Open appearance and language preferences.
    Settings,
}

impl EditorMenuAction {
    /// Stable value used by a native select or an automation contract.
    pub const fn key(self) -> &'static str {
        match self {
            Self::History => "history",
            Self::FileDetails => "file-details",
            Self::Settings => "settings",
        }
    }

    /// Parses a value emitted by the native menu without using a display label as identity.
    pub fn from_key(value: &str) -> Option<Self> {
        match value {
            "history" => Some(Self::History),
            "file-details" => Some(Self::FileDetails),
            "settings" => Some(Self::Settings),
            _ => None,
        }
    }
}

/// Labels for the menu trigger and its entries.  The owner localizes these strings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EditorMenuLabels {
    pub trigger: String,
    pub history: String,
    pub file_details: String,
    pub settings: String,
}

impl EditorMenuLabels {
    /// Creates labels in English for model or preview use.
    pub fn english() -> Self {
        Self {
            trigger: "More".to_owned(),
            history: "History".to_owned(),
            file_details: "Save info (read-only)".to_owned(),
            settings: "Settings".to_owned(),
        }
    }

    /// Returns the ordered menu entries.  Their order is part of the keyboard contract.
    pub fn items(&self) -> Vec<(EditorMenuAction, String)> {
        vec![
            (EditorMenuAction::FileDetails, self.file_details.clone()),
            (EditorMenuAction::History, self.history.clone()),
            (EditorMenuAction::Settings, self.settings.clone()),
        ]
    }
}

/// Small state machine used by headless and non-native tests to verify menu focus behavior.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EditorMenuModel {
    open: bool,
    highlighted: usize,
    actions: Vec<EditorMenuAction>,
}

impl EditorMenuModel {
    pub fn new() -> Self {
        Self {
            open: false,
            highlighted: 0,
            actions: vec![
                EditorMenuAction::FileDetails,
                EditorMenuAction::History,
                EditorMenuAction::Settings,
            ],
        }
    }

    pub fn with_actions(actions: impl IntoIterator<Item = EditorMenuAction>) -> Self {
        let actions = actions.into_iter().collect::<Vec<_>>();
        Self {
            open: false,
            highlighted: 0,
            actions,
        }
    }

    pub const fn is_open(&self) -> bool {
        self.open
    }

    pub const fn highlighted(&self) -> usize {
        self.highlighted
    }

    pub fn actions(&self) -> &[EditorMenuAction] {
        &self.actions
    }

    pub fn open(&mut self) {
        self.open = true;
        self.highlighted = 0;
    }

    /// Closes the menu and returns focus to its trigger.
    pub fn close(&mut self) {
        self.open = false;
    }

    pub fn move_highlight(&mut self, offset: isize) {
        if self.actions.is_empty() {
            return;
        }
        let length = self.actions.len() as isize;
        let current = self.highlighted as isize;
        self.highlighted = (current + offset).rem_euclid(length) as usize;
    }

    pub fn select_first(&mut self) {
        if !self.actions.is_empty() {
            self.highlighted = 0;
        }
    }

    pub fn select_last(&mut self) {
        if !self.actions.is_empty() {
            self.highlighted = self.actions.len() - 1;
        }
    }

    /// Activates the highlighted action and closes the menu in one transition.
    pub fn activate(&mut self) -> Option<EditorMenuAction> {
        let action = self.actions.get(self.highlighted).copied();
        self.close();
        action
    }
}

impl Default for EditorMenuModel {
    fn default() -> Self {
        Self::new()
    }
}

/// Renders a native select as the low-frequency menu.  Native arrow, Enter and Escape handling
/// stays with `select`, and dismissal returns focus to the trigger automatically.
pub fn editor_menu(
    labels: EditorMenuLabels,
    disabled: impl Fn() -> bool + 'static,
    on_action: impl Fn(EditorMenuAction) + 'static,
) -> impl IntoElement {
    let trigger_label = labels.trigger.clone();
    let content_label = labels.trigger.clone();
    let tooltip_label = labels.trigger.clone();
    let items = labels.items();
    workspace_slot_select(
        move || Some(trigger_label.clone().into()),
        move || {
            items
                .iter()
                .map(|(action, label)| SelectItem::new(action.key(), label.clone()))
                .collect()
        },
        || None,
        view()
            .flex_row()
            .items_center()
            .gap_1()
            .child(
                text(content_label)
                    .text_xs()
                    .text_color(colors::TEXT_PRIMARY),
            )
            .tooltip(workspace_tooltip(move || tooltip_label.clone())),
        disabled,
        move |value| {
            if let Some(action) = value
                .as_ref()
                .and_then(|value| EditorMenuAction::from_key(value))
            {
                on_action(action);
            }
        },
    )
}
