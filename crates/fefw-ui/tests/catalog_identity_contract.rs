mod support;

use std::collections::BTreeMap;

#[path = "application_common/mod.rs"]
mod common;

use fefw_core::domain::CarriedItem;
use fefw_ui::application::storage::workspace_reader::WorkspaceReader;
use fefw_ui::application::workspace::{
    CatalogIdentityPolicy, CoveragePolicy, EditIntent, EditorIntent, FolderGeneration, SessionId,
    WorkspaceApplication, WorkspaceId,
};
use fefw_ui::state::AppState;

use common::SessionFixtureExt;

fn workspace() -> (tempfile::TempDir, WorkspaceApplication) {
    let directory = tempfile::tempdir().expect("workspace directory");
    std::fs::write(
        directory.path().join("Auto"),
        support::synthetic_save_bytes(),
    )
    .expect("write fixture");
    let capture = WorkspaceReader::with_default_config()
        .capture_workspace(
            directory.path(),
            WorkspaceId::new(),
            FolderGeneration::initial(),
            &CoveragePolicy::managed_files_v2(),
        )
        .expect("capture fixture");
    let session =
        WorkspaceApplication::from_captured(capture, SessionId::new()).expect("fixture session");
    (directory, session)
}

#[test]
fn typed_and_direct_application_routes_reject_unverified_insertions_atomically() {
    let (_directory, session) = workspace();
    let mut app = session;
    let before = app.snapshot();
    let file = before.files[0].file_id;
    let record = &before.files[0].records[0];
    let record_id = record.record_id;
    let add = record
        .carried_add_target
        .clone()
        .expect("empty carried slot");
    assert!(
        app.submit_intent(EditorIntent::add_inventory(add, 0x1720_7E72, 1))
            .is_err()
    );
    assert_eq!(app.snapshot(), before);
    for intent in [
        EditIntent::AddUnitItem {
            file_id: file,
            record_id,
            item_id: 0xC001_ECD5,
        },
        EditIntent::AddUnitSkill {
            file_id: file,
            record_id,
            list_idx: 5,
            skill_id: 0x0657_2A0C,
        },
        EditIntent::SetUnitSkill {
            file_id: file,
            record_id,
            list_idx: 0,
            entry_idx: 0,
            skill_id: 0x9A3C_3C3D,
        },
        EditIntent::ReplaceConvoySlot {
            file_id: file,
            slot_idx: 100,
            item_id: 0x51BB_C3A2,
            qty: 1,
        },
        EditIntent::ReplaceConvoySlots {
            file_id: file,
            updates: BTreeMap::from([(100, (0x1720_7E72, 1))]),
        },
    ] {
        assert!(app.apply_intent(intent).is_err());
        assert_eq!(app.snapshot(), before);
    }
}

#[test]
fn existing_unknown_values_can_be_removed_reordered_or_have_quantity_changed() {
    let (_directory, session) = workspace();
    let mut app = session;
    let file = app.documents()[0].entry().file_id;
    app.edit_working_save(file, |save| {
        save.write_carried_items(0, &[CarriedItem::normal(0xDEAD_BEEF)])
            .expect("seed unknown item");
    })
    .expect("publish unknown item");
    let record_id = app.snapshot().files[0].records[0].record_id;
    assert!(
        app.apply_intent(EditIntent::AddUnitItem {
            file_id: file,
            record_id,
            item_id: 0xDEAD_BEEF
        })
        .is_err()
    );
    assert!(
        app.apply_intent(EditIntent::AddUnitSkill {
            file_id: file,
            record_id,
            list_idx: 0,
            skill_id: 0xCD7E_6704
        })
        .is_err()
    );
    app.apply_intent(EditIntent::RemoveUnitItem {
        file_id: file,
        record_id,
        entry_idx: 0,
    })
    .expect("remove unknown existing item");
    app.apply_intent(EditIntent::ReplaceConvoySlots {
        file_id: file,
        updates: BTreeMap::from([(0, (0x5002, 10)), (1, (0x5001, 5))]),
    })
    .expect("reorder existing unknown items");
    app.apply_intent(EditIntent::ReplaceConvoySlot {
        file_id: file,
        slot_idx: 1,
        item_id: 0x5001,
        qty: 7,
    })
    .expect("change existing unknown quantity");
    app.apply_intent(EditIntent::ReplaceConvoySlot {
        file_id: file,
        slot_idx: 0,
        item_id: 0,
        qty: 0,
    })
    .expect("clear unknown existing item");
    let before_copy = app.snapshot();
    assert!(
        app.apply_intent(EditIntent::ReplaceConvoySlots {
            file_id: file,
            updates: BTreeMap::from([(100, (0x5001, 1))])
        })
        .is_err()
    );
    assert_eq!(app.snapshot(), before_copy);
}

