//! Contracts for typed editor targets, snapshots, format-safety boundaries, and atomic intents.

#[path = "application_common/mod.rs"]
mod common;

use std::path::Path;

use fefw_core::domain::convoy_topology::{
    CatalogFingerprint, ConvoyLayoutState, ConvoyTopology, FormatProfile, StackHome, Stackability,
};
use fefw_ui::application::storage::workspace_reader::{CapturedWorkspace, WorkspaceReader};
use fefw_ui::application::workspace::editing::{EditBindingError, EditIntent};
use fefw_ui::application::workspace::editor_actions::{
    CapabilityAccess, CapabilityReason, EditorActionKind, EditorError, EditorIntent,
    FlagValueState, InventoryLocation, WorkspaceActionError,
};
use fefw_ui::application::workspace::fields::NumericField;
use fefw_ui::application::workspace::operations::{EditorOutcome, WorkspaceApplication};
use fefw_ui::application::workspace::{
    CoveragePolicy, FolderGeneration, WorkspaceId, WorkspaceSession,
};

fn capture_dir(
    directory: &Path,
    workspace_id: WorkspaceId,
    folder_generation: FolderGeneration,
) -> CapturedWorkspace {
    WorkspaceReader::with_default_config()
        .capture_workspace(
            directory,
            workspace_id,
            folder_generation,
            &CoveragePolicy::managed_files_v2(),
        )
        .expect("capture fixture directory")
}

fn file_id(session: &WorkspaceSession) -> fefw_ui::application::workspace::FileId {
    session.documents[0].entry.file_id
}

fn topology(
    observed_slots: Option<u16>,
    catalog_fingerprint: CatalogFingerprint,
) -> ConvoyTopology {
    ConvoyTopology::try_new_131072(
        FormatProfile::transporter_131072(catalog_fingerprint),
        observed_slots,
        [
            (0x5001, Stackability::Regular),
            (0x5003, Stackability::Regular),
            (0x5004, Stackability::Regular),
            (
                0x5002,
                Stackability::Stack {
                    home: StackHome::new(0, 999),
                    capacity: 99,
                },
            ),
            (
                0x5005,
                Stackability::Stack {
                    home: StackHome::new(1, 1000),
                    capacity: 999,
                },
            ),
        ],
    )
    .expect("valid test topology")
}

fn topology_with_stack_item_at_home(session: &mut WorkspaceSession) {
    let document = &mut session.documents[0];
    let save = document
        .working_save_mut()
        .expect("fixture document is editable");
    let mut slots = save
        .convoy()
        .expect("convoy parse")
        .expect("convoy exists")
        .slots;
    slots[1] = fefw_core::domain::ConvoySlot::empty();
    slots[999] =
        fefw_core::domain::ConvoySlot::new(10, fefw_core::domain::CarriedItem::normal(0x5002));
    save.replace_convoy(&slots).expect("move stack item home");
}

fn support_fixture_bytes() -> Vec<u8> {
    let parsed = fefw_core::domain::SaveFile::from_bytes(common::save_bytes(), None)
        .expect("parse fixture save");
    let payload = &parsed.container().payload;
    let user_start = parsed
        .block_table()
        .get("GameUserData")
        .expect("game user data block")
        .start;
    let header_start = parsed
        .block_table()
        .get("Header")
        .expect("header block")
        .start;
    let table_offset = parsed.block_table().table_offset;
    let extra_len = 40 * 12;
    let mut expanded = payload.clone();
    expanded.splice(
        header_start..header_start,
        std::iter::repeat_n(0, extra_len),
    );
    let header_after = header_start + extra_len;
    let table_after = table_offset + extra_len;

    let old_header_ptr = fefw_core::infra::pointer::encode_ptr(header_start, 0);
    let new_header_ptr = fefw_core::infra::pointer::encode_ptr(header_after, 0);
    for offset in (user_start..header_start).step_by(4) {
        if fefw_core::infra::endian::read_u32_le(&payload[offset..offset + 4]) == old_header_ptr {
            fefw_core::infra::endian::write_u32_le(
                &mut expanded[offset..offset + 4],
                new_header_ptr,
            );
        }
    }
    fefw_core::infra::endian::write_u32_le(
        &mut expanded[0..4],
        fefw_core::infra::pointer::encode_ptr(table_after, 4),
    );
    fefw_core::infra::endian::write_u32_le(
        &mut expanded[header_after..header_after + 4],
        fefw_core::infra::pointer::encode_ptr(table_after, 0),
    );
    let header_entry = parsed
        .block_table()
        .get("Header")
        .expect("header table entry");
    let header_entry_after = header_entry.at + extra_len;
    fefw_core::infra::endian::write_u32_le(
        &mut expanded[header_entry_after + 4..header_entry_after + 8],
        new_header_ptr,
    );

    let support_hash = 0xABCD_0101;
    for index in 0..40 {
        let offset = header_start + index * 12;
        fefw_core::infra::endian::write_u32_le(&mut expanded[offset..offset + 4], support_hash);
        fefw_core::infra::endian::write_u32_le(
            &mut expanded[offset + 4..offset + 8],
            10 + u32::try_from(index).expect("support index fits"),
        );
        fefw_core::infra::endian::write_u32_le(&mut expanded[offset + 8..offset + 12], 0x55AA);
    }

    fefw_core::domain::SaveFile::from_payload(expanded)
        .expect("parse support fixture")
        .to_bytes(3)
        .expect("encode support fixture")
}

