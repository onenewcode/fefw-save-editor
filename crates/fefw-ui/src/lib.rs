//! FEFW Save Editor desktop crate: presentation plus the editor-owned
//! application layer (`crate::application`).

pub mod app;
pub mod application;
pub mod components;
pub mod config;
pub mod i18n;
pub mod logging;
pub mod paths;
pub mod search;
pub mod state;
pub mod theme;
pub mod ui;
pub mod views;

/// Reports whether the shared assets-to-core catalog converter is available.
///
/// This is a composition-root accessor. Feature views consume application
/// DTOs and must not call the bridge directly or depend on its low-level types.
#[must_use]
pub fn catalog_bridge_available() -> bool {
    fefw_catalog_bridge::CatalogBridge::new().converter_implemented()
}

/// Returns the assets rule-schema version consumed by this adapter.
///
/// Exposed for startup diagnostics only; the converter remains owned by
/// `fefw-catalog-bridge`.
#[must_use]
pub const fn catalog_bridge_schema_version() -> u32 {
    fefw_catalog_bridge::ASSETS_RULE_SCHEMA_VERSION
}
