//! Save-derived convoy rule projection.
//!
//! The assets snapshot is display-only: the shipped archives carry no item stack/home
//! table, and a stack home is never inferred from a localized name or from display
//! metadata. Two kinds of evidence are admitted instead:
//!
//! - the catalog's language-free `ItemKind::is_equipment` classifies equipment (`Sword`
//!   through `Accessory`) as `Regular`, because such an item always occupies one regular
//!   slot; this holds even before the item appears in a save;
//! - a save observes fixed-home stacks: an item seen exactly once in the fixed-stack
//!   region keeps that slot as its `Stack` home and the profile stack capacity as its
//!   capacity.
//!
//! Everything else stays `Unknown` and therefore read-only. The projection is the single
//! registered location for this mapping: both the desktop application and the CLI call it,
//! so the same save yields the same rules in both adapters. The canonical profile identity
//! lives here too, so the documented `131072` transporter profile is not restated by each
//! adapter.

use std::collections::{BTreeSet, HashMap};

use fefw_assets::catalog::{
    CatalogCapabilityReason, CatalogCapabilitySnapshot, CatalogItemCapability, CatalogStackability,
    CatalogWriteAccess, ItemKind,
};
use fefw_core::domain::SaveFile;
use fefw_core::domain::convoy_topology::{
    FormatFamily, REGULAR_SLOTS_131072, STACK_CAPACITY_131072, STACK_SLOTS_131072, ScopeId,
};

use crate::error::CatalogBridgeError;
use crate::pipeline::{CatalogRuleInput, CatalogRuleOutput, convert};
use crate::{
    ASSETS_RULE_SCHEMA_ID, ASSETS_RULE_SCHEMA_VERSION, CORE_RULE_SCHEMA_ID,
    CORE_RULE_SCHEMA_VERSION,
};

/// Build label recorded by the documented `131072` transporter profile.
pub const CONVOY_PROFILE_BUILD: &str = "1.1.1";
/// Save version recorded by the documented `131072` transporter profile.
pub const CONVOY_PROFILE_SAVE_VERSION: u32 = 131_072;
/// Codec version recorded by the documented `131072` transporter profile.
pub const CONVOY_PROFILE_CODEC_VERSION: u16 = 1;

/// Observed save facts used as format evidence by the projection.
///
/// The observed slot count is stored without normalization, exactly as parsed. An absent
/// convoy means the count is unknown and the projected profile stays incomplete, so the
/// resulting capability is read-only rather than guessed.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct SaveConvoyFacts {
    observed_slot_count: Option<u16>,
    occupied_slots: Vec<(u16, u32)>,
    item_hashes: BTreeSet<u32>,
}

impl SaveConvoyFacts {
    fn from_save(save: &SaveFile) -> Result<Self, CatalogBridgeError> {
        let convoy = save
            .convoy()
            .map_err(|source| CatalogBridgeError::SaveConvoy { source })?;
        let mut facts = Self::default();
        if let Some(convoy) = convoy {
            facts.observed_slot_count = u16::try_from(convoy.slots.len()).ok();
            for (slot_index, slot) in convoy.slots.iter().enumerate() {
                let Some(item) = &slot.item else {
                    continue;
                };
                if let Ok(slot_index) = u16::try_from(slot_index) {
                    facts.occupied_slots.push((slot_index, item.id));
                }
                facts.item_hashes.insert(item.id);
            }
        }
        for unit_index in 0..save.unit_count() {
            let unit = save
                .unit_at(unit_index)
                .map_err(|source| CatalogBridgeError::SaveUnit {
                    index: unit_index,
                    source,
                })?;
            facts
                .item_hashes
                .extend(unit.items.iter().map(|item| item.id));
        }
        Ok(facts)
    }
}