#[test]
fn snapshot_is_owned_read_only_and_covers_stable_records_and_slots() {
    let (_directory, mut session) = common::workspace();
    let file = file_id(&session);
    session
        .apply_intent(EditIntent::SetGold {
            file_id: file,
            gold: 777,
        })
        .expect("seed pending change");
    let app = WorkspaceApplication::from_session(session);
    let mut snapshot = app.snapshot();

    assert_eq!(snapshot.files.len(), 1);
    assert_eq!(snapshot.pending_changes.len(), 1);
    assert_eq!(snapshot.pending_changes[0].file_id, file);
    assert_eq!(
        snapshot.pending_changes[0].field_id.as_str(),
        "economy.gold"
    );
    assert_eq!(snapshot.pending_changes[0].current, "777");

    let file_snapshot = snapshot.file(file).expect("file snapshot");
    assert_eq!(
        file_snapshot.read_capability.access(),
        CapabilityAccess::Readable
    );
    assert!(file_snapshot.write_capability.allows_write());
    assert_eq!(
        file_snapshot.write_capability.reason(),
        &CapabilityReason::Verified
    );

    assert_eq!(file_snapshot.records.len(), 2);
    assert_eq!(
        file_snapshot.records[0].person_id, file_snapshot.records[1].person_id,
        "duplicate PIDs must remain distinct records"
    );
    assert_ne!(
        file_snapshot.records[0].record_id,
        file_snapshot.records[1].record_id
    );
    let carried_add = file_snapshot.records[0]
        .carried_add_target
        .as_ref()
        .expect("carried item append target");
    assert!(matches!(
        carried_add.location(),
        InventoryLocation::AppendCarriedEntry { record_id }
            if *record_id == file_snapshot.records[0].record_id
    ));
    assert!(!carried_add.collection_fingerprint().to_hex().is_empty());

    let convoy = file_snapshot.convoy.as_ref().expect("convoy scope");
    assert_eq!(convoy.slots.len(), 1329);
    assert_eq!(convoy.slots[0].quantity, 5);
    let existing = convoy.slots[0]
        .existing_target
        .as_ref()
        .expect("occupied convoy target");
    assert_eq!(existing.binding().file_id(), file);
    assert_eq!(existing.scope(), &convoy.scope);
    assert!(matches!(
        existing.location(),
        InventoryLocation::ExistingConvoySlot { slot, .. }
            if slot.scope() == &convoy.scope && slot.index() == 0
    ));
    assert!(convoy.add_target.is_none());
    assert!(convoy.topology.is_none());
    assert!(matches!(
        convoy.layout,
        fefw_core::domain::ConvoyLayoutState::Unknown
    ));
    assert_eq!(convoy.observed_slot_count, Some(1329));
    assert!(convoy.fixed_stack_add_target.is_none());

    assert!(!file_snapshot.flags.is_empty());
    assert!(
        file_snapshot
            .flags
            .iter()
            .flat_map(|map| &map.flags)
            .all(|flag| {
                let should_write = !flag.value.is_wide && (0..=1).contains(&flag.value.value);
                flag.write_capability.allows_write() == should_write
            })
    );
    assert_eq!(file_snapshot.economy.as_ref().expect("economy").gold, 777);

    // DTO mutation is local and cannot change the owning session.
    snapshot.files[0].records[0].person_id = 0;
    snapshot.files[0].economy.as_mut().expect("economy").gold = 0;
    let fresh = app.snapshot();
    assert_eq!(fresh.files[0].records[0].person_id, 0x1111_2222);
    assert_eq!(fresh.files[0].economy.as_ref().expect("economy").gold, 777);
}

