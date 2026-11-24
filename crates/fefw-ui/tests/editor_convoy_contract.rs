//! F05 convoy contract tests for the W1 topology-aware, read-only view model.
//!
//! These tests cover the observable counterexamples that do not require a real
//! game save: stable `SlotKey` after sorting, cross-file slot separation,
//! all-or-nothing regular capacity, fixed-home stack edits, unknown metadata,
//! and stale revision/topology/catalog rejection.

mod support;

use std::cell::RefCell;
use std::fs;
use std::path::Path;
use std::rc::Rc;

use fefw_assets::ItemKind;
use fefw_core::app::workspace::operations::WorkspaceApplication;
use fefw_core::app::workspace::read_model::{ConvoyView, FileSnapshot};
use fefw_core::app::workspace::{
    CoveragePolicy, FileId, FolderGeneration, SessionId, WorkspaceId, WorkspaceSession,
};
use fefw_core::domain::convoy_topology::{
    CapabilityReason, CatalogFingerprint, ConvoyLayoutState, EditAction, EvidenceLevel,
    EvidenceProfile, FormatFamily, MemberPath, PayloadPath, ScopeId, StackHome, Stackability,
    StackabilityUnknownReason,
};
use fefw_core::domain::{CONVOY_CAPACITY, CarriedItem, ConvoySlot, SaveFile};
use fefw_core::infra::workspace_reader::WorkspaceReader;
use fefw_ui::ui::ReadOnlyState;
use fefw_ui::views::convoy::{
    ConvoyCategory, ConvoyOrder, ConvoyPartition, ConvoyPlanKind, ConvoyPlanPreview,
    ConvoyReasonDetail, ConvoyRowLabel, ConvoyScopeData, ConvoyViewProps, ConvoyViewStateKey,
    ConvoyViewStatePort, PlanRejection, capability_reason_detail, display_topology,
    empty_regular_indexes, filter_rows, missing_scope_detail, project_rows,
    regular_quantity_anomaly_detail, row_for_slot, sort_rows, stackability_detail,
    stackability_unknown_detail,
};
use tempfile::tempdir;

const REGULAR_ITEM: u32 = 0x5001;
const STACK_ITEM: u32 = 0x5102;
const SECOND_STACK_ITEM: u32 = 0x5103;

fn topology(
    observed: Option<u16>,
    catalog: CatalogFingerprint,
    rules: impl IntoIterator<Item = (u32, Stackability)>,
) -> fefw_core::domain::ConvoyTopology {
    let mut profile = EvidenceProfile::new(
        "wp07-test",
        Some(131_072),
        FormatFamily::Transporter999Plus330,
        1,
        ScopeId::main_transporter(),
        catalog,
        EvidenceLevel::GameValidated,
    );
    for action in EditAction::ALL {
        profile = profile.with_action_evidence(action, EvidenceLevel::GameValidated);
    }
    fefw_core::domain::ConvoyTopology::try_new_131072(profile, observed, rules)
        .expect("valid test topology")
}

fn default_rules() -> Vec<(u32, Stackability)> {
    vec![
        (REGULAR_ITEM, Stackability::Regular),
        (
            STACK_ITEM,
            Stackability::Stack {
                home: StackHome::new(0, 999),
                capacity: 99,
            },
        ),
        (
            SECOND_STACK_ITEM,
            Stackability::Stack {
                home: StackHome::new(1, 1000),
                capacity: 999,
            },
        ),
    ]
}

fn confirmed() -> fefw_core::domain::ConvoyTopology {
    topology(
        Some(1329),
        CatalogFingerprint::from_u64(0xA11C_E5C0_DEC0_DE01),
        default_rules(),
    )
}

fn write_save(directory: &Path, name: &str, edit: impl FnOnce(&mut Vec<ConvoySlot>)) {
    let mut save =
        SaveFile::from_bytes(support::synthetic_save_bytes(), None).expect("synthetic save");
    let mut slots = save
        .convoy()
        .expect("convoy parse")
        .expect("convoy block")
        .slots;
    assert_eq!(slots.len(), CONVOY_CAPACITY);
    edit(&mut slots);
    save.replace_convoy(&slots).expect("replace convoy");
    fs::write(directory.join(name), save.to_bytes(3).expect("encode save")).expect("write save");
}

