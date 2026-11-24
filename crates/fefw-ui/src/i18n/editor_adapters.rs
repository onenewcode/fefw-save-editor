//! Adapters that fill WP03's shared UI label structs from registered editor keys.
//!
//! The shared UI models stay independent of the locale engine. These adapters are the
//! composition-root boundary: they read the active locale from [`UiI18n`] and fill the label
//! structs and key-based localizers consumed by shared UI callers.

use std::rc::Rc;
use std::sync::Arc;

use crate::ui::{
    ActionError, ActionErrorKind, ActionErrorLabels, ActionErrorLocalizer, CatalogEmptyState,
    CatalogPickerLabels, CatalogPickerLocalizer, ReadOnlyState, ReadOnlyStateLabels,
    ReadOnlyStateLocalizer,
};

use super::UiI18n;
use super::editor_keys::{
    action_error_kind_key, action_error_label_keys, catalog_empty_state_key,
    catalog_picker_label_keys, readonly_state_label_key, readonly_state_label_keys,
};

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

    /// Returns labels for the shared catalog picker in the current locale.
    #[must_use]
    pub fn catalog_picker(&self) -> CatalogPickerLabels {
        let keys = catalog_picker_label_keys();
        let empty_directory = self.text(catalog_empty_state_key(CatalogEmptyState::Directory));
        let empty_no_matches = self.text(catalog_empty_state_key(CatalogEmptyState::NoMatches));
        CatalogPickerLabels {
            title: self.text(keys.title),
            search_label: self.text(keys.search_label),
            search_placeholder: self.text(keys.search_placeholder),
            loading: self.text(keys.loading),
            empty: empty_no_matches.clone(),
            empty_directory,
            empty_no_matches,
            failed: self.text(keys.failed),
            unknown: self.text(keys.unknown),
            choose: self.text(keys.choose),
            cancel: self.text(keys.cancel),
        }
    }

    /// Returns the shared adapter for typed catalog reasons.
    #[must_use]
    pub fn catalog_picker_localizer(&self) -> Rc<CatalogPickerLocalizer> {
        let i18n = Arc::clone(&self.i18n);
        Rc::new(move |key| {
            let text = i18n.t(key);
            (text.as_ref() != key).then(|| text.to_string())
        })
    }

    /// Returns labels for the shared read-only state component in the current locale.
    #[must_use]
    pub fn readonly_state(&self, state: &ReadOnlyState) -> ReadOnlyStateLabels {
        let keys = readonly_state_label_keys();
        let registered = self.text(readonly_state_label_key(state));
        let mut labels = ReadOnlyStateLabels {
            editable: self.text(keys.editable),
            read_only: self.text(keys.read_only),
            unknown: self.text(keys.unknown),
            evidence_required: self.text(keys.evidence_required),
        };
        match state {
            ReadOnlyState::Editable => labels.editable = registered,
            ReadOnlyState::ReadOnly { .. } => labels.read_only = registered,
            ReadOnlyState::Unknown { .. } => labels.unknown = registered,
            ReadOnlyState::EvidenceRequired { .. } => labels.evidence_required = registered,
        }
        labels
    }

    /// Returns the shared adapter for typed read-only reasons.
    #[must_use]
    pub fn readonly_state_localizer(&self) -> Rc<ReadOnlyStateLocalizer> {
        let i18n = Arc::clone(&self.i18n);
        Rc::new(move |key| {
            let text = i18n.t(key);
            (text.as_ref() != key).then(|| text.to_string())
        })
    }

    /// Returns labels for the shared action error component in the current locale.
    #[must_use]
    pub fn action_error(&self, error: &ActionError) -> ActionErrorLabels {
        let keys = action_error_label_keys();
        let mut labels = ActionErrorLabels {
            stale: self.text(keys.stale),
            capability: self.text(keys.capability),
            validation: self.text(keys.validation),
            busy: self.text(keys.busy),
            drafts_unsettled: self.text(keys.drafts_unsettled),
            composing: self.text(keys.composing),
            catalog_unavailable: self.text(keys.catalog_unavailable),
            query_stale: self.text(keys.query_stale),
            failure: self.text(keys.failure),
        };
        let registered = self.text(action_error_kind_key(error.kind()));
        match error.kind() {
            ActionErrorKind::Stale => labels.stale = registered,
            ActionErrorKind::Capability => labels.capability = registered,
            ActionErrorKind::Validation => labels.validation = registered,
            ActionErrorKind::Busy => labels.busy = registered,
            ActionErrorKind::DraftsUnsettled => labels.drafts_unsettled = registered,
            ActionErrorKind::Composing => labels.composing = registered,
            ActionErrorKind::CatalogUnavailable => labels.catalog_unavailable = registered,
            ActionErrorKind::QueryStale => labels.query_stale = registered,
            ActionErrorKind::CodecReadBack
            | ActionErrorKind::Integrity
            | ActionErrorKind::Persistence
            | ActionErrorKind::ExternalChange => labels.failure = registered,
        }
        labels
    }

    /// Returns the shared adapter for typed action-error details.
    #[must_use]
    pub fn action_error_localizer(&self) -> Rc<ActionErrorLocalizer> {
        let i18n = Arc::clone(&self.i18n);
        Rc::new(move |key| {
            let text = i18n.t(key);
            (text.as_ref() != key).then(|| text.to_string())
        })
    }

    /// Resolves one registered key through the active locale.
    #[must_use]
    pub fn text(&self, key: &str) -> String {
        self.i18n.t(key).to_string()
    }

    /// Returns the localized text for one catalog empty state.
    #[must_use]
    pub fn empty_state_text(&self, state: CatalogEmptyState) -> String {
        self.text(catalog_empty_state_key(state))
    }

    /// Formats the localized protected-reason pattern with its subject.
    #[must_use]
    pub fn protected_reason(&self, subject: &str) -> String {
        self.text("editor.readonly.reason.protected")
            .replace("{subject}", subject)
    }
}

/// Alias used by composition roots that prefer a role-oriented name.
pub type UiEditorTextAdapter = EditorLabels;