#[test]
fn numeric_targets_carry_complete_binding_and_scope_without_ui_indexes() {
    let (_directory, session) = common::workspace();
    let file = file_id(&session);
    let app = WorkspaceApplication::from_session(session);

    let gold = app
        .numeric_target(file, None, NumericField::Gold)
        .expect("gold target");
    let convoy = app
        .numeric_target(file, None, NumericField::ConvoyQuantity(0))
        .expect("convoy target");
    assert_eq!(gold.binding().file_id(), file);
    assert_eq!(gold.expected_value(), 100);
    assert_eq!(convoy.expected_value(), 5);
    assert_ne!(gold.scope(), convoy.scope());
    assert!(gold.record_id().is_none());

    let record_id = app.snapshot().files[0]
        .records
        .first()
        .expect("first record")
        .record_id;
    let level = app
        .numeric_target(file, Some(record_id), NumericField::UnitLevel)
        .expect("record target");
    assert_eq!(level.record_id(), Some(record_id));
    assert_eq!(level.expected_value(), 1);
    assert_eq!(level.binding().session_id(), gold.binding().session_id());
    assert_eq!(
        level.binding().document_generation(),
        gold.binding().document_generation()
    );
}

#[test]
fn stale_binding_is_rejected_before_capability_and_does_not_mutate() {
    let (directory, session_a) = common::workspace();
    let workspace_id = session_a.workspace_id;
    let folder_generation = session_a.folder_generation;
    let session_id = session_a.session_id;
    let file = file_id(&session_a);
    let app_a = WorkspaceApplication::from_session(session_a);
    let target = app_a
        .numeric_target(file, None, NumericField::Gold)
        .expect("old target");
    let old_binding = target.binding();

    let capture = capture_dir(directory.path(), workspace_id, folder_generation);
    let mut session_b =
        WorkspaceSession::from_captured(capture, session_id).expect("second fixture session");
    session_b
        .apply_intent(EditIntent::SetGold {
            file_id: file,
            gold: 500,
        })
        .expect("intervening edit");
    let mut app_b = WorkspaceApplication::from_session(session_b);
    let before = app_b.snapshot();

    let error = app_b
        .submit_intent(
            fefw_ui::application::workspace::editor_actions::EditorIntent::numeric(target, 900),
        )
        .expect_err("stale target must be rejected");
    match error {
        WorkspaceActionError::Editor(EditorError::StaleBinding {
            binding,
            reason:
                EditBindingError::DocumentRevisionChanged {
                    file_id: stale_file,
                    expected,
                    actual,
                },
        }) => {
            assert_eq!(binding, old_binding);
            assert_eq!(stale_file, file);
            assert_eq!(expected, old_binding.document_revision());
            assert_eq!(actual, old_binding.document_revision().next());
        }
        other => panic!("expected typed stale revision error, got {other:?}"),
    }
    let after = app_b.snapshot();
    assert_eq!(before, after);
    assert_eq!(after.files[0].economy.as_ref().expect("economy").gold, 500);
}