#[test]
fn adapter_uses_the_same_verified_policy_for_unit_and_batch_writes() {
    let (directory, _) = workspace();
    let app_directory = tempfile::tempdir().expect("app directory");
    let mut state = AppState::new_in(app_directory.path().to_owned());
    state.set_app_language("en-US").expect("switch language");
    state
        .load_folder(directory.path().to_owned())
        .expect("load workspace");
    let record_id = state.unit_record_id(0).expect("first record");
    let file_id = state.current_file_id.expect("active file");
    if !state.catalog.has_verified_entities() {
        assert!(state.selectable_item_ids().is_empty());
    }
    let before = state
        .active_save()
        .expect("active save")
        .container()
        .payload
        .clone();
    assert!(state.add_unit_item(record_id, 0x1720_7E72).is_err());
    assert!(state.add_unit_skill(record_id, 5, 0x0657_2A0C).is_err());
    assert!(
        state
            .apply_convoy_batch_slots(file_id, BTreeMap::from([(100, (0xC001_ECD5, 1))]))
            .is_err()
    );
    assert_eq!(
        state
            .active_save()
            .expect("active save")
            .container()
            .payload,
        before
    );

    let catalog_directory = tempfile::tempdir().expect("catalog directory");
    support::catalog::write(catalog_directory.path());
    // Install the catalog through the composition root so the application and adapter
    // receive the same identity policy, rather than replacing only display metadata.
    drop(state);
    let mut state = AppState::new_in_with_catalog(
        app_directory.path().to_owned(),
        Some(catalog_directory.path().to_owned()),
    );
    state.set_app_language("en-US").expect("switch language");
    state
        .load_folder(directory.path().to_owned())
        .expect("reload workspace with verified catalog");
    let record_id = state.unit_record_id(0).expect("first record");
    state
        .add_unit_item(record_id, 0xCAC4_F645)
        .expect("verified item inserts");
    state
        .add_unit_skill(record_id, 5, 0xCD7E_6704)
        .expect("verified skill inserts");
    let unit = state
        .active_save()
        .expect("active save")
        .unit_at(0)
        .expect("unit");
    assert_eq!(unit.items[0].id, 0xCAC4_F645);
    assert_eq!(unit.skill_lists[5], [0xCD7E_6704]);
    let descriptions = state.item_descriptions(0xCAC4_F645);
    assert_eq!(descriptions.len(), 2);
    assert_eq!(descriptions[0].text, support::catalog::DESCRIPTION);
    assert!(descriptions[1].unresolved_controls);
    assert!(
        !descriptions
            .iter()
            .any(|description| description.title == "enhanced_description")
    );
}

#[test]
fn verified_identity_policy_allows_typed_carried_insertions() {
    let (_directory, session) = workspace();
    let mut app =
        session.with_catalog_identities(CatalogIdentityPolicy::new([0xCAC4_F645], [0xCD7E_6704]));
    let before = app.snapshot();
    let target = before.files[0].records[0]
        .carried_add_target
        .clone()
        .expect("empty carried slot");
    app.submit_intent(EditorIntent::add_inventory(target, 0xCAC4_F645, 1))
        .expect("verified identity writes");
    assert_eq!(
        app.snapshot().files[0].records[0].carried_items[0].item_id,
        0xCAC4_F645
    );
}

#[test]
fn catalog_directory_and_identity_sets_survive_language_changes() {
    let app_directory = tempfile::tempdir().expect("app directory");
    let catalog_directory = tempfile::tempdir().expect("catalog directory");
    support::catalog::write(catalog_directory.path());
    let mut state = AppState::new_in_with_catalog(
        app_directory.path().to_owned(),
        Some(catalog_directory.path().to_owned()),
    );
    state.set_app_language("en-US").expect("switch language");
    let items = state.selectable_item_ids();
    let skills = state.selectable_skill_ids();
    assert_eq!(items.len(), 2);
    for language in ["zh-CN", "ja-JP", "en-US"] {
        state.set_app_language(language).expect("switch language");
        assert_eq!(state.selectable_item_ids(), items);
        assert_eq!(state.selectable_skill_ids(), skills);
        let descriptions = state.item_descriptions(0xCAC4_F645);
        assert_eq!(descriptions[0].title, state.t("catalog.description"));
        assert_eq!(
            descriptions[1].title,
            state.t("catalog.enhanced_description")
        );
        assert!(
            !state
                .t("catalog.definitions_required")
                .contains("catalog.definitions_required")
        );
        assert!(
            !state
                .t("catalog.parameters_unresolved")
                .contains("catalog.parameters_unresolved")
        );
    }
}

