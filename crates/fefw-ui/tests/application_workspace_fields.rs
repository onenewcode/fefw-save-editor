#[path = "application_common/mod.rs"]
mod common;

use std::collections::BTreeMap;

use fefw_ui::application::workspace::editing::{BoundEditError, EditBindingError};
use fefw_ui::application::workspace::{
    DocumentRevision, EditIntent, FileId, FolderGeneration, NumericEdit, NumericEditError,
    NumericField, OpaqueRecordId, PendingChangeSet, RecordIndex, SessionId, UnitStat, WorkspaceId,
    WorkspaceSession,
};

#[derive(Debug, PartialEq, Eq)]
struct DocumentStateSnapshot {
    session_revision: u64,
    document_revision: DocumentRevision,
    working_bytes: Vec<u8>,
    baseline_bytes: Vec<u8>,
    record_index: RecordIndex,
    has_pending_changes: bool,
    pending_changes: PendingChangeSet,
}

fn document_state(session: &WorkspaceSession, file_id: FileId) -> DocumentStateSnapshot {
    let document = session
        .get_document(file_id)
        .expect("fixture document must exist");
    DocumentStateSnapshot {
        session_revision: session.session_revision,
        document_revision: document.revision,
        working_bytes: document.working_bytes.clone(),
        baseline_bytes: document.baseline_bytes.clone(),
        record_index: document.record_index.clone(),
        has_pending_changes: session.has_pending_changes(),
        pending_changes: session.compute_pending_changes(),
    }
}

#[test]
fn test_numeric_targets_and_reading() {
    let (_dir, session) = common::workspace();
    let file_id = session.documents[0].entry.file_id;

    let gold_target = session
        .numeric_target(file_id, NumericField::Gold)
        .expect("gold target");
    assert_eq!(gold_target.field, NumericField::Gold);
    assert_eq!(gold_target.file_id, file_id);
    assert!(gold_target.record_id.is_none());

    let snapshot = session.read_numeric(&gold_target).expect("read gold");
    assert_eq!(snapshot.value, 100);
    assert_eq!(snapshot.target, gold_target);

    let renown_target = session
        .numeric_target(file_id, NumericField::Renown)
        .expect("renown target");
    let renown_snap = session.read_numeric(&renown_target).expect("read renown");
    assert_eq!(renown_snap.value, 200);

    let karma_target = session
        .numeric_target(file_id, NumericField::Karma)
        .expect("karma target");
    let karma_snap = session.read_numeric(&karma_target).expect("read karma");
    assert_eq!(karma_snap.value, 300);
}

#[test]
fn test_convoy_quantity_targets_only_occupied_slots() {
    let (_dir, session) = common::workspace();
    let file_id = session.documents[0].entry.file_id;

    for (slot_idx, expected_qty) in [(0, 5), (1, 10)] {
        let target = session
            .numeric_target(file_id, NumericField::ConvoyQuantity(slot_idx))
            .expect("occupied convoy quantity target");
        assert!(target.record_id.is_none());
        assert_eq!(
            target.field.field_id().as_str(),
            format!("convoy.slot.{slot_idx}.qty")
        );
        assert_eq!(
            session
                .read_numeric(&target)
                .expect("convoy quantity snapshot")
                .value,
            expected_qty
        );
    }

    let empty = session
        .numeric_target(file_id, NumericField::ConvoyQuantity(2))
        .expect_err("empty convoy slot has no quantity target");
    assert!(matches!(empty, NumericEditError::UnavailableField { .. }));

    let record_id = session.documents[0]
        .record_index
        .get_record_id(0)
        .expect("first unit record");
    let unexpected_record = session
        .record_numeric_target(file_id, record_id, NumericField::ConvoyQuantity(0))
        .expect_err("convoy quantities are document-scoped slot targets");
    assert!(matches!(
        unexpected_record,
        NumericEditError::UnexpectedRecord { .. }
    ));
}