fn session_from(directory: &Path) -> WorkspaceSession {
    let captured = WorkspaceReader::with_default_config()
        .capture_workspace(
            directory,
            WorkspaceId::from_folder_path(directory),
            FolderGeneration::initial(),
            &CoveragePolicy::managed_files_v2(),
        )
        .expect("capture workspace");
    WorkspaceSession::from_captured(captured, SessionId::new()).expect("workspace session")
}

fn lookup_file_id(session: &WorkspaceSession, name: &str) -> FileId {
    session
        .documents
        .iter()
        .find(|document| document.entry.display_path.ends_with(name))
        .unwrap_or_else(|| panic!("missing fixture {name}"))
        .entry
        .file_id
}

fn snapshot(app: &WorkspaceApplication, file_id: FileId) -> (FileSnapshot, ConvoyView) {
    let file = app.file_snapshot(file_id).expect("file snapshot");
    let convoy = file.convoy.clone().expect("convoy view");
    (file, convoy)
}

fn label(item_id: u32) -> ConvoyRowLabel {
    ConvoyRowLabel {
        name: match item_id {
            REGULAR_ITEM => "Alpha".to_owned(),
            STACK_ITEM => "Zulu".to_owned(),
            _ => format!("Item {item_id:08X}"),
        },
        kind: ItemKind::Sword,
        kind_label: "Sword".to_owned(),
    }
}

#[test]
fn topology_exposes_regular_999_and_fixed_stack_330_ranges() {
    let directory = tempdir().expect("temporary directory");
    write_save(directory.path(), "Auto", |_| {});
    let session = session_from(directory.path());
    let file_id = lookup_file_id(&session, "Auto");
    let app = WorkspaceApplication::from_session(session).with_topology(confirmed());
    let (file, convoy) = snapshot(&app, file_id);
    let data = ConvoyScopeData {
        file: file.clone(),
        convoy: convoy.clone(),
    };

    assert_eq!(convoy.regular_range, (0, 998));
    assert_eq!(convoy.stack_range, (999, 1328));
    assert!(matches!(
        convoy.layout,
        ConvoyLayoutState::Initialized {
            observed_slots: 1329
        }
    ));
    assert_eq!(data.capacity(ConvoyPartition::Regular).total, 999);
    assert_eq!(data.capacity(ConvoyPartition::Stacks).total, 330);
    assert_eq!(data.capacity(ConvoyPartition::Stacks).free(), 330);
}

#[test]
fn sorting_after_name_change_keeps_the_physical_slot_key() {
    let directory = tempdir().expect("temporary directory");
    write_save(directory.path(), "Auto", |slots| {
        slots[0] = ConvoySlot::new(1, CarriedItem::normal(STACK_ITEM));
        slots[1] = ConvoySlot::new(1, CarriedItem::normal(REGULAR_ITEM));
    });
    let session = session_from(directory.path());
    let file_id = lookup_file_id(&session, "Auto");
    let app = WorkspaceApplication::from_session(session).with_topology(confirmed());
    let (file, convoy) = snapshot(&app, file_id);

    let mut rows = project_rows(&convoy, ConvoyPartition::Regular, label);
    sort_rows(&mut rows, ConvoyOrder::Name);

    // Alpha is physically slot 1 and sorts before Zulu at slot 0.
    assert_eq!(rows[0].name, "Alpha");
    assert_eq!(rows[0].slot_index, 1);
    assert_eq!(rows[0].slot.index(), 1);
    let zulu = rows
        .iter()
        .find(|row| row.name == "Zulu")
        .expect("Zulu row");
    assert_eq!(zulu.slot_index, 0);
    assert_eq!(zulu.slot.index(), 0);

    let selected = row_for_slot(&rows, rows[0].slot_index).expect("selected physical row");
    let plan = ConvoyPlanPreview::clear(&file, &convoy, selected.slot_index)
        .expect("clear plan for the selected row");
    assert_eq!(plan.affected[0].slot.index(), 1);
    assert_eq!(plan.affected[0].before_item, Some(REGULAR_ITEM));
    assert_eq!(plan.affected[0].after_item, None);
    assert_eq!(plan.affected[0].after_quantity, 0);
    assert_eq!(convoy.slots.len(), CONVOY_CAPACITY);
}