fn skill_session(
    lists: &[Vec<u32>],
    other_lists: &[Vec<u32>],
) -> (tempfile::TempDir, WorkspaceApplication) {
    let (directory, session) = workspace();
    let mut app = session;
    let file_id = app.documents()[0].entry().file_id;
    app.edit_working_save(file_id, |save| {
        for (unit_index, lists) in [(0, lists), (1, other_lists)] {
            for (list_index, entries) in lists.iter().enumerate() {
                save.write_skill_list(unit_index, list_index, entries)
                    .expect("seed skill-list fixture");
            }
        }
    })
    .expect("publish skill-list fixture");
    (directory, app)
}

#[test]
fn application_rejects_skill_writes_to_derived_unknown_and_wrong_action_lists() {
    let lists = [vec![10], vec![11], vec![12], vec![13], vec![14], vec![15]];
    let (_directory, session) = skill_session(&lists, &lists);
    let mut app = session
        .with_catalog_identities(CatalogIdentityPolicy::new([], [10, 11, 12, 13, 14, 15, 16]));
    let before = app.snapshot();
    let file_id = before.files[0].file_id;
    let record_id = before.files[0].records[0].record_id;
    for list_idx in [0, 1, 2, 3, 4, 6, usize::MAX] {
        for intent in [
            EditIntent::AddUnitSkill {
                file_id,
                record_id,
                list_idx,
                skill_id: 16,
            },
            EditIntent::RemoveUnitSkill {
                file_id,
                record_id,
                list_idx,
                entry_idx: 0,
            },
        ] {
            let error = app
                .apply_intent(intent)
                .expect_err("only learned-list length changes are supported");
            assert!(error.to_string().contains("does not allow"), "{error}");
            assert_eq!(app.snapshot(), before);
        }
    }
    for list_idx in [2, 3, 4, 5, 6, usize::MAX] {
        for skill_id in [16, lists.get(list_idx).map_or(16, |list| list[0])] {
            let error = app
                .apply_intent(EditIntent::SetUnitSkill {
                    file_id,
                    record_id,
                    list_idx,
                    entry_idx: 0,
                    skill_id,
                })
                .expect_err("only equipped lists support replacement");
            assert!(
                error.to_string().contains("does not allow replacement"),
                "{error}"
            );
            assert_eq!(app.snapshot(), before);
        }
    }
}

#[test]
fn equipped_replacement_requires_admitted_identity_and_unambiguous_observed_role() {
    let lists = [vec![10], vec![11], vec![], vec![], vec![], vec![]];
    let other_lists = [vec![20, 30], vec![21, 30], vec![], vec![], vec![], vec![]];
    let (_directory, session) = skill_session(&lists, &other_lists);
    let mut app = session.with_catalog_identities(CatalogIdentityPolicy::new([], [20, 21, 30, 40]));
    let before = app.snapshot();
    let file_id = before.files[0].file_id;
    let record_id = before.files[0].records[0].record_id;
    for (list_idx, skill_id) in [(0, 21), (1, 20), (0, 30), (1, 30), (0, 40), (1, 40)] {
        let error = app
            .apply_intent(EditIntent::SetUnitSkill {
                file_id,
                record_id,
                list_idx,
                entry_idx: 0,
                skill_id,
            })
            .expect_err("wrong, conflicting and unknown roles stay read-only");
        assert!(
            error.to_string().contains("equipped-role evidence"),
            "{error}"
        );
        assert_eq!(app.snapshot(), before);
    }
    app.apply_intent(EditIntent::SetUnitSkill {
        file_id,
        record_id,
        list_idx: 0,
        entry_idx: 0,
        skill_id: 10,
    })
    .expect("unchanged existing identity remains a no-op without a catalog entry");
    assert_eq!(app.snapshot(), before);
    app.apply_intent(EditIntent::SetUnitSkill {
        file_id,
        record_id,
        list_idx: 0,
        entry_idx: 0,
        skill_id: 20,
    })
    .expect("observed art replaces an art");
    app.apply_intent(EditIntent::SetUnitSkill {
        file_id,
        record_id,
        list_idx: 1,
        entry_idx: 0,
        skill_id: 21,
    })
    .expect("observed trait replaces a trait");
    let session = app;
    let unit = session.documents()[0]
        .working_save()
        .expect("working save")
        .unit_at(0)
        .expect("first unit");
    assert_eq!(unit.skill_lists[0], [20]);
    assert_eq!(unit.skill_lists[1], [21]);
}