#[test]
fn test_convoy_quantity_batch_publishes_once_with_exact_keys() {
    let (_dir, mut session) = common::workspace();
    let file_id = session.documents[0].entry.file_id;
    let initial_revision = session.session_revision;
    let target = |slot_idx| {
        session
            .numeric_target(file_id, NumericField::ConvoyQuantity(slot_idx))
            .expect("convoy quantity target")
    };
    let first = target(0);
    let second = target(1);

    let prepared = session
        .prepare_numeric_edits(&[
            NumericEdit {
                target: first,
                expected_value: 5,
                value: 42,
            },
            NumericEdit {
                target: second,
                expected_value: 10,
                value: 99,
            },
        ])
        .expect("convoy quantity preparation");
    session
        .publish_numeric_edits(prepared)
        .expect("convoy quantity publication");

    assert_eq!(session.session_revision, initial_revision + 1);
    assert_eq!(
        session.read_numeric(&first).expect("first quantity").value,
        42
    );
    assert_eq!(
        session
            .read_numeric(&second)
            .expect("second quantity")
            .value,
        99
    );
    let pending = session.compute_pending_changes();
    for field_key in ["convoy.slot.0.qty", "convoy.slot.1.qty"] {
        assert!(pending.diffs.iter().any(|difference| {
            difference.record_id.is_none() && difference.field_id.as_str() == field_key
        }));
    }
}

#[test]
fn test_convoy_quantity_bounds_are_validated() {
    let (_dir, session) = common::workspace();
    let file_id = session.documents[0].entry.file_id;
    let target = session
        .numeric_target(file_id, NumericField::ConvoyQuantity(0))
        .expect("convoy quantity target");

    for value in [0, 1000] {
        let error = session
            .prepare_numeric_edits(&[NumericEdit {
                target,
                expected_value: 5,
                value,
            }])
            .expect_err("quantity outside one through the stack capacity must fail");
        assert!(matches!(
            error,
            NumericEditError::OutOfRange {
                min: 1,
                max: 999,
                ..
            }
        ));
    }
}

#[test]
fn test_convoy_quantity_intent_rejects_an_empty_slot_atomically() {
    let (_dir, mut session) = common::workspace();
    let file_id = session.documents[0].entry.file_id;
    let initial_revision = session.session_revision;

    let error = session
        .apply_intent(EditIntent::SetConvoySlotQuantities {
            file_id,
            quantities: BTreeMap::from([(0, 42), (2, 9)]),
        })
        .expect_err("an empty slot must reject the complete batch");

    assert!(matches!(error, fefw_core::error::SaveError::Corrupted(_)));
    assert_eq!(session.session_revision, initial_revision);
    let convoy = session.documents[0]
        .working_save()
        .expect("working save")
        .convoy()
        .expect("convoy")
        .expect("convoy block");
    assert_eq!(convoy.slots[0].qty, 5);
    assert!(convoy.slots[2].is_empty());
}

#[test]
fn test_bound_unit_level_edit_rejects_a_stale_document_without_field_mutation() {
    let (_dir, mut session) = common::workspace();
    let file_id = session.documents[0].entry.file_id;
    let record_id = session.documents[0]
        .record_index
        .get_record_id(0)
        .expect("first unit record");
    let intent = EditIntent::SetUnitLevelExp {
        file_id,
        record_id,
        level: 12,
        exp: 34,
    };
    let bound = intent.bind(&session).expect("bind to current document");
    let captured_binding = bound.binding();

    session
        .apply_intent(EditIntent::SetRenown {
            file_id,
            renown: 250,
        })
        .expect("intervening edit");
    let state_after_intervening_edit = document_state(&session, file_id);

    let error = session
        .apply_bound_intent(bound)
        .expect_err("old document revision must be rejected");
    assert_eq!(error.binding(), Some(captured_binding));
    match error {
        BoundEditError::Binding {
            binding,
            reason:
                EditBindingError::DocumentRevisionChanged {
                    file_id: stale_file_id,
                    expected,
                    actual,
                },
        } => {
            assert_eq!(binding, captured_binding);
            assert_eq!(stale_file_id, file_id);
            assert_eq!(expected, captured_binding.document_revision());
            assert_eq!(actual, state_after_intervening_edit.document_revision);
        }
        other => panic!("expected typed DocumentRevisionChanged, got {other:?}"),
    }
    assert_eq!(
        document_state(&session, file_id),
        state_after_intervening_edit
    );
    let unit = session.documents[0]
        .working_save()
        .expect("working save")
        .unit_at(
            session.documents[0]
                .record_index
                .get_idx(record_id)
                .expect("record index"),
        )
        .expect("unit");
    assert_eq!((unit.level, unit.exp), (1, 0));
}