#[test]
fn regular_add_requires_n_empty_slots_and_rejects_the_whole_request() {
    let directory = tempdir().expect("temporary directory");
    write_save(directory.path(), "Auto", |slots| {
        for (index, slot) in slots.iter_mut().take(997).enumerate() {
            *slot = ConvoySlot::new(1, CarriedItem::normal(0x7000 + index as u32));
        }
        for slot in slots.iter_mut().skip(997).take(2) {
            *slot = ConvoySlot::empty();
        }
        for slot in slots.iter_mut().skip(999) {
            *slot = ConvoySlot::empty();
        }
    });
    let session = session_from(directory.path());
    let file_id = lookup_file_id(&session, "Auto");
    let app = WorkspaceApplication::from_session(session).with_topology(confirmed());
    let (file, convoy) = snapshot(&app, file_id);

    assert_eq!(empty_regular_indexes(&convoy), vec![997, 998]);
    let rejection = ConvoyPlanPreview::add_regular(&file, &convoy, REGULAR_ITEM, 3)
        .expect_err("three copies cannot fit two slots");
    assert_eq!(
        rejection,
        PlanRejection::Capacity {
            requested: 3,
            available: 2,
        }
    );

    let plan =
        ConvoyPlanPreview::add_regular(&file, &convoy, REGULAR_ITEM, 2).expect("two copies fit");
    assert_eq!(plan.affected_indexes(), vec![997, 998]);
    assert!(plan.affected.iter().all(|slot| {
        slot.before_item.is_none()
            && slot.before_quantity == 0
            && slot.after_item == Some(REGULAR_ITEM)
            && slot.after_quantity == 1
    }));
    assert!(
        plan.intent.is_none(),
        "two copies need one batch target per slot; WP02 has no ConvoyPlan batch API yet"
    );

    let single =
        ConvoyPlanPreview::add_regular(&file, &convoy, REGULAR_ITEM, 1).expect("one copy fits");
    assert_eq!(single.affected_indexes(), vec![997]);
    assert!(
        single.intent.is_some(),
        "the first empty slot has a typed target"
    );
    assert!(matches!(
        ConvoyPlanPreview::add_regular(&file, &convoy, REGULAR_ITEM, 0),
        Err(PlanRejection::InvalidQuantity)
    ));
}

#[test]
fn fixed_stack_uses_its_home_and_capacity_without_touching_regular_slots() {
    let directory = tempdir().expect("temporary directory");
    write_save(directory.path(), "Auto", |slots| {
        slots[999] = ConvoySlot::new(98, CarriedItem::normal(STACK_ITEM));
        slots[1000] = ConvoySlot::empty();
        slots[1001] = ConvoySlot::empty();
    });
    let session = session_from(directory.path());
    let file_id = lookup_file_id(&session, "Auto");
    let app = WorkspaceApplication::from_session(session).with_topology(confirmed());
    let (file, convoy) = snapshot(&app, file_id);

    let overflow =
        ConvoyPlanPreview::add_stack(&file, &convoy, STACK_ITEM, 2).expect_err("98 + 2 exceeds 99");
    assert_eq!(
        overflow,
        PlanRejection::StackOverflow {
            item_id: STACK_ITEM,
            current: 98,
            capacity: 99,
            remaining: 1,
        }
    );

    let plan =
        ConvoyPlanPreview::add_stack(&file, &convoy, STACK_ITEM, 1).expect("one fits the home");
    assert_eq!(plan.affected_indexes(), vec![999]);
    assert_eq!(plan.affected[0].before_quantity, 98);
    assert_eq!(plan.affected[0].after_quantity, 99);
    assert_eq!(plan.affected[0].home, Some(StackHome::new(0, 999)));
    assert_eq!(plan.affected[0].capacity, Some(99));

    let unheld = ConvoyPlanPreview::add_stack(&file, &convoy, SECOND_STACK_ITEM, 7)
        .expect("an unheld stack uses its own empty home");
    assert_eq!(unheld.affected_indexes(), vec![1000]);
    assert_eq!(unheld.affected[0].before_item, None);
    assert_eq!(unheld.affected[0].after_quantity, 7);
    assert_eq!(unheld.affected[0].home, Some(StackHome::new(1, 1000)));

    assert_eq!(
        ConvoyPlanPreview::add_stack(&file, &convoy, STACK_ITEM, 0),
        Err(PlanRejection::InvalidQuantity)
    );
    assert!(matches!(
        ConvoyPlanPreview::add_stack(&file, &convoy, REGULAR_ITEM, 1),
        Err(PlanRejection::StackItemRequired { .. })
    ));

    let set = ConvoyPlanPreview::set_stack(&file, &convoy, 999, 99).expect("set to the cap");
    assert_eq!(
        set.kind,
        ConvoyPlanKind::SetStack {
            item_id: STACK_ITEM,
            quantity: 99,
        }
    );
    assert!(matches!(
        ConvoyPlanPreview::set_stack(&file, &convoy, 999, 100),
        Err(PlanRejection::QuantityOutOfRange { capacity: 99 })
    ));

    let clear = ConvoyPlanPreview::clear(&file, &convoy, 999).expect("clear the home");
    assert_eq!(clear.affected[0].after_item, None);
    assert_eq!(clear.affected[0].after_quantity, 0);
    assert_eq!(clear.affected[0].home, Some(StackHome::new(0, 999)));
    assert_eq!(convoy.slots.len(), CONVOY_CAPACITY);
}