#[test]
fn equipped_capacity_and_missing_entries_fail_before_mutation() {
    for arts in [vec![], vec![10, 11, 12, 13, 14, 15]] {
        let lists = [arts, vec![16], vec![], vec![], vec![], vec![]];
        let (_directory, session) = skill_session(&lists, &lists);
        let mut app = session.with_catalog_identities(CatalogIdentityPolicy::new([], [10, 20]));
        let before = app.snapshot();
        let file_id = before.files[0].file_id;
        let record_id = before.files[0].records[0].record_id;
        for entry_idx in [0, 5, usize::MAX] {
            assert!(
                app.apply_intent(EditIntent::SetUnitSkill {
                    file_id,
                    record_id,
                    list_idx: 0,
                    entry_idx,
                    skill_id: 10,
                })
                .is_err()
            );
            assert_eq!(app.snapshot(), before);
        }
    }
}

#[test]
fn learned_add_remove_and_no_op_keep_equipped_links_intact() {
    let lists = [vec![10], vec![11], vec![], vec![], vec![], vec![10, 11, 99]];
    let (_directory, session) = skill_session(&lists, &lists);
    let mut app = session.with_catalog_identities(CatalogIdentityPolicy::new([], [20]));
    let before = app.snapshot();
    let file_id = before.files[0].file_id;
    let record_id = before.files[0].records[0].record_id;
    for entry_idx in [0, 1, 3, usize::MAX] {
        assert!(
            app.apply_intent(EditIntent::RemoveUnitSkill {
                file_id,
                record_id,
                list_idx: 5,
                entry_idx,
            })
            .is_err()
        );
        assert_eq!(app.snapshot(), before);
    }
    assert!(
        app.apply_intent(EditIntent::AddUnitSkill {
            file_id,
            record_id,
            list_idx: 5,
            skill_id: 99,
        })
        .is_err()
    );
    assert_eq!(app.snapshot(), before);
    app.apply_intent(EditIntent::RemoveUnitSkill {
        file_id,
        record_id,
        list_idx: 5,
        entry_idx: 2,
    })
    .expect("unlinked unknown learned entry may be removed");
    app.apply_intent(EditIntent::AddUnitSkill {
        file_id,
        record_id,
        list_idx: 5,
        skill_id: 20,
    })
    .expect("admitted skill may be learned without inferring an equipped category");
    let added = app.snapshot();
    app.apply_intent(EditIntent::AddUnitSkill {
        file_id,
        record_id,
        list_idx: 5,
        skill_id: 20,
    })
    .expect("duplicate admitted learned addition preserves the session no-op contract");
    assert_eq!(app.snapshot(), added);
    let session = app;
    let unit = session.documents()[0]
        .working_save()
        .expect("working save")
        .unit_at(0)
        .expect("first unit");
    assert_eq!(unit.skill_lists[0], [10]);
    assert_eq!(unit.skill_lists[1], [11]);
    assert_eq!(unit.skill_lists[5], [10, 11, 20]);
}

#[test]
fn adapter_skill_role_checks_reject_bypasses_even_with_verified_catalog_ids() {
    let (directory, _) = workspace();
    let app_directory = tempfile::tempdir().expect("app directory");
    let catalog_directory = tempfile::tempdir().expect("catalog directory");
    support::catalog::write(catalog_directory.path());
    let mut state = AppState::new_in_with_catalog(
        app_directory.path().to_owned(),
        Some(catalog_directory.path().to_owned()),
    );
    state.set_app_language("en-US").expect("switch language");
    state
        .load_folder(directory.path().to_owned())
        .expect("load workspace");
    let record_id = state.unit_record_id(0).expect("first record");
    let before = state
        .active_save()
        .expect("active save")
        .container()
        .payload
        .clone();
    let revision = state
        .workspace()
        .expect("workspace session")
        .session_revision();
    for list_idx in [0, 1, 2, 3, 4, 6] {
        assert!(
            state
                .add_unit_skill(record_id, list_idx, 0xCD7E_6704)
                .is_err()
        );
        assert!(state.remove_unit_skill(record_id, list_idx, 0).is_err());
    }
    for list_idx in [2, 3, 4, 5, 6] {
        assert!(
            state
                .set_unit_skill(record_id, list_idx, 0, 0xCD7E_6704)
                .is_err()
        );
    }
    assert_eq!(
        state
            .active_save()
            .expect("active save")
            .container()
            .payload,
        before
    );
    assert_eq!(
        state
            .workspace()
            .expect("workspace session")
            .session_revision(),
        revision
    );
    state
        .add_unit_skill(record_id, 5, 0xCD7E_6704)
        .expect("verified learned add still succeeds");
    let after_add = state
        .active_save()
        .expect("active save")
        .container()
        .payload
        .clone();
    assert!(state.remove_unit_skill(record_id, 5, 0).is_err());
    assert_eq!(
        state
            .active_save()
            .expect("active save")
            .container()
            .payload,
        after_add
    );
}
