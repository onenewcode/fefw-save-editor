//! Behavior regressions for stable records and final-state scoped discard.

#[path = "application_common/mod.rs"]
mod common;

use fefw_core::SaveError;
use fefw_core::domain::unit::UnitStats;
use fefw_ui::application::workspace::{DiscardScope, EditIntent, FieldId, OpaqueRecordId};

#[test]
fn duplicate_person_ids_have_distinct_pending_fields() {
    let (_dir, session) = common::workspace();
    let mut app = session;
    let file_id = app.documents()[0].entry().file_id;
    let ids = [
        app.documents()[0].record_id_at(0).unwrap(),
        app.documents()[0].record_id_at(1).unwrap(),
    ];
    app.apply_intent(EditIntent::SetUnitLevelExp {
        file_id,
        record_id: ids[0],
        level: 5,
        exp: 10,
    })
    .unwrap();
    app.apply_intent(EditIntent::SetUnitLevelExp {
        file_id,
        record_id: ids[1],
        level: 8,
        exp: 20,
    })
    .unwrap();
    let diffs = app.compute_pending_changes().diffs;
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
fn discard_one_stat_preserves_other_stats_and_record_identities() {
    let (_dir, session) = common::workspace();
    let mut app = session;
    let file_id = app.documents()[0].entry().file_id;
    let ids = [
        app.documents()[0].record_id_at(0).unwrap(),
        app.documents()[0].record_id_at(1).unwrap(),
    ];
    app.apply_intent(EditIntent::SetUnitStats {
        file_id,
        record_id: ids[0],
        stats: UnitStats::all(10),
    })
    .unwrap();
    app.apply_intent(EditIntent::SetUnitStats {
        file_id,
        record_id: ids[0],
        stats: UnitStats {
            str: 42,
            ..UnitStats::all(10)
        },
    })
    .unwrap();
    app.apply_intent(EditIntent::SetUnitClass {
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
    assert_eq!(app.preview_discard(scope.clone()).discarded_diffs.len(), 1);
    app.discard_pending(scope).unwrap();
    let doc = &app.documents()[0];
    assert_eq!(
        [doc.record_id_at(0).unwrap(), doc.record_id_at(1).unwrap()],
        ids
    );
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
    let (_dir, session) = common::workspace();
    let mut app = session;
    let file_id = app.documents()[0].entry().file_id;
    app.apply_intent(EditIntent::SetGold { file_id, gold: 900 })
        .unwrap();
    let bytes = app.documents()[0].encode_working().unwrap();
    let revision = app.session_revision();
    let result = app.discard_pending(DiscardScope::Record {
        file_id,
        record_id: OpaqueRecordId(u64::MAX),
    });
    assert!(
        result.is_err(),
        "a stale record is rejected rather than resetting unrelated changes"
    );
    assert_eq!(app.documents()[0].encode_working().unwrap(), bytes);
    assert_eq!(app.session_revision(), revision);
}

#[test]
fn unchanged_and_returned_to_baseline_keep_original_container_bytes() {
    let (_dir, session) = common::workspace();
    let mut app = session;
    let file_id = app.documents()[0].entry().file_id;
    let bytes = app.documents()[0].baseline_bytes().to_vec();
    assert_eq!(app.documents()[0].encode_working().unwrap(), bytes);
    app.apply_intent(EditIntent::SetGold { file_id, gold: 800 })
        .unwrap();
    app.apply_intent(EditIntent::SetGold { file_id, gold: 100 })
        .unwrap();
    assert!(!app.has_pending_changes());
    assert_eq!(app.documents()[0].encode_working().unwrap(), bytes);
}

#[test]
fn restoring_a_deleted_record_preserves_survivors_and_their_edits() {
    let (_dir, session) = common::workspace();
    let mut app = session;
    let file_id = app.documents()[0].entry().file_id;
    let ids = [
        app.documents()[0].record_id_at(0).unwrap(),
        app.documents()[0].record_id_at(1).unwrap(),
    ];
    app.apply_intent(EditIntent::DeleteUnit {
        file_id,
        record_id: ids[0],
    })
    .unwrap();
    app.apply_intent(EditIntent::SetUnitClass {
        file_id,
        record_id: ids[1],
        jid: 0xEEEE_FFFF,
    })
    .unwrap();
    app.apply_intent(EditIntent::SetGold { file_id, gold: 500 })
        .unwrap();
    app.discard_pending(DiscardScope::Record {
        file_id,
        record_id: ids[0],
    })
    .unwrap();
    assert_eq!(
        [
            app.documents()[0].record_id_at(0).unwrap(),
            app.documents()[0].record_id_at(1).unwrap()
        ],
        ids
    );
    let save = app.documents()[0].working_save().unwrap();
    assert_eq!(save.unit_at(0).unwrap().active_class, 0x3333_4444);
    assert_eq!(save.unit_at(1).unwrap().active_class, 0xEEEE_FFFF);
    assert_eq!(save.economy().unwrap().unwrap().gold, 500);
}

#[test]
fn confirmation_rejects_a_changed_preview_without_losing_work() {
    let (_dir, session) = common::workspace();
    let mut app = session;
    let file_id = app.documents()[0].entry().file_id;
    app.apply_intent(EditIntent::SetGold { file_id, gold: 500 })
        .unwrap();
    let preview = app.preview_discard(DiscardScope::Workspace);
    app.apply_intent(EditIntent::SetRenown {
        file_id,
        renown: 600,
    })
    .unwrap();
    let revision = app.session_revision();
    assert!(app.apply_discard(&preview).is_err());
    assert_eq!(app.compute_pending_changes().len(), 2);
    assert_eq!(app.session_revision(), revision);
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
    let (_dir, session) = common::workspace_from_bytes(&bytes);
    let mut app = session;
    let file_id = app.documents()[0].entry().file_id;
    let ids = [
        app.documents()[0].record_id_at(0).unwrap(),
        app.documents()[0].record_id_at(1).unwrap(),
    ];
    app.apply_intent(EditIntent::SetUnitClass {
        file_id,
        record_id: ids[1],
        jid: 0xEEEE_FFFF,
    })
    .unwrap();
    app.apply_intent(EditIntent::DeleteUnit {
        file_id,
        record_id: ids[0],
    })
    .unwrap();
    app.discard_pending(DiscardScope::Record {
        file_id,
        record_id: ids[0],
    })
    .unwrap();
    let restored = app.documents()[0].working_save().unwrap();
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
    assert_eq!(
        [
            app.documents()[0].record_id_at(0).unwrap(),
            app.documents()[0].record_id_at(1).unwrap()
        ],
        ids
    );
}

#[test]
fn widening_a_flag_retains_its_map_and_duplicate_hash_occurrence() {
    let (_dir, session) = common::workspace();
    let mut app = session;
    let file_id = app.documents()[0].entry().file_id;
    app.apply_intent(EditIntent::SetFlag {
        file_id,
        flag_hash: 0xAABB_CCDE,
        value: 300,
        occurrence: None,
    })
    .unwrap();
    let flags = app.documents()[0].working_save().unwrap().flags();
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
    let pending = app.compute_pending_changes();
    assert_eq!(pending.len(), 1);
    assert_eq!(pending.diffs[0].field_id.as_str(), "flags.1.AABBCCDE.0");
}

#[test]
fn discarding_a_widened_flag_restores_width_and_bytes_preserving_other_edits() {
    let (_dir, session) = common::workspace();
    let mut app = session;
    let file_id = app.documents()[0].entry().file_id;
    let baseline = app.documents()[0].baseline_bytes().to_vec();
    app.apply_intent(EditIntent::SetFlag {
        file_id,
        flag_hash: 0xAABB_CCDE,
        value: 300,
        occurrence: None,
    })
    .unwrap();
    app.apply_intent(EditIntent::SetGold { file_id, gold: 800 })
        .unwrap();
    app.discard_pending(DiscardScope::Field {
        file_id,
        record_id: None,
        field_id: FieldId::new("flags.1.AABBCCDE.0"),
    })
    .unwrap();
    let save = app.documents()[0].working_save().unwrap();
    let flags = save.flags();
    assert_eq!(flags.maps[1].flags.len(), 2);
    assert_eq!(flags.maps[1].flags[0].value, 1);
    assert!(!flags.maps[1].flags[0].is_wide);
    assert_eq!(save.economy().unwrap().unwrap().gold, 800);
    app.discard_pending(DiscardScope::Field {
        file_id,
        record_id: None,
        field_id: FieldId::new("economy.gold"),
    })
    .unwrap();
    assert!(!app.has_pending_changes());
    assert_eq!(app.documents()[0].encode_working().unwrap(), baseline);
}

#[test]
fn discarding_a_new_flag_removes_only_the_added_entry() {
    let (_dir, session) = common::workspace();
    let mut app = session;
    let file_id = app.documents()[0].entry().file_id;
    let baseline = app.documents()[0].baseline_bytes().to_vec();
    app.apply_intent(EditIntent::SetFlag {
        file_id,
        flag_hash: 0xDDEE_FF00,
        value: 999,
        occurrence: None,
    })
    .unwrap();
    app.discard_pending(DiscardScope::Field {
        file_id,
        record_id: None,
        field_id: FieldId::new("flags.0.DDEEFF00.0"),
    })
    .unwrap();
    let flags = app.documents()[0].working_save().unwrap().flags();
    assert_eq!(flags.maps[0].flags.len(), 1);
    assert_eq!(flags.maps[0].flags[0].hash, 0xABCD_0101);
    assert_eq!(flags.maps[1].flags.len(), 2);
    assert!(!app.has_pending_changes());
    assert_eq!(app.documents()[0].encode_working().unwrap(), baseline);
}

#[test]
fn preview_cannot_be_reused_in_another_session_or_document_generation() {
    use fefw_ui::application::workspace::DocumentGeneration;
    let (_dir, session) = common::workspace();
    let mut app = session;
    let file_id = app.documents()[0].entry().file_id;
    app.apply_intent(EditIntent::SetGold { file_id, gold: 800 })
        .unwrap();
    let preview = app.preview_discard(DiscardScope::Workspace);
    let mut another_session = preview.clone();
    another_session.session_id = fefw_ui::application::workspace::SessionId::new();
    assert!(app.apply_discard(&another_session).is_err());
    let mut changed_generation = preview.clone();
    let original = changed_generation.document_revisions[0].1;
    changed_generation.document_revisions[0].1 = DocumentGeneration(original.0 + 1);
    assert!(app.apply_discard(&changed_generation).is_err());
    assert_eq!(
        app.documents()[0]
            .working_save()
            .unwrap()
            .economy()
            .unwrap()
            .unwrap()
            .gold,
        800
    );
}

#[test]
fn restoring_a_deleted_identity_after_recreating_it_is_rejected() {
    let bytes = common::save_bytes_with_pids([0x1111_2222, 0x1111_2223]);
    let (_dir, session) = common::workspace_from_bytes(&bytes);
    let mut app = session;
    let file_id = app.documents()[0].entry().file_id;
    let ids = [
        app.documents()[0].record_id_at(0).unwrap(),
        app.documents()[0].record_id_at(1).unwrap(),
    ];

    // Delete the first character, then create a fresh record with the same identity. The dialog
    // filter allows this because the working save no longer contains that identity.
    app.apply_intent(EditIntent::DeleteUnit {
        file_id,
        record_id: ids[0],
    })
    .unwrap();
    app.apply_intent(EditIntent::CreateUnit {
        file_id,
        template_idx: 0,
        pid: 0x1111_2222,
        class_jid: 0x3333_4444,
    })
    .unwrap();
    assert_eq!(
        app.documents()[0]
            .working_save()
            .unwrap()
            .units()
            .unwrap()
            .iter()
            .filter(|unit| unit.person_id == 0x1111_2222)
            .count(),
        1
    );

    // Discarding the deletion must not resurrect a second copy of the identity that was recreated.
    let result = app.discard_pending(DiscardScope::Record {
        file_id,
        record_id: ids[0],
    });
    match result {
        Err(SaveError::DuplicateCharacter(pid)) => {
            assert_eq!(pid, 0x1111_2222)
        }
        other => panic!("expected a duplicate identity rejection, got {other:?}"),
    }
    assert_eq!(app.documents()[0].working_save().unwrap().unit_count(), 2);
    let save = app.documents()[0].working_save().unwrap();
    assert_eq!(
        save.units()
            .unwrap()
            .iter()
            .filter(|unit| unit.person_id == 0x1111_2222)
            .count(),
        1,
        "the rejected restore must not leave a duplicate record behind"
    );
}

#[test]
fn duplicate_flag_hash_toggle_targets_the_requested_occurrence() {
    let bytes = common::save_bytes();
    let mut save = fefw_core::SaveFile::from_bytes(bytes, None).expect("parse save");

    // The fixture's second flag map holds 0xAABBCCDE twice (values 1 and 9).
    let registry = save.flags();
    assert_eq!(registry.maps[1].flags[0].hash, 0xAABB_CCDE);
    assert_eq!(registry.maps[1].flags[0].value, 1);
    assert_eq!(registry.maps[1].flags[1].value, 9);

    save.set_flag_at(1, 1, 0xAABB_CCDE, 0)
        .expect("set second occurrence");
    let registry = save.flags();
    assert_eq!(
        registry.maps[1].flags[0].value, 1,
        "the first occurrence must stay untouched"
    );
    assert_eq!(
        registry.maps[1].flags[1].value, 0,
        "the requested second occurrence must change"
    );

    // A stale/incorrect target identity is rejected with context instead of editing another row.
    let error = save
        .set_flag_at(1, 0, 0xDEAD_BEEF, 1)
        .expect_err("wrong hash must be rejected");
    assert!(error.to_string().contains("has hash"), "{error}");
}