#[test]
fn test_prepare_and_publish_numeric_edits_atomic_success() {
    let (_dir, mut session) = common::workspace();
    let file_id = session.documents[0].entry.file_id;

    let gold_target = session
        .numeric_target(file_id, NumericField::Gold)
        .expect("gold target");
    let renown_target = session
        .numeric_target(file_id, NumericField::Renown)
        .expect("renown target");

    let initial_rev = session.session_revision;

    let edits = vec![
        NumericEdit {
            target: gold_target,
            expected_value: 100,
            value: 50_000,
        },
        NumericEdit {
            target: renown_target,
            expected_value: 200,
            value: 9_999,
        },
    ];

    let prepared = session
        .prepare_numeric_edits(&edits)
        .expect("preparation ok");
    let outcome = session
        .publish_numeric_edits(prepared)
        .expect("publication ok");

    assert_eq!(outcome.changed_files, vec![file_id]);
    assert_eq!(outcome.session_revision, initial_rev + 1);
    assert_eq!(session.session_revision, initial_rev + 1);

    // Verify values updated and read back
    let gold_snap = session.read_numeric(&gold_target).expect("read new gold");
    assert_eq!(gold_snap.value, 50_000);

    let renown_snap = session
        .read_numeric(&renown_target)
        .expect("read new renown");
    assert_eq!(renown_snap.value, 9_999);
}

#[test]
fn test_numeric_edit_bounds_and_range_validation() {
    let (_dir, session) = common::workspace();
    let file_id = session.documents[0].entry.file_id;

    let gold_target = session
        .numeric_target(file_id, NumericField::Gold)
        .expect("gold target");

    // Out of bounds: negative value
    let err_neg = session
        .prepare_numeric_edits(&[NumericEdit {
            target: gold_target,
            expected_value: 100,
            value: -1,
        }])
        .unwrap_err();
    assert!(matches!(err_neg, NumericEditError::OutOfRange { .. }));

    // Out of bounds: greater than max (9,999,999)
    let err_max = session
        .prepare_numeric_edits(&[NumericEdit {
            target: gold_target,
            expected_value: 100,
            value: 10_000_000,
        }])
        .unwrap_err();
    assert!(matches!(err_max, NumericEditError::OutOfRange { .. }));
}

#[test]
fn test_numeric_edit_value_conflict_and_duplicate_rejection() {
    let (_dir, session) = common::workspace();
    let file_id = session.documents[0].entry.file_id;

    let gold_target = session
        .numeric_target(file_id, NumericField::Gold)
        .expect("gold target");

    // ValueConflict: caller expects 999, but actual is 100
    let err_conflict = session
        .prepare_numeric_edits(&[NumericEdit {
            target: gold_target,
            expected_value: 999,
            value: 500,
        }])
        .unwrap_err();
    assert!(matches!(
        err_conflict,
        NumericEditError::ValueConflict {
            expected: 999,
            actual: 100,
            ..
        }
    ));

    // Duplicate target in same batch
    let err_dup = session
        .prepare_numeric_edits(&[
            NumericEdit {
                target: gold_target,
                expected_value: 100,
                value: 200,
            },
            NumericEdit {
                target: gold_target,
                expected_value: 100,
                value: 300,
            },
        ])
        .unwrap_err();
    assert!(matches!(err_dup, NumericEditError::DuplicateField { .. }));
}

#[test]
fn test_numeric_edit_stale_preparation_rejection() {
    let (_dir, mut session) = common::workspace();
    let file_id = session.documents[0].entry.file_id;

    let gold_target = session
        .numeric_target(file_id, NumericField::Gold)
        .expect("gold target");
    let renown_target = session
        .numeric_target(file_id, NumericField::Renown)
        .expect("renown target");

    let prepared = session
        .prepare_numeric_edits(&[NumericEdit {
            target: gold_target,
            expected_value: 100,
            value: 1_000,
        }])
        .expect("prepare ok");

    // Another edit occurs before publish
    let prepared_concurrent = session
        .prepare_numeric_edits(&[NumericEdit {
            target: renown_target,
            expected_value: 200,
            value: 5_000,
        }])
        .expect("prepare concurrent ok");
    session
        .publish_numeric_edits(prepared_concurrent)
        .expect("publish concurrent ok");

    // First preparation should now be rejected as stale session revision
    let err = session.publish_numeric_edits(prepared).unwrap_err();
    assert!(matches!(err, NumericEditError::StaleSessionRevision { .. }));
}

