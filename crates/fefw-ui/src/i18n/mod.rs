//! UI Internationalization & Localization module.

pub mod bundle;
pub mod editor_adapters;
pub mod editor_keys;
pub mod engine;
pub mod error;
pub mod locator;

pub use bundle::{LocaleBundle, LocaleMeta};
pub use editor_adapters::EditorLabels;
pub use editor_keys::{
    action_recovery_key, catalog_candidate_key, readonly_reason_key, stale_reason_key,
    unknown_reason_key, validation_reason_key,
};
pub use engine::UiI18n;
pub use error::{I18nError, Result};
pub use locator::UiLocaleLocator;
