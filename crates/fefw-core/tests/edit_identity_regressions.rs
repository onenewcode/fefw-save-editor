//! Behavior regressions for stable records and final-state scoped discard.

mod common;

use fefw_core::app::workspace::{DiscardScope, EditIntent, EditResult, FieldId, OpaqueRecordId};
use fefw_core::domain::unit::UnitStats;

#[test]
fn duplicate_person_ids_have_distinct_pending_fields() {
    let (_dir, mut session) = common::workspace();
    let file_id = session.documents[0].entry.file_id;
    let ids = session.documents[0].record_index.ordered_ids();
    session
        .apply_intent(EditIntent::SetUnitLevelExp {
            file_id,
            record_id: ids[0],
            level: 5,
            exp: 10,
        })
        .unwrap();
    session
        .apply_intent(EditIntent::SetUnitLevelExp {
            file_id,
            record_id: ids[1],
            level: 8,
            exp: 20,
        })
        .unwrap();
    let diffs = session.compute_pending_changes().diffs;
    assert_eq!(
        diffs.iter().filter(|d| d.record_id == Some(ids[0])).count(),
        2
    );
    assert_eq!(
        diffs.iter().filter(|d| d.record_id == Some(ids[1])).count(),
        2
    );
}

#[test]
fn cloning_the_first_record_appends_a_new_identity() {
    let (_dir, mut session) = common::workspace();
    let file_id = session.documents[0].entry.file_id;
    let ids = session.documents[0].record_index.ordered_ids();
    session
        .apply_intent(EditIntent::SetUnitClass {
            file_id,
            record_id: ids[1],
            jid: 0xBBBB_CCCC,
        })
        .unwrap();
    let result = session
        .apply_intent(EditIntent::CloneUnit {
            file_id,
            record_id: ids[0],
        })
        .unwrap();
    let new_id = match result {
        EditResult::Applied {
            structure_change: Some(change),
            ..
        } => change.added_record_id.unwrap(),
        _ => panic!("expected clone identity"),
    };
    let doc = &session.documents[0];
    assert_eq!(doc.record_index.get_idx(ids[1]), Some(1));
    assert_eq!(doc.record_index.get_idx(new_id), Some(2));
    session
        .apply_intent(EditIntent::SetUnitClass {
            file_id,
            record_id: ids[1],
            jid: 0xFFFF_EEEE,
        })
        .unwrap();
    assert_eq!(
        session.documents[0]
            .working_save()
            .unwrap()
            .unit_at(1)
            .unwrap()
            .active_class,
        0xFFFF_EEEE
    );
    assert_eq!(
        session.documents[0]
            .working_save()
            .unwrap()
            .unit_at(2)
            .unwrap()
            .active_class,
        0x3333_4444
    );
}

#[test]
fn discard_one_stat_preserves_other_stats_and_record_identities() {
    let (_dir, mut session) = common::workspace();
    let file_id = session.documents[0].entry.file_id;
    let ids = session.documents[0].record_index.ordered_ids();
    session
        .apply_intent(EditIntent::SetUnitStats {
            file_id,
            record_id: ids[0],
            stats: UnitStats::all(10),
        })
        .unwrap();
    session
        .apply_intent(EditIntent::SetUnitStats {
            file_id,
            record_id: ids[0],
            stats: UnitStats {
                str: 42,
                ..UnitStats::all(10)
            },
        })
        .unwrap();
    session
        .apply_intent(EditIntent::SetUnitClass {
            file_id,
            record_id: ids[1],
            jid: 0xBBBB_CCCC,
        })
        .unwrap();
    let scope = DiscardScope::Field {
        file_id,
        record_id: Some(ids[0]),
        field_id: FieldId::new("unit.stats.str"),
    };
    assert_eq!(
        session.preview_discard(scope.clone()).discarded_diffs.len(),
        1
    );
    session.discard_pending(scope).unwrap();
    let doc = &session.documents[0];
    assert_eq!(doc.record_index.ordered_ids(), ids);
    let save = doc.working_save().unwrap();
    assert_eq!(
        save.unit_at(0).unwrap().stats,
        UnitStats {
            str: 0,
            ..UnitStats::all(10)
        }
    );
    assert_eq!(save.unit_at(1).unwrap().active_class, 0xBBBB_CCCC);
}