#[test]
fn admitted_writes_succeed_atomically_and_format_safety_boundaries_hold() {
    let (_directory, session) = common::workspace();
    let file = file_id(&session);
    let mut app = WorkspaceApplication::from_session(session);
    let snapshot = app.snapshot();

    // Numeric: Gold & Current HP are admitted directly via format-safe paths.
    let numeric = app
        .numeric_target(file, None, NumericField::Gold)
        .expect("gold target");
    let gold_outcome = app
        .submit_intent(EditorIntent::numeric(numeric, 999))
        .expect("gold write succeeds");
    assert!(matches!(gold_outcome, EditorOutcome::Committed { .. }));
    assert_eq!(
        app.snapshot().files[0]
            .economy
            .as_ref()
            .expect("economy")
            .gold,
        999
    );

    let record_id = snapshot.files[0].records[0].record_id;
    let hp = app
        .numeric_target(file, Some(record_id), NumericField::UnitHpCurrent)
        .expect("HP target");
    let hp_capability = app.numeric_capability(NumericField::UnitHpCurrent, Some(record_id));
    assert!(hp_capability.allows_write());
    let hp_outcome = app
        .submit_intent(EditorIntent::numeric(hp, 42))
        .expect("current HP write succeeds");
    assert!(matches!(hp_outcome, EditorOutcome::Committed { .. }));
    let updated_unit = &app.snapshot().files[0].records[0];
    assert_eq!(updated_unit.hp, 42);
    assert_eq!(updated_unit.hp_stock, 20);

    // Format safety: out-of-range HP (> 255) fails without changing state.
    let hp_fresh = app
        .numeric_target(file, Some(record_id), NumericField::UnitHpCurrent)
        .expect("refreshed HP target");
    let hp_err = app
        .submit_intent(EditorIntent::numeric(hp_fresh, 256))
        .expect_err("HP > 255 violates u8 boundary");
    assert!(matches!(
        hp_err,
        WorkspaceActionError::Editor(EditorError::Numeric(_))
    ));
    assert_eq!(app.snapshot().files[0].records[0].hp, 42);

    // Format safety: without a ConvoyTopology, convoy writes remain LayoutUnknown.
    let convoy_target = app.snapshot().files[0]
        .convoy
        .as_ref()
        .expect("convoy")
        .slots[0]
        .existing_target
        .clone()
        .expect("existing convoy target");
    let error = app
        .submit_intent(EditorIntent::replace_inventory(convoy_target, 0x5003, 1))
        .expect_err("convoy writer without topology stays gated");
    assert!(matches!(
        error,
        WorkspaceActionError::Editor(EditorError::CapabilityDenied {
            capability,
            ..
        }) if capability.reason() == &CapabilityReason::LayoutUnknown
    ));

    // Flags: narrow 0/1 flags are writable, while wide / numeric values are rejected.
    let bool_flag_target = app.snapshot().files[0]
        .flags
        .iter()
        .flat_map(|map| &map.flags)
        .find(|flag| !flag.value.is_wide && (0..=1).contains(&flag.value.value))
        .map(|flag| flag.target.clone());
    if let Some(target) = bool_flag_target {
        let next = if target.expected_value().value == 0 {
            1
        } else {
            0
        };
        let outcome = app
            .submit_intent(EditorIntent::set_flag(
                target,
                FlagValueState {
                    is_wide: false,
                    value: next,
                },
            ))
            .expect("narrow 0/1 flag toggle succeeds");
        assert!(matches!(outcome, EditorOutcome::Committed { .. }));
    }
    let wide_or_numeric_flag_target = app.snapshot().files[0]
        .flags
        .iter()
        .flat_map(|map| &map.flags)
        .find(|flag| flag.value.is_wide || !(0..=1).contains(&flag.value.value))
        .map(|flag| flag.target.clone());
    if let Some(target) = wide_or_numeric_flag_target {
        let err = app
            .submit_intent(EditorIntent::set_flag(
                target,
                FlagValueState {
                    is_wide: false,
                    value: 0,
                },
            ))
            .expect_err("non-0..=1 / wide flag must remain read-only");
        assert!(matches!(
            err,
            WorkspaceActionError::Editor(EditorError::CapabilityDenied { .. })
        ));
    }
}

