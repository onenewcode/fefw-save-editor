//! UI Internationalization & Localization module.

pub mod bundle;
pub mod engine;
pub mod error;
pub mod locator;

pub use bundle::{LocaleBundle, LocaleMeta};
pub use engine::UiI18n;
pub use error::{I18nError, Result};
pub use locator::UiLocaleLocator;