/// Projects the active save and catalog snapshot into the canonical core topology.
///
/// `catalog_item_hashes` supplies every item identity the active catalog can name, so a
/// regular-slot equipment item is admitted even before it appears in the save. Identities
/// the catalog cannot name and the save does not exhibit remain
/// [`CatalogStackability::Unknown`].
///
/// # Errors
///
/// Returns a save-parsing failure when the convoy or a unit record cannot be read, or a
/// schema/fingerprint/rule failure from the registered converter.
pub fn project_save_topology(
    capabilities: &CatalogCapabilitySnapshot,
    catalog_item_hashes: impl IntoIterator<Item = u32>,
    save: &SaveFile,
) -> Result<CatalogRuleOutput, CatalogBridgeError> {
    let facts = SaveConvoyFacts::from_save(save)?;
    let items = if capabilities.fingerprint().is_known() {
        derive_items(capabilities, catalog_item_hashes, &facts)
    } else {
        Vec::new()
    };
    let input = CatalogRuleInput {
        schema_id: ASSETS_RULE_SCHEMA_ID.to_owned(),
        schema_version: ASSETS_RULE_SCHEMA_VERSION,
        core_schema_id: CORE_RULE_SCHEMA_ID.to_owned(),
        core_schema_version: CORE_RULE_SCHEMA_VERSION,
        build: CONVOY_PROFILE_BUILD.to_owned(),
        save_version: facts
            .observed_slot_count
            .map(|_| CONVOY_PROFILE_SAVE_VERSION),
        format_family: FormatFamily::Transporter999Plus330,
        codec_version: CONVOY_PROFILE_CODEC_VERSION,
        scope: ScopeId::main_transporter(),
        observed_slot_count: facts.observed_slot_count,
        assets_fingerprint: capabilities.fingerprint(),
        expected_core_fingerprint: None,
        items,
    };
    convert(input)
}

/// Derives one item rule per candidate identity from the save's observed layout.
fn derive_items(
    capabilities: &CatalogCapabilitySnapshot,
    catalog_item_hashes: impl IntoIterator<Item = u32>,
    facts: &SaveConvoyFacts,
) -> Vec<CatalogItemCapability> {
    let mut occurrences: HashMap<u32, Vec<u16>> = HashMap::new();
    for &(slot_index, item_hash) in &facts.occupied_slots {
        occurrences.entry(item_hash).or_default().push(slot_index);
    }

    let mut hashes: BTreeSet<u32> = catalog_item_hashes.into_iter().collect();
    hashes.extend(facts.item_hashes.iter().copied());

    hashes
        .into_iter()
        .map(|item_hash| match capabilities.item(item_hash) {
            Some(entry) if entry.kind.is_equipment() => regular_item(entry),
            Some(entry) => stack_item(entry, occurrences.get(&item_hash).map(Vec::as_slice)),
            None => CatalogItemCapability::display_only(item_hash, ItemKind::Other),
        })
        .collect()
}

fn regular_item(entry: &CatalogItemCapability) -> CatalogItemCapability {
    CatalogItemCapability {
        item_hash: entry.item_hash,
        kind: entry.kind,
        stackability: CatalogStackability::Regular,
        write_access: CatalogWriteAccess::Writable,
        reason: CatalogCapabilityReason::RuleMetadataUnavailable,
    }
}

