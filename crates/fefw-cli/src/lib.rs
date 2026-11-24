//! Headless command adapter for `fefw-editor`.

use std::collections::BTreeSet;

use fefw_assets::{CatalogResolver, ItemKind};
use fefw_catalog_bridge::{
    ASSETS_RULE_SCHEMA_ID, ASSETS_RULE_SCHEMA_VERSION, CORE_RULE_SCHEMA_ID,
    CORE_RULE_SCHEMA_VERSION, CatalogRuleInput, convert,
};
use fefw_core::SaveFile;
use fefw_core::domain::convoy_topology::{ConvoyTopology, FormatFamily, ScopeId};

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
/// The topology contains rules only for item identities observed in this save. Every
/// unobserved or unverified item remains unknown, so this function never turns a display
/// catalog into a write capability.
///
/// # Errors
///
/// Returns a diagnostic when the convoy cannot be parsed or the bridge rejects the
/// schema/fingerprint/rule identity.
pub fn catalog_topology(
    catalog: &CatalogResolver,
    save: &SaveFile,
) -> Result<ConvoyTopology, String> {
    let convoy = save
        .convoy()
        .map_err(|error| format!("could not parse convoy topology: {error}"))?;
    let observed_slot_count = convoy
        .as_ref()
        .and_then(|convoy| u16::try_from(convoy.slots.len()).ok());
    let mut item_hashes = BTreeSet::new();
    if let Some(convoy) = &convoy {
        for slot in &convoy.slots {
            if let Some(item) = &slot.item {
                item_hashes.insert(item.id);
            }
        }
    }
    for unit_idx in 0..save.unit_count() {
        let unit = save
            .unit_at(unit_idx)
            .map_err(|error| format!("could not parse unit {unit_idx}: {error}"))?;
        item_hashes.extend(unit.items.iter().map(|item| item.id));
    }

    let capabilities = catalog.catalog_capabilities();
    let items = item_hashes
        .into_iter()
        .map(|item_hash| {
            capabilities.item(item_hash).cloned().unwrap_or_else(|| {
                fefw_assets::catalog::CatalogItemCapability::display_only(
                    item_hash,
                    ItemKind::Other,
                )
            })
        })
        .collect();
    let input = CatalogRuleInput {
        schema_id: ASSETS_RULE_SCHEMA_ID.to_string(),
        schema_version: ASSETS_RULE_SCHEMA_VERSION,
        core_schema_id: CORE_RULE_SCHEMA_ID.to_string(),
        core_schema_version: CORE_RULE_SCHEMA_VERSION,
        build: "runtime-catalog".to_string(),
        save_version: None,
        format_family: FormatFamily::Transporter999Plus330,
        codec_version: 1,
        scope: ScopeId::main_transporter(),
        observed_slot_count,
        assets_fingerprint: capabilities.fingerprint(),
        expected_core_fingerprint: None,
        evidence: capabilities.evidence(),
        items,
    };
    convert(input)
        .map(|output| output.topology)
        .map_err(|error| format!("catalog bridge rejected the topology: {error}"))
}