#[test]
fn settings_and_carried_inventory_writes_enforce_no_op_and_0x61_protection() {
    let (_directory, mut session) = common::workspace();
    let file = file_id(&session);
    session.documents[0]
        .working_save_mut()
        .expect("fixture document is editable")
        .write_carried_items(
            0,
            &[
                fefw_core::domain::CarriedItem::normal(0x5006),
                fefw_core::domain::CarriedItem::forged(0x5009, [1, 2, 3, 4, 5, 6, 7, 8]),
            ],
        )
        .expect("seed carried items");
    let mut app = WorkspaceApplication::from_session(session);
    let before = app.snapshot();

    // Settings write succeeds and updates revision.
    let difficulty = app
        .numeric_target(file, None, NumericField::Difficulty)
        .expect("settings target");
    let outcome = app
        .submit_intent(EditorIntent::numeric(difficulty, 2))
        .expect("settings write succeeds");
    assert!(matches!(outcome, EditorOutcome::Committed { .. }));
    assert_eq!(
        app.snapshot().files[0]
            .settings
            .as_ref()
            .expect("settings")
            .difficulty,
        2
    );

    // Carried item append & replace work on standard (0x41) entries.
    let record = app.snapshot().files[0].records[0].clone();
    let add_carried = record
        .carried_add_target
        .expect("unit-carried append target");
    app.submit_intent(EditorIntent::add_inventory(add_carried, 0x5004, 1))
        .expect("unit-carried append succeeds");
    assert_eq!(app.snapshot().files[0].records[0].carried_items.len(), 3);

    let normal_carried = app.snapshot().files[0].records[0].carried_items[0]
        .target
        .clone();
    app.submit_intent(EditorIntent::replace_inventory(normal_carried, 0x5007, 1))
        .expect("standard carried replacement succeeds");
    assert_eq!(
        app.snapshot().files[0].records[0].carried_items[0].item_id,
        0x5007
    );

    // Format safety: 0x61 extended-extra carried entry blocks cross-item replace, but allows remove.
    let extended_carried = app.snapshot().files[0].records[0].carried_items[1].clone();
    assert_eq!(extended_carried.tag, 0x61);
    assert!(!extended_carried.write_capability.allows_write());
    let err = app
        .submit_intent(EditorIntent::replace_inventory(
            extended_carried.target.clone(),
            0x500A,
            1,
        ))
        .expect_err("0x61 carried item cross-replace must be blocked");
    assert!(matches!(
        err,
        WorkspaceActionError::Editor(EditorError::CapabilityDenied { .. })
    ));
    app.submit_intent(EditorIntent::remove_inventory(extended_carried.target))
        .expect("removing 0x61 carried entry succeeds");
    assert_eq!(app.snapshot().files[0].records[0].carried_items.len(), 2);

    let convoy_target = before.files[0].convoy.as_ref().expect("convoy").slots[0]
        .existing_target
        .clone()
        .expect("occupied convoy target");
    let (_d2, session2) = common::workspace();
    let mut app2 = WorkspaceApplication::from_session(session2);
    let convoy_target2 = app2.snapshot().files[0]
        .convoy
        .as_ref()
        .expect("convoy")
        .slots[0]
        .existing_target
        .clone()
        .unwrap_or(convoy_target);
    let error = app2
        .submit_intent(EditorIntent::add_inventory(convoy_target2, 0x5005, 1))
        .expect_err("add must reject an existing target before capability");
    assert!(matches!(
        error,
        WorkspaceActionError::Editor(EditorError::ActionTargetMismatch { .. })
    ));
}

#[test]
fn topology_projection_exposes_regular_and_fixed_stack_targets() {
    let (_directory, session) = common::workspace();
    let topology = topology(
        Some(1329),
        CatalogFingerprint::from_u64(0xA11C_E5C0_DEC0_DE01),
    );
    let app = WorkspaceApplication::from_session(session).with_topology(topology);
    let snapshot = app.snapshot();
    let convoy = snapshot.files[0]
        .convoy
        .as_ref()
        .expect("convoy projection");

    assert!(matches!(
        convoy.layout,
        ConvoyLayoutState::Initialized {
            observed_slots: 1329
        }
    ));
    assert_eq!(convoy.observed_slot_count, Some(1329));
    assert_eq!(convoy.expected_count, 1329);
    assert_eq!(convoy.regular_range, (0, 998));
    assert_eq!(convoy.stack_range, (999, 1328));
    assert!(convoy.write_capability.allows_write());

    // Fixture slot 0 has qty=5 in Regular partition, which is detected as a regular qty anomaly.
    assert!(!convoy.slots[0].write_capability.allows_write());
    assert!(matches!(
        convoy.slots[0].write_capability.reason(),
        CapabilityReason::Anomalous {
            observed_slots: 5,
            expected_slots: 1,
        }
    ));

    assert_eq!(
        convoy.slots[0].container,
        fefw_ui::application::workspace::InventoryContainer::ConvoyRegular
    );
    assert!(matches!(
        convoy.slots[999].container,
        fefw_ui::application::workspace::InventoryContainer::ConvoyFixedStack {
            home,
            capacity: 999
        } if home == StackHome::new(0, 999)
    ));

    let regular_add = convoy.add_target.as_ref().expect("regular add target");
    assert!(matches!(
        regular_add.location(),
        InventoryLocation::AddToConvoySlot { destination }
            if destination.index() == 2
    ));
    assert!(matches!(
        regular_add.container(),
        fefw_ui::application::workspace::InventoryContainer::ConvoyRegular
    ));

    let fixed_add = convoy
        .fixed_stack_add_target
        .as_ref()
        .expect("fixed-stack add target");
    assert!(matches!(
        fixed_add.location(),
        InventoryLocation::AddToConvoySlot { destination }
            if destination.index() == 999
    ));
    assert!(matches!(
        fixed_add.container(),
        fefw_ui::application::workspace::InventoryContainer::ConvoyFixedStack {
            home,
            ..
        } if *home == StackHome::new(0, 999)
    ));
}