#[test]
fn occupied_or_duplicate_home_is_rejected_without_implicit_migration() {
    let directory = tempdir().expect("temporary directory");
    write_save(directory.path(), "Auto", |slots| {
        slots[999] = ConvoySlot::new(1, CarriedItem::normal(0x6000));
        slots[1000] = ConvoySlot::empty();
        slots[1001] = ConvoySlot::empty();
    });
    let session = session_from(directory.path());
    let file_id = lookup_file_id(&session, "Auto");
    let app = WorkspaceApplication::from_session(session).with_topology(confirmed());
    let (file, convoy) = snapshot(&app, file_id);

    assert!(matches!(
        ConvoyPlanPreview::add_stack(&file, &convoy, STACK_ITEM, 1),
        Err(PlanRejection::HomeConflict {
            item_id: STACK_ITEM,
            actual_item: 0x6000,
            home,
        }) if home == StackHome::new(0, 999)
    ));

    let (duplicate_file, duplicate_convoy) = {
        write_save(directory.path(), "Manual1", |slots| {
            slots[999] = ConvoySlot::new(1, CarriedItem::normal(STACK_ITEM));
            slots[1000] = ConvoySlot::empty();
            slots[1001] = ConvoySlot::new(1, CarriedItem::normal(STACK_ITEM));
        });
        let session = session_from(directory.path());
        let file_id = lookup_file_id(&session, "Manual1");
        let app = WorkspaceApplication::from_session(session).with_topology(confirmed());
        snapshot(&app, file_id)
    };
    assert!(matches!(
        ConvoyPlanPreview::add_stack(&duplicate_file, &duplicate_convoy, STACK_ITEM, 1),
        Err(PlanRejection::DuplicateHome {
            item_id: STACK_ITEM,
            first_slot: 999,
            second_slot: 1001,
        })
    ));
}

