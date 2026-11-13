//! Metadata and translation bundles for UI localization.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::Arc;

fn default_direction() -> String {
    "ltr".to_string()
}

/// Metadata header describing a language pack.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LocaleMeta {
    /// BCP 47 language code, for example `en-US`.
    pub code: String,
    /// Localized display name.
    #[serde(default)]
    pub name: String,
    /// English display name.
    #[serde(default)]
    pub english_name: String,
    /// Text direction, normally `ltr` or `rtl`.
    #[serde(default = "default_direction")]
    pub direction: String,
    /// Optional folder name under `data/`; defaults to the primary language subtag.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub catalog: Option<String>,
}

impl LocaleMeta {
    /// Return the matching `data/<catalog>/` folder name.
    ///
    /// An explicit `_meta.catalog` value wins. Otherwise the primary language
    /// subtag is used, so `en-US` maps to `en` and `zh-CN` maps to `zh`.
    #[must_use]
    pub fn catalog_code(&self) -> &str {
        if let Some(catalog) = self.catalog.as_deref() {
            let catalog = catalog.trim();
            if !catalog.is_empty() {
                return catalog;
            }
        }

        self.code
            .split(['-', '_'])
            .next()
            .unwrap_or(self.code.as_str())
    }
}

/// A parsed language pack containing metadata and flattened key-value translation strings.
#[derive(Debug, Clone)]
pub struct LocaleBundle {
    /// Metadata read from the pack's `_meta` block.
    pub meta: LocaleMeta,
    /// Flattened `dot.separated` translation keys with shared string values.
    pub strings: HashMap<String, Arc<str>>,
}