#[test]
fn failed_discard_keeps_original_content_and_revision() {
    let (_dir, mut session) = common::workspace();
    let file_id = session.documents[0].entry.file_id;
    session
        .apply_intent(EditIntent::SetGold { file_id, gold: 900 })
        .unwrap();
    let bytes = session.documents[0].encode_working().unwrap();
    let revision = session.session_revision;
    let result = session.discard_pending(DiscardScope::Record {
        file_id,
        record_id: OpaqueRecordId(u64::MAX),
    });
    assert!(
        result.is_err(),
        "a stale record is rejected rather than resetting unrelated changes"
    );
    assert_eq!(session.documents[0].encode_working().unwrap(), bytes);
    assert_eq!(session.session_revision, revision);
}

#[test]
fn discard_creation_does_not_reuse_the_retired_identity() {
    let (_dir, mut session) = common::workspace();
    let file_id = session.documents[0].entry.file_id;
    let original = session.documents[0].record_index.ordered_ids();
    let new_record = |result| match result {
        EditResult::Applied {
            structure_change: Some(info),
            ..
        } => info.added_record_id.unwrap(),
        _ => panic!("missing new record"),
    };
    let first = new_record(
        session
            .apply_intent(EditIntent::CloneUnit {
                file_id,
                record_id: original[0],
            })
            .unwrap(),
    );
    session
        .apply_intent(EditIntent::SetUnitLevelExp {
            file_id,
            record_id: first,
            level: 10,
            exp: 50,
        })
        .unwrap();
    session
        .discard_pending(DiscardScope::Record {
            file_id,
            record_id: first,
        })
        .unwrap();
    assert_eq!(session.documents[0].record_index.ordered_ids(), original);
    let second = new_record(
        session
            .apply_intent(EditIntent::CloneUnit {
                file_id,
                record_id: original[0],
            })
            .unwrap(),
    );
    assert_ne!(first, second);
    assert!(
        session
            .apply_intent(EditIntent::SetUnitClass {
                file_id,
                record_id: first,
                jid: 0
            })
            .is_err()
    );
}

#[test]
fn unchanged_and_returned_to_baseline_keep_original_container_bytes() {
    let (_dir, mut session) = common::workspace();
    let file_id = session.documents[0].entry.file_id;
    let bytes = session.documents[0].baseline_bytes.clone();
    assert_eq!(session.documents[0].encode_working().unwrap(), bytes);
    session
        .apply_intent(EditIntent::SetGold { file_id, gold: 800 })
        .unwrap();
    session
        .apply_intent(EditIntent::SetGold { file_id, gold: 100 })
        .unwrap();
    assert!(!session.has_pending_changes());
    assert_eq!(session.documents[0].encode_working().unwrap(), bytes);
}

#[test]
fn restoring_a_deleted_record_preserves_survivors_and_their_edits() {
    let (_dir, mut session) = common::workspace();
    let file_id = session.documents[0].entry.file_id;
    let ids = session.documents[0].record_index.ordered_ids();
    session
        .apply_intent(EditIntent::DeleteUnit {
            file_id,
            record_id: ids[0],
        })
        .unwrap();
    session
        .apply_intent(EditIntent::SetUnitClass {
            file_id,
            record_id: ids[1],
            jid: 0xEEEE_FFFF,
        })
        .unwrap();
    session
        .apply_intent(EditIntent::SetGold { file_id, gold: 500 })
        .unwrap();
    session
        .discard_pending(DiscardScope::Record {
            file_id,
            record_id: ids[0],
        })
        .unwrap();
    assert_eq!(session.documents[0].record_index.ordered_ids(), ids);
    let save = session.documents[0].working_save().unwrap();
    assert_eq!(save.unit_at(0).unwrap().active_class, 0x3333_4444);
    assert_eq!(save.unit_at(1).unwrap().active_class, 0xEEEE_FFFF);
    assert_eq!(save.economy().unwrap().unwrap().gold, 500);
}