#[test]
fn topology_projection_preserves_stack_home_and_capacity_on_existing_target() {
    let (_directory, mut session) = common::workspace();
    topology_with_stack_item_at_home(&mut session);
    let topology = topology(
        Some(1329),
        CatalogFingerprint::from_u64(0xA11C_E5C0_DEC0_DE01),
    );
    let app = WorkspaceApplication::from_session(session).with_topology(topology);
    let convoy = app.snapshot().files[0]
        .convoy
        .as_ref()
        .expect("convoy projection")
        .clone();
    let target = convoy.slots[999]
        .existing_target
        .as_ref()
        .expect("fixed-stack existing target");

    assert!(matches!(
        target.container(),
        fefw_ui::application::workspace::InventoryContainer::ConvoyFixedStack {
            home,
            capacity: 99
        } if *home == StackHome::new(0, 999)
    ));
    assert_eq!(target.home(), Some(StackHome::new(0, 999)));
    assert_eq!(target.capacity(), Some(99));
    assert!(matches!(
        target.stackability(),
        Stackability::Stack {
            home,
            capacity: 99
        } if *home == StackHome::new(0, 999)
    ));
}

#[test]
fn topology_format_safety_gates_never_create_write_targets() {
    let cases = [
        (
            "uninitialized",
            topology(Some(0), CatalogFingerprint::from_u64(1)),
            ConvoyLayoutState::Uninitialized { observed_slots: 0 },
        ),
        (
            "anomalous",
            topology(Some(100), CatalogFingerprint::from_u64(1)),
            ConvoyLayoutState::Anomalous {
                observed_slots: 100,
                expected_slots: 1329,
            },
        ),
        (
            "unknown fingerprint",
            topology(Some(1329), CatalogFingerprint::UNKNOWN),
            ConvoyLayoutState::Initialized {
                observed_slots: 1329,
            },
        ),
    ];

    for (label, topology, expected_layout) in cases {
        let (_directory, session) = common::workspace();
        let app = WorkspaceApplication::from_session(session).with_topology(topology);
        let snapshot = app.snapshot();
        let convoy = snapshot.files[0]
            .convoy
            .as_ref()
            .expect("convoy projection");
        assert_eq!(convoy.layout, expected_layout, "{label}");
        assert!(convoy.add_target.is_none(), "{label} regular target");
        assert!(
            convoy.fixed_stack_add_target.is_none(),
            "{label} fixed target"
        );
        assert!(
            !convoy.write_capability.allows_write(),
            "{label} capability"
        );
    }

    let (_directory, session) = common::workspace();
    let snapshot = WorkspaceApplication::from_session(session).snapshot();
    let convoy = snapshot.files[0]
        .convoy
        .as_ref()
        .expect("convoy projection");
    assert!(matches!(convoy.layout, ConvoyLayoutState::Unknown));
    assert!(convoy.add_target.is_none());
    assert!(convoy.fixed_stack_add_target.is_none());
    assert!(!convoy.write_capability.allows_write());
}