#[test]
fn uninitialized_anomalous_unknown_and_unknown_stackability_are_read_only() {
    let directory = tempdir().expect("temporary directory");
    write_save(directory.path(), "Auto", |_| {});

    for (observed, expected) in [
        (
            Some(0),
            ConvoyLayoutState::Uninitialized { observed_slots: 0 },
        ),
        (
            Some(100),
            ConvoyLayoutState::Anomalous {
                observed_slots: 100,
                expected_slots: 1329,
            },
        ),
    ] {
        let session = session_from(directory.path());
        let file_id = lookup_file_id(&session, "Auto");
        let app = WorkspaceApplication::from_session(session).with_topology(topology(
            observed,
            CatalogFingerprint::from_u64(1),
            default_rules(),
        ));
        let (file, convoy) = snapshot(&app, file_id);
        assert_eq!(convoy.layout, expected);
        let data = ConvoyScopeData {
            file: file.clone(),
            convoy: convoy.clone(),
        };
        assert!(!data.read_only_state().is_editable());
        match expected {
            ConvoyLayoutState::Uninitialized { .. } => {
                assert_eq!(
                    data.layout_detail().key(),
                    "convoy.rule.layout_uninitialized"
                );
                assert_eq!(
                    data.layout_detail().placeholders(),
                    vec![("observed", "0".to_owned())]
                );
            }
            ConvoyLayoutState::Anomalous { .. } => {
                assert_eq!(data.layout_detail().key(), "convoy.rule.layout_anomalous");
                assert_eq!(
                    data.layout_detail().placeholders(),
                    vec![
                        ("observed", "100".to_owned()),
                        ("expected", "1329".to_owned())
                    ]
                );
            }
            _ => {}
        }
        assert!(matches!(
            ConvoyPlanPreview::add_regular(&file, &convoy, REGULAR_ITEM, 1),
            Err(PlanRejection::InitializedRequired { .. } | PlanRejection::LayoutAnomalous { .. })
        ));
    }

    let session = session_from(directory.path());
    let file_id = lookup_file_id(&session, "Auto");
    let app = WorkspaceApplication::from_session(session)
        .with_topology(fefw_core::domain::ConvoyTopology::unknown());
    let (file, convoy) = snapshot(&app, file_id);
    assert_eq!(convoy.layout, ConvoyLayoutState::Unknown);
    let unknown_data = ConvoyScopeData {
        file: file.clone(),
        convoy: convoy.clone(),
    };
    assert_eq!(
        unknown_data.layout_detail().key(),
        "convoy.rule.layout_unknown"
    );
    assert!(matches!(
        ConvoyPlanPreview::add_regular(&file, &convoy, REGULAR_ITEM, 1),
        Err(PlanRejection::LayoutUnknown)
    ));

    let session = session_from(directory.path());
    let file_id = lookup_file_id(&session, "Auto");
    let unknown_rules = topology(Some(1329), CatalogFingerprint::UNKNOWN, default_rules());
    let app = WorkspaceApplication::from_session(session).with_topology(unknown_rules);
    let (file, convoy) = snapshot(&app, file_id);
    let data = ConvoyScopeData {
        file: file.clone(),
        convoy: convoy.clone(),
    };
    assert!(matches!(
        data.read_only_state(),
        ReadOnlyState::EvidenceRequired { .. }
    ));
    assert_eq!(
        data.layout_detail().key(),
        "convoy.rule.layout_initialized_preview"
    );
    assert!(matches!(
        convoy.slots[0].stackability,
        Stackability::Unknown {
            reason: StackabilityUnknownReason::UnknownCatalogFingerprint
        }
    ));
    assert!(matches!(
        ConvoyPlanPreview::add_stack(&file, &convoy, STACK_ITEM, 1),
        Err(PlanRejection::UnknownStackability {
            reason: StackabilityUnknownReason::UnknownCatalogFingerprint,
            ..
        })
    ));
}

#[test]
fn a_plan_expires_after_revision_collection_or_topology_change() {
    let directory = tempdir().expect("temporary directory");
    write_save(directory.path(), "Auto", |slots| {
        slots[999] = ConvoySlot::new(98, CarriedItem::normal(STACK_ITEM));
        slots[1000] = ConvoySlot::empty();
    });
    let session = session_from(directory.path());
    let file_id = lookup_file_id(&session, "Auto");
    let app = WorkspaceApplication::from_session(session).with_topology(confirmed());
    let (file, convoy) = snapshot(&app, file_id);
    let plan = ConvoyPlanPreview::add_stack(&file, &convoy, STACK_ITEM, 1).expect("plan");
    assert_eq!(plan.validate_for(&file, &convoy), Ok(()));

    let mut changed_file = file.clone();
    changed_file.document_revision = changed_file.document_revision.next();
    assert!(matches!(
        plan.validate_for(&changed_file, &convoy),
        Err(PlanRejection::StaleDocument { .. })
    ));

    let mut changed_collection = convoy.clone();
    changed_collection.collection_revision = changed_collection.collection_revision.next();
    assert!(matches!(
        plan.validate_for(&file, &changed_collection),
        Err(PlanRejection::StaleCollection { .. })
    ));

    let mut changed_scope = convoy.clone();
    changed_scope.scope = ScopeId::new(
        PayloadPath::Main,
        MemberPath::named(["DifferentTransporter"]),
    );
    assert!(matches!(
        plan.validate_for(&file, &changed_scope),
        Err(PlanRejection::StaleScope { .. })
    ));

    let mut partial = convoy.clone();
    partial.slots.truncate(999);
    assert!(matches!(
        plan.validate_for(&file, &partial),
        Err(PlanRejection::MissingSlot { slot_index: 999 })
    ));

    let second_session = session_from(directory.path());
    let second_file_id = lookup_file_id(&second_session, "Auto");
    let other_topology = topology(
        Some(1329),
        CatalogFingerprint::from_u64(0xDEAD_BEEF_CAFE_0001),
        default_rules(),
    );
    let other_app =
        WorkspaceApplication::from_session(second_session).with_topology(other_topology);
    let (_, other_convoy) = snapshot(&other_app, second_file_id);
    assert!(matches!(
        plan.validate_for(&file, &other_convoy),
        Err(PlanRejection::StaleTopology { .. })
    ));

    let mut changed_slot = convoy.clone();
    changed_slot.slots[999].quantity = 99;
    assert!(matches!(
        plan.validate_for(&file, &changed_slot),
        Err(PlanRejection::SlotChanged {
            expected_quantity: 98,
            actual_quantity: 99,
            ..
        })
    ));
}

