#[path = "application_common/mod.rs"]
mod common;

use fefw_ui::application::workspace::{DiscardScope, EditIntent, EditResult, FieldId};

#[test]
fn test_edit_state_intent_application_and_no_change_normalization() {
    let (_directory, mut session) = common::workspace();
    let file_id = session.documents[0].entry.file_id;

    // Check baseline gold
    let baseline_gold = session
        .get_document(file_id)
        .unwrap()
        .baseline_save()
        .unwrap()
        .economy()
        .unwrap()
        .unwrap()
        .gold;

    assert!(!session.has_pending_changes());

    // 1. Modify gold to new value (baseline_gold + 5000)
    let new_gold = baseline_gold + 5000;
    let res1 = session
        .apply_intent(EditIntent::SetGold {
            file_id,
            gold: new_gold,
        })
        .unwrap();
    assert!(matches!(res1, EditResult::Applied { .. }));
    assert!(session.has_pending_changes());

    let pending1 = session.compute_pending_changes();
    assert_eq!(pending1.len(), 1);
    assert_eq!(pending1.affected_file_count(), 1);
    assert_eq!(
        pending1.diffs[0].baseline_display,
        baseline_gold.to_string()
    );
    assert_eq!(pending1.diffs[0].current_display, new_gold.to_string());

    // 2. Apply same value again -> NoChange
    let res2 = session
        .apply_intent(EditIntent::SetGold {
            file_id,
            gold: new_gold,
        })
        .unwrap();
    assert_eq!(res2, EditResult::NoChange { file_id });
    assert_eq!(session.compute_pending_changes().len(), 1);

    // 3. Modify back to baseline gold -> Diff disappears! (Not an undo stack)
    let res3 = session
        .apply_intent(EditIntent::SetGold {
            file_id,
            gold: baseline_gold,
        })
        .unwrap();
    assert!(matches!(res3, EditResult::Applied { .. }));
    assert!(!session.has_pending_changes());
    assert_eq!(session.compute_pending_changes().len(), 0);
}

#[test]
fn test_scoped_discard_reconstruction() {
    let (_directory, mut session) = common::workspace();
    let file_id = session.documents[0].entry.file_id;

    // Apply two different field edits
    session
        .apply_intent(EditIntent::SetGold {
            file_id,
            gold: 999_999,
        })
        .unwrap();
    session
        .apply_intent(EditIntent::SetRenown {
            file_id,
            renown: 88_888,
        })
        .unwrap();

    assert_eq!(session.compute_pending_changes().len(), 2);

    // Preview discard for Gold field
    let gold_scope = DiscardScope::Field {
        file_id,
        field_id: FieldId::new("economy.gold"),
        record_id: None,
    };
    let preview = session.preview_discard(gold_scope.clone());
    assert_eq!(preview.discarded_diffs.len(), 1);
    assert_eq!(preview.remaining_diff_count, 1);

    // Execute scoped discard for Gold
    let remaining = session.discard_pending(gold_scope).unwrap();
    assert_eq!(remaining.len(), 1);
    assert!(remaining.diffs[0].field_name.contains("Renown"));

    // Gold is back to baseline, Renown is still modified!
    let doc = session.get_document(file_id).unwrap();
    let econ = doc.working_save().unwrap().economy().unwrap().unwrap();
    assert_eq!(econ.renown, 88_888);
    assert_ne!(econ.gold, 999_999);
}