#[test]
fn scalar_discard_does_not_replay_or_duplicate_structural_edits() {
    let (_dir, mut session) = common::workspace();
    let file_id = session.documents[0].entry.file_id;
    let first = session.documents[0].record_index.ordered_ids()[0];
    session
        .apply_intent(EditIntent::CloneUnit {
            file_id,
            record_id: first,
        })
        .unwrap();
    let ids = session.documents[0].record_index.ordered_ids();
    session
        .apply_intent(EditIntent::SetGold { file_id, gold: 500 })
        .unwrap();
    session
        .apply_intent(EditIntent::SetRenown {
            file_id,
            renown: 600,
        })
        .unwrap();
    session
        .discard_pending(DiscardScope::Field {
            file_id,
            field_id: FieldId::new("economy.gold"),
            record_id: None,
        })
        .unwrap();
    assert_eq!(session.documents[0].record_index.ordered_ids(), ids);
    let save = session.documents[0].working_save().unwrap();
    assert_eq!(save.unit_count(), 3);
    assert_eq!(save.economy().unwrap().unwrap().renown, 600);
    assert_eq!(save.economy().unwrap().unwrap().gold, 100);
}

#[test]
fn confirmation_rejects_a_changed_preview_without_losing_work() {
    let (_dir, mut session) = common::workspace();
    let file_id = session.documents[0].entry.file_id;
    session
        .apply_intent(EditIntent::SetGold { file_id, gold: 500 })
        .unwrap();
    let preview = session.preview_discard(DiscardScope::Workspace);
    session
        .apply_intent(EditIntent::SetRenown {
            file_id,
            renown: 600,
        })
        .unwrap();
    let revision = session.session_revision;
    assert!(session.apply_discard(&preview).is_err());
    assert_eq!(session.compute_pending_changes().len(), 2);
    assert_eq!(session.session_revision, revision);
}

#[test]
fn accepting_a_saved_clone_updates_baseline_identities_for_later_discard() {
    use sha2::{Digest, Sha256};
    let (_dir, mut session) = common::workspace();
    let file_id = session.documents[0].entry.file_id;
    let first = session.documents[0].record_index.ordered_ids()[0];
    session
        .apply_intent(EditIntent::CloneUnit {
            file_id,
            record_id: first,
        })
        .unwrap();
    let ids = session.documents[0].record_index.ordered_ids();
    let bytes = session.documents[0].encode_working().unwrap();
    let hash = Sha256::digest(&bytes).into();
    session.documents[0].accept_saved(bytes, hash);
    assert!(!session.has_pending_changes());
    session
        .apply_intent(EditIntent::SetUnitClass {
            file_id,
            record_id: ids[2],
            jid: 0xABCD_ABCD,
        })
        .unwrap();
    session
        .discard_pending(DiscardScope::Record {
            file_id,
            record_id: ids[2],
        })
        .unwrap();
    assert_eq!(session.documents[0].record_index.ordered_ids(), ids);
    assert_eq!(
        session.documents[0]
            .working_save()
            .unwrap()
            .unit_at(2)
            .unwrap()
            .active_class,
        0x3333_4444
    );
    assert!(!session.has_pending_changes());
}

#[test]
fn equivalent_clone_replacement_reconciles_identity_without_a_content_change() {
    let (_dir, mut session) = common::workspace();
    let file_id = session.documents[0].entry.file_id;
    let ids = session.documents[0].record_index.ordered_ids();
    session
        .apply_intent(EditIntent::CloneUnit {
            file_id,
            record_id: ids[0],
        })
        .unwrap();
    let clone_id = session.documents[0].record_index.ordered_ids()[2];
    session
        .apply_intent(EditIntent::DeleteUnit {
            file_id,
            record_id: ids[1],
        })
        .unwrap();
    assert!(!session.has_pending_changes());
    session
        .apply_intent(EditIntent::SetUnitClass {
            file_id,
            record_id: clone_id,
            jid: 0xAAAA_BBBB,
        })
        .unwrap();
    let pending = session.compute_pending_changes();
    assert_eq!(pending.len(), 1);
    assert_eq!(pending.diffs[0].field_id.as_str(), "unit.class");
    session
        .discard_pending(DiscardScope::Record {
            file_id,
            record_id: clone_id,
        })
        .unwrap();
    assert_eq!(session.documents[0].working_save().unwrap().unit_count(), 2);
    assert_eq!(
        session.documents[0].record_index.ordered_ids(),
        vec![ids[0], clone_id]
    );
    assert!(!session.has_pending_changes());
}