#[test]
fn same_physical_index_in_two_files_never_crosses_the_file_binding() {
    let directory = tempdir().expect("temporary directory");
    write_save(directory.path(), "Auto", |_| {});
    write_save(directory.path(), "Manual1", |_| {});
    let session = session_from(directory.path());
    let first = lookup_file_id(&session, "Auto");
    let second = lookup_file_id(&session, "Manual1");
    let app = WorkspaceApplication::from_session(session).with_topology(confirmed());
    let (first_file, first_convoy) = snapshot(&app, first);
    let (second_file, second_convoy) = snapshot(&app, second);

    assert_ne!(first, second);
    assert_eq!(
        first_convoy.slots[0].slot.index(),
        second_convoy.slots[0].slot.index()
    );
    let plan = ConvoyPlanPreview::add_regular(&first_file, &first_convoy, REGULAR_ITEM, 1)
        .expect("first file plan");
    assert_eq!(plan.binding.file_id, first);
    assert!(matches!(
        plan.validate_for(&second_file, &second_convoy),
        Err(PlanRejection::StaleDocument { .. })
    ));
}

#[test]
fn empty_filter_and_category_do_not_change_slot_identity() {
    let directory = tempdir().expect("temporary directory");
    write_save(directory.path(), "Auto", |slots| {
        slots[0] = ConvoySlot::new(1, CarriedItem::normal(REGULAR_ITEM));
        slots[1] = ConvoySlot::new(1, CarriedItem::normal(STACK_ITEM));
    });
    let session = session_from(directory.path());
    let file_id = lookup_file_id(&session, "Auto");
    let app = WorkspaceApplication::from_session(session).with_topology(confirmed());
    let (_, convoy) = snapshot(&app, file_id);

    let rows = project_rows(&convoy, ConvoyPartition::Regular, label);
    let filtered = filter_rows(&rows, "Alpha", ConvoyCategory::All);
    assert_eq!(filtered.len(), 1);
    assert_eq!(filtered[0].slot_index, 0);
    assert_eq!(filtered[0].slot.index(), 0);

    let by_hex = filter_rows(&rows, "0x00005102", ConvoyCategory::All);
    assert_eq!(by_hex.len(), 1);
    assert_eq!(by_hex[0].slot_index, 1);

    let by_slot = filter_rows(&rows, "#2", ConvoyCategory::All);
    assert_eq!(by_slot.len(), 1);
    assert_eq!(by_slot[0].slot_index, 1);

    let none = filter_rows(&rows, "deadbeef", ConvoyCategory::All);
    assert!(none.is_empty(), "no non-catalog IID is synthesized");
}

#[test]
fn regular_quantity_anomaly_is_diagnosed_and_clear_is_rejected() {
    let directory = tempdir().expect("temporary directory");
    write_save(directory.path(), "Auto", |slots| {
        slots[0] = ConvoySlot::new(5, CarriedItem::normal(REGULAR_ITEM));
    });
    let session = session_from(directory.path());
    let file_id = lookup_file_id(&session, "Auto");
    let app = WorkspaceApplication::from_session(session).with_topology(confirmed());
    let (file, convoy) = snapshot(&app, file_id);

    let rows = project_rows(&convoy, ConvoyPartition::Regular, label);
    let anomalous = rows
        .iter()
        .find(|row| row.slot_index == 0)
        .expect("slot row");
    assert!(anomalous.quantity_anomaly);
    assert_eq!(anomalous.quantity, 5);

    assert_eq!(
        ConvoyPlanPreview::clear(&file, &convoy, 0),
        Err(PlanRejection::RegularQuantityAnomaly {
            slot_index: 0,
            quantity: 5,
        })
    );
    assert_eq!(
        convoy.slots[0].quantity, 5,
        "rejection preserves the anomaly"
    );
}