#[test]
fn test_numeric_edit_identity_mismatch_rejection() {
    let (_dir, session) = common::workspace();
    let file_id = session.documents[0].entry.file_id;

    let mut target = session
        .numeric_target(file_id, NumericField::Gold)
        .expect("gold target");

    // Different workspace id
    target.workspace_id = WorkspaceId::new();
    let err_ws = session.read_numeric(&target).unwrap_err();
    assert!(matches!(err_ws, NumericEditError::WorkspaceChanged { .. }));

    // Reset and modify session id
    target.workspace_id = session.workspace_id;
    target.session_id = SessionId::new();
    let err_sess = session.read_numeric(&target).unwrap_err();
    assert!(matches!(err_sess, NumericEditError::SessionChanged { .. }));

    // Reset and modify folder generation
    target.session_id = session.session_id;
    target.folder_generation = FolderGeneration::initial().next();
    let err_gen = session.read_numeric(&target).unwrap_err();
    assert!(matches!(
        err_gen,
        NumericEditError::FolderGenerationChanged { .. }
    ));
}

#[test]
fn test_unit_numeric_fields_require_matching_record_targets() {
    let (_dir, session) = common::workspace();
    let file_id = session.documents[0].entry.file_id;
    let record_id = session.documents[0]
        .record_index
        .get_record_id(0)
        .expect("first unit record");

    let target = session
        .record_numeric_target(file_id, record_id, NumericField::UnitLevel)
        .expect("unit level target");
    assert_eq!(target.record_id, Some(record_id));
    assert_eq!(target.field.field_id().as_str(), "unit.level");
    assert_eq!(session.read_numeric(&target).expect("unit level").value, 1);

    let missing_record = session
        .numeric_target(file_id, NumericField::UnitLevel)
        .expect_err("unit field must reject a document-only target");
    assert!(matches!(
        missing_record,
        NumericEditError::MissingRecordTarget { .. }
    ));

    let unexpected_record = session
        .record_numeric_target(file_id, record_id, NumericField::Gold)
        .expect_err("document field must reject a record target");
    assert!(matches!(
        unexpected_record,
        NumericEditError::UnexpectedRecord { .. }
    ));

    let stale_record = session
        .record_numeric_target(file_id, OpaqueRecordId(99_999), NumericField::UnitExp)
        .expect_err("unknown record must be rejected");
    assert!(matches!(
        stale_record,
        NumericEditError::RecordNotFound { .. }
    ));
}

#[test]
fn test_unit_mastery_targets_existing_record_entries_only() {
    let (_dir, session) = common::workspace();
    let file_id = session.documents[0].entry.file_id;
    let record_id = session.documents[0]
        .record_index
        .get_record_id(0)
        .expect("first unit record");

    for (index, expected_exp) in [(0, 400), (1, 800)] {
        let target = session
            .record_numeric_target(file_id, record_id, NumericField::UnitMastery(index))
            .expect("existing mastery target");
        assert_eq!(
            target.field.field_id().as_str(),
            format!("unit.mastery.{index}")
        );
        assert_eq!(
            session
                .read_numeric(&target)
                .expect("mastery snapshot")
                .value,
            expected_exp
        );
    }

    let unavailable = session
        .record_numeric_target(file_id, record_id, NumericField::UnitMastery(2))
        .expect_err("absent mastery entry must not be synthesized");
    assert!(matches!(
        unavailable,
        NumericEditError::UnavailableField { .. }
    ));
}