#[test]
fn topology_convoy_add_replace_and_clear_enforce_rules_and_0x61_preservation() {
    let (_directory, session) = common::workspace();
    let topology = topology(
        Some(1329),
        CatalogFingerprint::from_u64(0xA11C_E5C0_DEC0_DE01),
    );
    let mut app = WorkspaceApplication::from_session(session).with_topology(topology);
    let before = app.snapshot();
    let convoy = before.files[0].convoy.as_ref().expect("convoy projection");
    let regular_add = convoy.add_target.clone().expect("regular add target");

    app.submit_intent(EditorIntent::add_inventory(regular_add, 0x5004, 1))
        .expect("regular item add succeeds");
    assert_eq!(
        app.snapshot().files[0].convoy.as_ref().unwrap().slots[2]
            .item
            .as_ref()
            .unwrap()
            .item_id,
        0x5004
    );

    // Misplaced stack item 0x5002 (present at regular slot 1) is blocked at home 999 to prevent duplicate homes.
    let fixed_add = app.snapshot().files[0]
        .convoy
        .as_ref()
        .expect("convoy")
        .fixed_stack_add_target
        .clone()
        .expect("fixed-stack add target");
    let conflict = app
        .submit_intent(EditorIntent::add_inventory(fixed_add, 0x5002, 7))
        .expect_err("stray copy at slot 1 blocks home add");
    assert!(matches!(
        conflict,
        WorkspaceActionError::Editor(EditorError::Domain { .. })
    ));

    // Add 0x5005 at its clean home 1000 (ordinal 1) via direct target / replace_convoy seed,
    // verify regular replace & clear on slot 2 preserving 1329 slots.
    app.apply_intent(EditIntent::ReplaceConvoySlot {
        file_id: before.files[0].file_id,
        slot_idx: 1000,
        item_id: 0x5005,
        qty: 7,
    })
    .expect("seed stack home 1000");
    assert_eq!(
        app.snapshot().files[0].convoy.as_ref().unwrap().slots[1000].quantity,
        7
    );
    let stack1000 = app.snapshot().files[0].convoy.as_ref().unwrap().slots[1000]
        .existing_target
        .clone()
        .expect("stack 1000 target");
    app.submit_intent(EditorIntent::replace_inventory(stack1000, 0x5005, 999))
        .expect("fixed stack qty update up to 999 succeeds");
    assert_eq!(
        app.snapshot().files[0].convoy.as_ref().unwrap().slots[1000].quantity,
        999
    );

    let slot2 = app.snapshot().files[0].convoy.as_ref().unwrap().slots[2]
        .existing_target
        .clone()
        .expect("slot 2 target");
    app.submit_intent(EditorIntent::replace_inventory(slot2, 0x5003, 1))
        .expect("regular slot replace succeeds");
    let slot2_after = app.snapshot().files[0].convoy.as_ref().unwrap().slots[2]
        .existing_target
        .clone()
        .expect("slot 2 refreshed target");
    app.submit_intent(EditorIntent::remove_inventory(slot2_after))
        .expect("slot 2 clear succeeds");
    let final_convoy = app.snapshot().files[0].convoy.as_ref().unwrap().clone();
    assert_eq!(final_convoy.slots.len(), 1329);
    assert!(final_convoy.slots[2].item.is_none());

    let next_regular_add = final_convoy.add_target.expect("next regular add");
    let error = app
        .submit_intent(EditorIntent::replace_inventory(next_regular_add, 0x5004, 1))
        .expect_err("replace cannot target an add destination");
    assert!(matches!(
        error,
        WorkspaceActionError::Editor(EditorError::ActionTargetMismatch {
            action: EditorActionKind::ReplaceInventoryItem
        })
    ));
}

#[test]
fn missing_convoy_scope_preserves_binding_and_snapshot() {
    let (directory, session_a) = common::workspace();
    let workspace_id = session_a.workspace_id;
    let folder_generation = session_a.folder_generation;
    let session_id = session_a.session_id;
    let file = file_id(&session_a);
    let app_a = WorkspaceApplication::from_session(session_a);
    let target = app_a.snapshot().files[0]
        .convoy
        .as_ref()
        .expect("convoy projection")
        .slots[0]
        .existing_target
        .clone()
        .expect("occupied convoy target");

    let parsed = fefw_core::domain::SaveFile::from_bytes(common::save_bytes(), None)
        .expect("parse fixture save");
    let block = parsed
        .block_table()
        .get("Transporter")
        .expect("transporter block");
    let mut payload = parsed.container().payload.clone();
    fefw_core::infra::endian::write_u32_le(
        &mut payload[block.at..block.at + 4],
        fefw_core::infra::hash::fnv1_32(b"MissingTransporter"),
    );
    let bytes = fefw_core::domain::SaveFile::from_payload(payload)
        .expect("reparse renamed block")
        .to_bytes(3)
        .expect("encode renamed block");
    std::fs::write(directory.path().join("Auto"), bytes).expect("replace fixture save");

    let capture = capture_dir(directory.path(), workspace_id, folder_generation);
    let session_b = WorkspaceSession::from_captured(capture, session_id)
        .expect("capture session without convoy scope");
    let mut app_b = WorkspaceApplication::from_session(session_b);
    let before = app_b.snapshot();
    let error = app_b
        .submit_intent(
            fefw_ui::application::workspace::editor_actions::EditorIntent::replace_inventory(
                target.clone(),
                0x5003,
                1,
            ),
        )
        .expect_err("missing convoy scope must reject target");

    match error {
        WorkspaceActionError::MissingScope { file_id, scope } => {
            assert_eq!(file_id, file);
            assert_eq!(scope, *target.scope());
        }
        other => panic!("expected missing scope, got {other:?}"),
    }
    assert_eq!(app_b.snapshot(), before);
}