/// A material observed exactly once in the fixed-stack region keeps that slot as its home.
fn stack_item(entry: &CatalogItemCapability, slots: Option<&[u16]>) -> CatalogItemCapability {
    let Some([home_slot]) = slots else {
        return entry.clone();
    };
    if *home_slot < REGULAR_SLOTS_131072 || *home_slot >= REGULAR_SLOTS_131072 + STACK_SLOTS_131072
    {
        return entry.clone();
    }
    let ordinal = *home_slot - REGULAR_SLOTS_131072;
    CatalogItemCapability {
        item_hash: entry.item_hash,
        kind: entry.kind,
        stackability: CatalogStackability::Stack {
            home_ordinal: ordinal,
            home_slot: *home_slot,
            capacity: STACK_CAPACITY_131072,
        },
        write_access: CatalogWriteAccess::Writable,
        reason: CatalogCapabilityReason::RuleMetadataUnavailable,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fefw_core::domain::convoy_topology::{CatalogFingerprint, FormatProfile};

    fn snapshot(items: &[(u32, ItemKind)]) -> CatalogCapabilitySnapshot {
        CatalogCapabilitySnapshot::from_catalog_entries(items.iter().copied(), [])
            .expect("fixture items are sorted and unique")
    }

    fn facts(observed_slot_count: Option<u16>, occupied: &[(u16, u32)]) -> SaveConvoyFacts {
        let mut item_hashes = BTreeSet::new();
        item_hashes.extend(occupied.iter().map(|&(_, item)| item));
        SaveConvoyFacts {
            observed_slot_count,
            occupied_slots: occupied.to_vec(),
            item_hashes,
        }
    }

    fn stackability(items: &[CatalogItemCapability], item_hash: u32) -> CatalogStackability {
        items
            .iter()
            .find(|item| item.item_hash == item_hash)
            .expect("derived item")
            .stackability
            .clone()
    }

    #[test]
    fn equipment_kind_is_admitted_as_regular() {
        let snapshot = snapshot(&[(1, ItemKind::Sword)]);
        let items = derive_items(&snapshot, [1], &facts(Some(1329), &[]));
        assert_eq!(stackability(&items, 1), CatalogStackability::Regular);
    }

    #[test]
    fn unobserved_material_stays_unknown() {
        let snapshot = snapshot(&[(2, ItemKind::Consumable)]);
        let items = derive_items(&snapshot, [2], &facts(Some(1329), &[]));
        assert!(matches!(
            stackability(&items, 2),
            CatalogStackability::Unknown(CatalogCapabilityReason::RuleMetadataUnavailable)
        ));
    }

    #[test]
    fn single_fixed_stack_occurrence_keeps_its_home() {
        let snapshot = snapshot(&[(2, ItemKind::Consumable)]);
        let items = derive_items(&snapshot, [2], &facts(Some(1329), &[(1003, 2)]));
        assert_eq!(
            stackability(&items, 2),
            CatalogStackability::Stack {
                home_ordinal: 4,
                home_slot: 1003,
                capacity: STACK_CAPACITY_131072,
            }
        );
    }

    #[test]
    fn duplicate_or_regular_occurrence_stays_unknown() {
        let snapshot = snapshot(&[(2, ItemKind::Consumable)]);
        let items = derive_items(&snapshot, [2], &facts(Some(1329), &[(1003, 2), (1004, 2)]));
        assert!(matches!(
            stackability(&items, 2),
            CatalogStackability::Unknown(_)
        ));

        let items = derive_items(&snapshot, [2], &facts(Some(1329), &[(7, 2)]));
        assert!(matches!(
            stackability(&items, 2),
            CatalogStackability::Unknown(_)
        ));
    }

    #[test]
    fn item_outside_the_catalog_stays_unknown_with_other_kind() {
        let snapshot = snapshot(&[]);
        let items = derive_items(&snapshot, [], &facts(Some(1329), &[(0, 9)]));
        let item = items
            .iter()
            .find(|item| item.item_hash == 9)
            .expect("observed item");
        assert_eq!(item.kind, ItemKind::Other);
        assert!(matches!(item.stackability, CatalogStackability::Unknown(_)));
    }

    #[test]
    fn profile_identity_matches_the_core_transporter_profile() {
        // The constants exist so adapters never restate the profile; this keeps them tied
        // to the canonical constructor instead of drifting into a second definition.
        let core = FormatProfile::transporter_131072(CatalogFingerprint::from_u64(1));
        assert_eq!(CONVOY_PROFILE_BUILD, core.build);
        assert_eq!(Some(CONVOY_PROFILE_SAVE_VERSION), core.save_version);
        assert_eq!(CONVOY_PROFILE_CODEC_VERSION, core.codec_version);
        assert_eq!(FormatFamily::Transporter999Plus330, core.format_family);
        assert_eq!(ScopeId::main_transporter(), core.scope);
    }
}
