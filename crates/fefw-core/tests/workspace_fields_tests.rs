mod common;

use fefw_core::app::workspace::{
    FolderGeneration, NumericEdit, NumericEditError, NumericField, SessionId, WorkspaceId,
};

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
