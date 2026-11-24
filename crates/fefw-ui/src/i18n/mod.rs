//! UI Internationalization & Localization module.

pub mod bundle;
pub mod editor_adapters;
pub mod editor_keys;
pub mod engine;
pub mod error;
pub mod locator;

pub use bundle::{LocaleBundle, LocaleMeta};
pub use editor_adapters::{EditorLabels, UiEditorTextAdapter};
pub use editor_keys::{
    ActionErrorLabelKeys, CatalogPickerLabelKeys, ReadOnlyStateLabelKeys, action_error_kind_key,
    action_error_kind_key_for, action_error_label_keys, action_recovery_key,
    catalog_candidate_unknown_key, catalog_empty_state_key, catalog_picker_label_keys,
    catalog_query_error_key, evidence_reason_key, readonly_reason_key, readonly_state_label_key,
    readonly_state_label_keys, stale_reason_key, unknown_reason_key, validation_reason_key,
};
pub use engine::UiI18n;
pub use error::{I18nError, Result};
pub use locator::UiLocaleLocator;
