//! Headless command adapter for `fefw-editor`.

use fefw_assets::CatalogResolver;
use fefw_catalog_bridge::CatalogBridgeError;
use fefw_core::SaveFile;
use fefw_core::domain::convoy_topology::ConvoyTopology;

mod commands;

pub use commands::{Cli, CliError, CommandContext, Commands, asset_data_dir, run};

/// Reports whether the shared assets-to-core catalog converter is available.
///
/// The CLI composition root may consult this before catalog-backed commands.
/// Feature command bodies must not call the bridge directly.
#[must_use]
pub fn catalog_bridge_available() -> bool {
    fefw_catalog_bridge::CatalogBridge::new().converter_implemented()
}

/// Returns the assets rule-schema version consumed by this adapter.
#[must_use]
pub const fn catalog_bridge_schema_version() -> u32 {
    fefw_catalog_bridge::ASSETS_RULE_SCHEMA_VERSION
}

/// Projects the loaded catalog and save through the one shared assets-to-core bridge.
///
/// The bridge owns the save-derived rule projection, so the CLI and the desktop
/// application classify the same save identically. Format-safety boundaries are preserved
/// when slot counts or rule metadata are missing.
///
/// # Errors
///
/// Returns a diagnostic when the save cannot be projected or the bridge rejects the
/// schema/fingerprint/rule identity.
pub fn catalog_topology(
    catalog: &CatalogResolver,
    save: &SaveFile,
) -> Result<ConvoyTopology, String> {
    fefw_catalog_bridge::project_save_topology(
        catalog.catalog_capabilities(),
        catalog.known_item_ids().iter().copied(),
        save,
    )
    .map(|output| output.topology)
    .map_err(|error| match error {
        // A save that cannot be parsed is not a bridge rejection: name the failing side.
        CatalogBridgeError::SaveConvoy { .. } | CatalogBridgeError::SaveUnit { .. } => {
            format!("could not project the save: {error}")
        }
        error => format!("catalog bridge rejected the topology: {error}"),
    })
}
