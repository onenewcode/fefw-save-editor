//! Contract tests for the bridge-owned save rule projection.
//!
//! The projection is the only place that maps observed save layout facts into core
//! rules, so both adapters see the same capabilities for the same save. These tests use
//! the deterministic synthetic workspace fixture and a language-free capability snapshot.

#[path = "application_common/mod.rs"]
#[allow(dead_code)]
mod common;

use fefw_assets::ItemKind;
use fefw_assets::catalog::CatalogCapabilitySnapshot;
use fefw_catalog_bridge::{
    CONVOY_PROFILE_BUILD, CONVOY_PROFILE_CODEC_VERSION, CONVOY_PROFILE_SAVE_VERSION,
    project_save_topology,
};
use fefw_core::domain::SaveFile;
use fefw_core::domain::convoy_topology::{Stackability, StackabilityUnknownReason};

const REGULAR_ITEM: u32 = 0x5001;
const MATERIAL_ITEM: u32 = 0x5002;
const CATALOG_ONLY_ITEM: u32 = 0x6003;

fn fixture_save() -> SaveFile {
    SaveFile::from_bytes(common::save_bytes(), None).expect("synthetic save fixture parses")
}

fn snapshot() -> CatalogCapabilitySnapshot {
    CatalogCapabilitySnapshot::from_catalog_entries(
        [
            (REGULAR_ITEM, ItemKind::Sword),
            (MATERIAL_ITEM, ItemKind::Consumable),
            (CATALOG_ONLY_ITEM, ItemKind::Lance),
        ],
        [],
    )
    .expect("fixture catalog identities are sorted and unique")
}

#[test]
fn equipment_kind_and_catalog_identity_become_regular_rules() {
    let save = fixture_save();
    let output = project_save_topology(
        &snapshot(),
        [REGULAR_ITEM, MATERIAL_ITEM, CATALOG_ONLY_ITEM],
        &save,
    )
    .expect("projection succeeds");
    let topology = output.topology;

    assert_eq!(
        topology.stackability(REGULAR_ITEM),
        Stackability::Regular,
        "a weapon kind occupies one regular slot"
    );
    assert_eq!(
        topology.stackability(CATALOG_ONLY_ITEM),
        Stackability::Regular,
        "a catalog equipment identity is admitted before it appears in a save"
    );
    assert_eq!(
        topology.stackability(MATERIAL_ITEM),
        Stackability::Unknown {
            reason: StackabilityUnknownReason::MissingCatalogRule,
        },
        "a material observed only in the regular region keeps no fixed home"
    );
}

#[test]
fn projection_records_the_observed_layout_and_profile_identity() {
    let save = fixture_save();
    let output =
        project_save_topology(&snapshot(), [REGULAR_ITEM], &save).expect("projection succeeds");
    let topology = output.topology;

    assert_eq!(topology.observed_slot_count(), Some(1329));
    assert_eq!(topology.profile().build, CONVOY_PROFILE_BUILD);
    assert_eq!(
        topology.profile().save_version,
        Some(CONVOY_PROFILE_SAVE_VERSION)
    );
    assert_eq!(
        topology.profile().codec_version,
        CONVOY_PROFILE_CODEC_VERSION
    );
    assert!(output.core_fingerprint.is_known());
}

#[test]
fn unknown_catalog_fingerprint_projects_no_rules() {
    let save = fixture_save();
    let output = project_save_topology(&CatalogCapabilitySnapshot::empty(), [], &save)
        .expect("projection with a display-only snapshot still succeeds");
    let topology = output.topology;

    assert!(matches!(
        topology.stackability(REGULAR_ITEM),
        Stackability::Unknown { .. }
    ));
    assert!(!topology.profile().catalog_fingerprint.is_known());
    assert!(!output.assets_fingerprint.is_known());
}