#[test]
fn discard_that_returns_to_baseline_reconciles_equivalent_record_identities() {
    let (_dir, mut session) = common::workspace();
    let file_id = session.documents[0].entry.file_id;
    let ids = session.documents[0].record_index.ordered_ids();
    session
        .apply_intent(EditIntent::SetGold { file_id, gold: 800 })
        .unwrap();
    session
        .apply_intent(EditIntent::CloneUnit {
            file_id,
            record_id: ids[0],
        })
        .unwrap();
    let clone_id = session.documents[0].record_index.ordered_ids()[2];
    session
        .apply_intent(EditIntent::DeleteUnit {
            file_id,
            record_id: ids[1],
        })
        .unwrap();
    session
        .discard_pending(DiscardScope::Field {
            file_id,
            record_id: None,
            field_id: FieldId::new("economy.gold"),
        })
        .unwrap();
    assert!(!session.has_pending_changes());
    session
        .apply_intent(EditIntent::SetUnitClass {
            file_id,
            record_id: clone_id,
            jid: 0xAAAA_BBBB,
        })
        .unwrap();
    let pending = session.compute_pending_changes();
    assert_eq!(pending.len(), 1);
    assert_eq!(pending.diffs[0].field_id.as_str(), "unit.class");
    session
        .discard_pending(DiscardScope::Record {
            file_id,
            record_id: clone_id,
        })
        .unwrap();
    assert_eq!(session.documents[0].working_save().unwrap().unit_count(), 2);
    assert_eq!(
        session.documents[0].record_index.ordered_ids(),
        vec![ids[0], clone_id]
    );
    assert!(!session.has_pending_changes());
}

#[test]
fn restoring_a_deleted_record_preserves_external_references_to_the_survivor() {
    use fefw_core::domain::SaveFile;
    use fefw_core::infra::endian::write_u32_le;
    use fefw_core::infra::hash::fnv1_32;
    use fefw_core::infra::pointer::encode_ptr;
    let save = SaveFile::from_bytes(common::save_bytes(), None).unwrap();
    let mut payload = save.container().payload.clone();
    let survivor_start = save.unit_at(1).unwrap().start;
    let alias_member_count = u8::try_from(save.block_table().blocks.len() + 1)
        .expect("fixture block table fits the pointer member-count byte");
    write_u32_le(
        &mut payload[0..4],
        encode_ptr(save.block_table().table_offset, alias_member_count),
    );
    payload.extend_from_slice(&fnv1_32(b"Alias").to_le_bytes());
    payload.extend_from_slice(&encode_ptr(survivor_start, 0).to_le_bytes());
    let bytes = SaveFile::from_payload(payload)
        .unwrap()
        .to_bytes(3)
        .unwrap();
    let (_dir, mut session) = common::workspace_from_bytes(&bytes);
    let file_id = session.documents[0].entry.file_id;
    let ids = session.documents[0].record_index.ordered_ids();
    session
        .apply_intent(EditIntent::SetUnitClass {
            file_id,
            record_id: ids[1],
            jid: 0xEEEE_FFFF,
        })
        .unwrap();
    session
        .apply_intent(EditIntent::DeleteUnit {
            file_id,
            record_id: ids[0],
        })
        .unwrap();
    session
        .discard_pending(DiscardScope::Record {
            file_id,
            record_id: ids[0],
        })
        .unwrap();
    let restored = session.documents[0].working_save().unwrap();
    let alias = restored
        .block_table()
        .blocks
        .iter()
        .find(|block| block.hash == fnv1_32(b"Alias"))
        .unwrap();
    let survivor = restored.unit_at(1).unwrap();
    assert_eq!(
        alias.start, survivor.start,
        "external references must follow the surviving record, not its old position"
    );
    assert_eq!(survivor.active_class, 0xEEEE_FFFF);
    assert_eq!(session.documents[0].record_index.ordered_ids(), ids);
}