#[test]
fn test_unit_numeric_batch_merges_packed_fields_without_touching_siblings() {
    let (_dir, mut session) = common::workspace();
    let file_id = session.documents[0].entry.file_id;
    let first_record = session.documents[0]
        .record_index
        .get_record_id(0)
        .expect("first unit record");
    let second_record = session.documents[0]
        .record_index
        .get_record_id(1)
        .expect("second unit record");
    let initial_revision = session.session_revision;

    let target = |field| {
        session
            .record_numeric_target(file_id, first_record, field)
            .expect("numeric target")
    };
    let level = target(NumericField::UnitLevel);
    let exp = target(NumericField::UnitExp);
    let hp = target(NumericField::UnitHpCurrent);
    let strength = target(NumericField::UnitStat(UnitStat::Strength));
    let magic = target(NumericField::UnitStat(UnitStat::Magic));
    let first_mastery = target(NumericField::UnitMastery(0));
    let second_mastery = target(NumericField::UnitMastery(1));

    let prepared = session
        .prepare_numeric_edits(&[
            NumericEdit {
                target: level,
                expected_value: 1,
                value: 12,
            },
            NumericEdit {
                target: exp,
                expected_value: 0,
                value: 87,
            },
            NumericEdit {
                target: hp,
                expected_value: 20,
                value: 7,
            },
            NumericEdit {
                target: strength,
                expected_value: 0,
                value: 23,
            },
            NumericEdit {
                target: magic,
                expected_value: 0,
                value: 41,
            },
            NumericEdit {
                target: first_mastery,
                expected_value: 400,
                value: 2240,
            },
            NumericEdit {
                target: second_mastery,
                expected_value: 800,
                value: 2560,
            },
        ])
        .expect("unit numeric preparation");
    let outcome = session
        .publish_numeric_edits(prepared)
        .expect("unit numeric publication");

    assert_eq!(outcome.changed_files, vec![file_id]);
    assert_eq!(session.session_revision, initial_revision + 1);

    let first = session.documents[0]
        .working_save()
        .expect("working save")
        .unit_at(
            session.documents[0]
                .record_index
                .get_idx(first_record)
                .expect("first index"),
        )
        .expect("first unit");
    assert_eq!((first.level, first.exp), (12, 87));
    assert_eq!(
        (
            first.hp,
            first.pending_hp,
            first.hp_stock,
            first.max_hp_stock
        ),
        (7, 0, 20, 0)
    );
    assert_eq!(first.stats.str, 23);
    assert_eq!(first.stats.mag, 41);
    assert_eq!(
        first
            .masteries
            .iter()
            .map(|mastery| mastery.exp)
            .collect::<Vec<_>>(),
        vec![2240, 2560]
    );

    let second = session.documents[0]
        .working_save()
        .expect("working save")
        .unit_at(
            session.documents[0]
                .record_index
                .get_idx(second_record)
                .expect("second index"),
        )
        .expect("second unit");
    assert_eq!((second.level, second.exp), (1, 0));
    assert_eq!((second.hp, second.hp_stock), (20, 20));
    assert_eq!(second.stats, fefw_core::domain::unit::UnitStats::default());
    assert_eq!(
        second
            .masteries
            .iter()
            .map(|mastery| mastery.exp)
            .collect::<Vec<_>>(),
        vec![400, 800]
    );

    let pending = session.compute_pending_changes();
    for field_key in [
        "unit.level",
        "unit.exp",
        "unit.hp.current",
        "unit.stats.str",
        "unit.stats.mag",
        "unit.mastery.0",
        "unit.mastery.1",
    ] {
        assert!(pending.diffs.iter().any(|difference| {
            difference.record_id == Some(first_record) && difference.field_id.as_str() == field_key
        }));
    }
    assert!(pending.diffs.iter().all(|difference| {
        difference.record_id != Some(second_record)
            || !difference.field_id.as_str().starts_with("unit.")
    }));
}

#[test]
fn test_unit_numeric_bounds_are_checked_before_candidate_publication() {
    let (_dir, session) = common::workspace();
    let file_id = session.documents[0].entry.file_id;
    let record_id = session.documents[0]
        .record_index
        .get_record_id(0)
        .expect("first unit record");
    let level = session
        .record_numeric_target(file_id, record_id, NumericField::UnitLevel)
        .expect("level target");
    let strength = session
        .record_numeric_target(
            file_id,
            record_id,
            NumericField::UnitStat(UnitStat::Strength),
        )
        .expect("strength target");

    let level_error = session
        .prepare_numeric_edits(&[NumericEdit {
            target: level,
            expected_value: 1,
            value: 0,
        }])
        .expect_err("level zero must fail");
    assert!(matches!(
        level_error,
        NumericEditError::OutOfRange {
            min: 1,
            max: 99,
            ..
        }
    ));

    let stat_error = session
        .prepare_numeric_edits(&[NumericEdit {
            target: strength,
            expected_value: 0,
            value: 51,
        }])
        .expect_err("stat above max must fail");
    assert!(matches!(
        stat_error,
        NumericEditError::OutOfRange {
            min: 0,
            max: 50,
            ..
        }
    ));
}