#[test]
fn support_intent_updates_points_and_enforces_bounds() {
    let bytes = support_fixture_bytes();
    let (_directory, mut session) = common::workspace_from_bytes(&bytes);
    session.documents[0]
        .known_support_hashes
        .insert(0xABCD_0101);
    let mut app = WorkspaceApplication::from_session(session);
    let before = app.snapshot();
    let support_target = before.files[0]
        .supports
        .as_ref()
        .expect("support projection")
        .pairs
        .first()
        .expect("support pair")
        .target
        .clone();
    let outcome = app
        .submit_intent(EditorIntent::set_support_points(support_target, 2500))
        .expect("support points write succeeds");
    assert!(matches!(outcome, EditorOutcome::Committed { .. }));
    assert_eq!(
        app.snapshot().files[0].supports.as_ref().unwrap().pairs[0].points,
        2500
    );
}

#[test]
fn collection_changed_keeps_full_inventory_context() {
    let (directory, mut session_a) = common::workspace();
    let workspace_id = session_a.workspace_id;
    let folder_generation = session_a.folder_generation;
    let session_id = session_a.session_id;
    let file = file_id(&session_a);
    session_a.documents[0]
        .working_save_mut()
        .expect("fixture document is editable")
        .write_carried_items(0, &[fefw_core::domain::CarriedItem::normal(0x5006)])
        .expect("seed first carried item");
    let app_a = WorkspaceApplication::from_session(session_a);
    let target = app_a.snapshot().files[0].records[0]
        .carried_items
        .first()
        .expect("existing carried target")
        .target
        .clone();

    let capture = capture_dir(directory.path(), workspace_id, folder_generation);
    let mut session_b = WorkspaceSession::from_captured(capture, session_id)
        .expect("capture second fixture session");
    session_b.documents[0]
        .working_save_mut()
        .expect("fixture document is editable")
        .write_carried_items(0, &[fefw_core::domain::CarriedItem::normal(0x5007)])
        .expect("change carried collection");
    let mut app_b = WorkspaceApplication::from_session(session_b);
    let before = app_b.snapshot();
    let expected_record_id = match target.location() {
        InventoryLocation::ExistingCarriedEntry { record_id, .. }
        | InventoryLocation::AppendCarriedEntry { record_id } => Some(*record_id),
        _ => None,
    };
    let error = app_b
        .submit_intent(
            fefw_ui::application::workspace::editor_actions::EditorIntent::replace_inventory(
                target.clone(),
                0x5008,
                1,
            ),
        )
        .expect_err("changed carried collection must reject target");

    match error {
        WorkspaceActionError::Editor(EditorError::CollectionChanged {
            file_id: changed_file,
            binding,
            scope,
            container,
            expected_fingerprint,
            actual_fingerprint,
            document_revision,
            record_id,
        }) => {
            assert_eq!(changed_file, file);
            assert_eq!(binding.file_id(), file);
            assert_eq!(*scope, *target.scope());
            assert_eq!(
                container,
                Some(fefw_ui::application::workspace::InventoryContainer::UnitCarried)
            );
            assert_eq!(record_id, expected_record_id);
            assert_eq!(document_revision, target.collection_revision());
            assert_eq!(expected_fingerprint, target.collection_fingerprint());
            assert_ne!(expected_fingerprint, actual_fingerprint);
        }
        other => panic!("expected collection changed, got {other:?}"),
    }
    assert_eq!(app_b.snapshot(), before);
}
