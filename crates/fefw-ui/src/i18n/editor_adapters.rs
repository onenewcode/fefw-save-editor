//! Adapters that fill the shared UI label structs from registered editor keys.
//!
//! The shared UI models stay independent of the locale engine. These adapters are the
//! composition-root boundary: they read the active locale from [`UiI18n`] and fill the label
//! structs and key-based localizers consumed by shared UI callers.

use std::rc::Rc;
use std::sync::Arc;

use crate::ui::{
    ActionError, ActionErrorLabels, ActionErrorLocalizer, ReadOnlyState, ReadOnlyStateLabels,
};

use super::UiI18n;

/// Builds localized editor labels and key-based reason localizers for one locale engine.
#[derive(Debug)]
pub struct EditorLabels {
    i18n: Arc<UiI18n>,
}

impl EditorLabels {
    /// Creates adapters that translate through `i18n` whenever the active locale changes.
    #[must_use]
    pub fn new(i18n: &Arc<UiI18n>) -> Self {
        Self {
            i18n: Arc::clone(i18n),
        }
    }

    /// Returns labels for the shared read-only state component in the current locale.
    #[must_use]
    pub fn readonly_labels(&self) -> ReadOnlyStateLabels {
        ReadOnlyStateLabels {
            editable: self.text("editor.readonly.editable"),
            read_only: self.text("editor.readonly.read_only"),
            unknown: self.text("editor.readonly.unknown"),
        }
    }

    /// Returns category labels; typed details are translated by the shared localizer.
    #[must_use]
    pub fn action_error_labels(&self) -> ActionErrorLabels {
        ActionErrorLabels {
            stale: self.text("editor.action_error.label.stale"),
            capability: self.text("editor.action_error.label.capability"),
            validation: self.text("editor.action_error.label.validation"),
            busy: self.text("editor.action_error.label.busy"),
            drafts_unsettled: self.text("editor.action_error.label.drafts_unsettled"),
            composing: self.text("editor.action_error.label.composing"),
            catalog_unavailable: self.text("editor.action_error.label.catalog_unavailable"),
            query_stale: self.text("editor.action_error.label.query_stale"),
            failure: self.text("editor.action_error.label.failure"),
        }
    }

    /// Translates a reason key, allowing shared controls to retain their typed fallback.
    pub fn localizer(&self) -> Rc<ActionErrorLocalizer> {
        let i18n = Arc::clone(&self.i18n);
        Rc::new(move |key| {
            let text = i18n.t(key);
            (text.as_ref() != key).then(|| text.to_string())
        })
    }

    pub fn readonly_row(&self, state: ReadOnlyState) -> nsh_core::prelude::AnyElement {
        let labels = self.readonly_labels();
        crate::ui::ui_readonly_state_localized(state, self.localizer(), labels)
    }

    pub fn action_error_row(&self, error: ActionError) -> nsh_core::prelude::AnyElement {
        let labels = self.action_error_labels();
        crate::ui::ui_action_error_localized(error, self.localizer(), labels)
    }

    /// Resolves one registered key through the active locale.
    #[must_use]
    pub fn text(&self, key: &str) -> String {
        self.i18n.t(key).to_string()
    }

    /// Formats the localized protected-reason pattern with its subject.
    #[must_use]
    pub fn protected_reason(&self, subject: &str) -> String {
        self.text("editor.readonly.reason.protected")
            .replace("{subject}", subject)
    }
}