#[test]
fn display_topology_is_a_source_confirmed_layout_without_catalog_rules() {
    let topology = display_topology(Some(1329));
    assert_eq!(topology.regular_slots(), 999);
    assert_eq!(topology.stack_slots(), 330);
    assert_eq!(topology.expected_slots(), 1329);
    assert_eq!(
        topology.profile().catalog_fingerprint,
        CatalogFingerprint::UNKNOWN
    );
    assert!(matches!(
        topology.stackability(REGULAR_ITEM),
        Stackability::Unknown { .. }
    ));
}

#[test]
fn convoy_view_props_delegates_to_an_injected_root_port() {
    struct MemoryPort(RefCell<(ConvoyPartition, Option<u32>)>);

    impl ConvoyViewStatePort for MemoryPort {
        fn partition(&self, _key: ConvoyViewStateKey) -> ConvoyPartition {
            self.0.borrow().0
        }

        fn set_partition(&self, _key: ConvoyViewStateKey, partition: ConvoyPartition) {
            self.0.borrow_mut().0 = partition;
        }

        fn selected_slot(&self, _key: ConvoyViewStateKey) -> Option<u32> {
            self.0.borrow().1
        }

        fn set_selected_slot(&self, _key: ConvoyViewStateKey, slot_index: Option<u32>) {
            self.0.borrow_mut().1 = slot_index;
        }
    }

    let key = ConvoyViewStateKey::new(WorkspaceId(7), SessionId(9), FileId(11));
    let port = Rc::new(MemoryPort(RefCell::new((ConvoyPartition::Regular, None))));
    let props = ConvoyViewProps::new(port, key);

    assert_eq!(props.partition(), ConvoyPartition::Regular);
    assert_eq!(props.selected_slot(), None);
    props.set_partition(ConvoyPartition::Stacks);
    props.set_selected_slot(Some(1000));
    assert_eq!(props.partition(), ConvoyPartition::Stacks);
    assert_eq!(props.selected_slot(), Some(1000));
}

#[test]
fn convoy_reason_details_are_locale_keys_with_typed_placeholders() {
    let detail = capability_reason_detail(&CapabilityReason::UnknownProfile);
    assert_eq!(
        detail,
        ConvoyReasonDetail::plain("convoy.capability.unknown_profile")
    );
    assert!(detail.placeholders.is_empty());

    assert_eq!(
        capability_reason_detail(&CapabilityReason::Uninitialized { observed_slots: 0 }),
        ConvoyReasonDetail::one("convoy.capability.uninitialized", "observed", "0",)
    );
    assert_eq!(
        capability_reason_detail(&CapabilityReason::Anomalous {
            observed_slots: 100,
            expected_slots: 1329,
        }),
        ConvoyReasonDetail {
            key: "convoy.capability.anomalous",
            placeholders: vec![
                ("observed", "100".to_owned()),
                ("expected", "1329".to_owned())
            ],
        }
    );
    assert_eq!(
        capability_reason_detail(&CapabilityReason::EvidenceRequired {
            action: EditAction::Add,
            actual: EvidenceLevel::Unknown,
        }),
        ConvoyReasonDetail::one("convoy.capability.evidence_required", "action", "Add",)
    );

    assert_eq!(
        stackability_unknown_detail(&StackabilityUnknownReason::UnknownCatalogFingerprint),
        ConvoyReasonDetail::plain("convoy.stackability.unknown.unknown_catalog_fingerprint")
    );
    assert_eq!(
        stackability_detail(&Stackability::Stack {
            home: StackHome::new(0, 999),
            capacity: 99,
        }),
        ConvoyReasonDetail {
            key: "convoy.stackability.stack",
            placeholders: vec![
                ("slot", "1000".to_owned()),
                ("ordinal", "0".to_owned()),
                ("capacity", "99".to_owned())
            ],
        }
    );
    assert_eq!(
        stackability_detail(&Stackability::Unknown {
            reason: StackabilityUnknownReason::MissingCatalogRule
        }),
        ConvoyReasonDetail {
            key: "convoy.stackability.unknown",
            placeholders: vec![(
                "reason",
                "convoy.stackability.unknown.missing_catalog_rule".to_owned()
            )],
        }
    );
    assert_eq!(
        regular_quantity_anomaly_detail(5),
        ConvoyReasonDetail::one("convoy.rule.quantity_anomaly", "quantity", "5")
    );
    assert_eq!(
        missing_scope_detail(),
        ConvoyReasonDetail::plain("convoy.scope.missing")
    );
}
