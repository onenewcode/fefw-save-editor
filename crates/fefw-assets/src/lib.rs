//! Presentation assets, UI localization, and game entity catalog dictionaries.

pub mod catalog;
pub mod error;
pub mod i18n;
pub mod locale;
pub mod locator;

pub use catalog::{CatalogResolver, find_data_dir};
pub use error::{AssetError, Result};
pub use i18n::UiI18n;
pub use locale::SupportedLocale;
pub use locator::AssetLocator;