#[test]
fn widening_a_flag_retains_its_map_and_duplicate_hash_occurrence() {
    let (_dir, mut session) = common::workspace();
    let file_id = session.documents[0].entry.file_id;
    session
        .apply_intent(EditIntent::SetFlag {
            file_id,
            flag_hash: 0xAABB_CCDE,
            value: 300,
        })
        .unwrap();
    let flags = session.documents[0].working_save().unwrap().flags();
    assert_eq!(flags.maps.len(), 2);
    assert_eq!(flags.maps[0].flags.len(), 1);
    assert_eq!(flags.maps[0].flags[0].value, 7);
    assert_eq!(
        flags.maps[1].flags.len(),
        2,
        "widening must not append a duplicate hash"
    );
    assert_eq!(flags.maps[1].flags[0].value, 300);
    assert!(flags.maps[1].flags[0].is_wide);
    assert_eq!(flags.maps[1].flags[1].value, 9);
    assert!(!flags.maps[1].flags[1].is_wide);
    let pending = session.compute_pending_changes();
    assert_eq!(pending.len(), 1);
    assert_eq!(pending.diffs[0].field_id.as_str(), "flags.1.AABBCCDE.0");
}

#[test]
fn discarding_a_widened_flag_restores_width_and_bytes_preserving_other_edits() {
    let (_dir, mut session) = common::workspace();
    let file_id = session.documents[0].entry.file_id;
    let baseline = session.documents[0].baseline_bytes.clone();
    session
        .apply_intent(EditIntent::SetFlag {
            file_id,
            flag_hash: 0xAABB_CCDE,
            value: 300,
        })
        .unwrap();
    session
        .apply_intent(EditIntent::SetGold { file_id, gold: 800 })
        .unwrap();
    session
        .discard_pending(DiscardScope::Field {
            file_id,
            record_id: None,
            field_id: FieldId::new("flags.1.AABBCCDE.0"),
        })
        .unwrap();
    let save = session.documents[0].working_save().unwrap();
    let flags = save.flags();
    assert_eq!(flags.maps[1].flags.len(), 2);
    assert_eq!(flags.maps[1].flags[0].value, 1);
    assert!(!flags.maps[1].flags[0].is_wide);
    assert_eq!(save.economy().unwrap().unwrap().gold, 800);
    session
        .discard_pending(DiscardScope::Field {
            file_id,
            record_id: None,
            field_id: FieldId::new("economy.gold"),
        })
        .unwrap();
    assert!(!session.has_pending_changes());
    assert_eq!(session.documents[0].encode_working().unwrap(), baseline);
}

#[test]
fn discarding_a_new_flag_removes_only_the_added_entry() {
    let (_dir, mut session) = common::workspace();
    let file_id = session.documents[0].entry.file_id;
    let baseline = session.documents[0].baseline_bytes.clone();
    session
        .apply_intent(EditIntent::SetFlag {
            file_id,
            flag_hash: 0xDDEE_FF00,
            value: 999,
        })
        .unwrap();
    session
        .discard_pending(DiscardScope::Field {
            file_id,
            record_id: None,
            field_id: FieldId::new("flags.0.DDEEFF00.0"),
        })
        .unwrap();
    let flags = session.documents[0].working_save().unwrap().flags();
    assert_eq!(flags.maps[0].flags.len(), 1);
    assert_eq!(flags.maps[0].flags[0].hash, 0xABCD_0101);
    assert_eq!(flags.maps[1].flags.len(), 2);
    assert!(!session.has_pending_changes());
    assert_eq!(session.documents[0].encode_working().unwrap(), baseline);
}

#[test]
fn preview_cannot_be_reused_in_another_session_or_document_generation() {
    use fefw_core::app::workspace::SessionId;
    let (_dir, mut session) = common::workspace();
    let file_id = session.documents[0].entry.file_id;
    session
        .apply_intent(EditIntent::SetGold { file_id, gold: 800 })
        .unwrap();
    let preview = session.preview_discard(DiscardScope::Workspace);
    let original_session = session.session_id;
    session.session_id = SessionId::new();
    assert!(session.apply_discard(&preview).is_err());
    session.session_id = original_session;
    session.documents[0].entry.document_generation =
        session.documents[0].entry.document_generation.next();
    assert!(session.apply_discard(&preview).is_err());
    assert_eq!(
        session.documents[0]
            .working_save()
            .unwrap()
            .economy()
            .unwrap()
            .unwrap()
            .gold,
        800
    );
}
