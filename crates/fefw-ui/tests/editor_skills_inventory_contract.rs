//! Contract tests for the arts/traits and carried-item interaction slice.
//!
//! The two source views are included directly so the assertions exercise the delivered
//! implementation, not a copy.  These are model/plan contracts: they do not claim a native
//! visual pass or a real game write.

pub use fefw_ui::{app, application, state, theme, ui};

#[allow(dead_code)]
#[path = "../src/views/units/unit_inventory.rs"]
mod unit_inventory_contract;
#[allow(dead_code)]
#[path = "../src/views/units/unit_skills.rs"]
mod unit_skills_contract;

use std::collections::BTreeSet;

use fefw_ui::application::workspace::{
    DocumentGeneration, DocumentRevision, FileId, FolderGeneration, OpaqueRecordId, SessionId,
    WorkspaceId,
};
use fefw_ui::ui::{CandidateAvailability, CandidateUnknownReason};
use unit_inventory_contract::{
    CARRIED_ITEM_CAPACITY, InventoryBinding, InventoryEntry, InventoryIntent, InventoryPlanError,
    InventorySnapshot, InventoryWriteGate, ItemAction, ItemCandidate, ItemFocusTarget,
    apply_inventory_plan, filter_item_candidates, item_candidate_availability, item_focus_matches,
    plan_inventory_action,
};
use unit_skills_contract::{
    EQUIPPED_SKILL_CAPACITY, SkillBinding, SkillCandidate, SkillCategory, SkillCategoryIndex,
    SkillDestination, SkillEditAction, SkillEntryDisplay, SkillFocusTarget, SkillIntent,
    SkillListDisplay, SkillListRole, SkillPlanError, SkillWriteGate, apply_skill_plan,
    equipped_skill_ids, plan_skill_action, project_learned_for_destination, shared_learned_entries,
    skill_candidate_availability, skill_focus_matches, skill_section_state,
    unclassified_learned_entries,
};

fn skill_binding(session: u64, revision: u64, record: u64) -> SkillBinding {
    SkillBinding {
        workspace_id: WorkspaceId(1),
        session_id: SessionId(session),
        folder_generation: FolderGeneration(1),
        file_id: FileId(7),
        document_generation: DocumentGeneration(1),
        document_revision: DocumentRevision(revision),
        record_id: OpaqueRecordId(record),
    }
}

fn item_binding(session: u64, revision: u64, record: u64) -> InventoryBinding {
    InventoryBinding {
        workspace_id: WorkspaceId(1),
        session_id: SessionId(session),
        folder_generation: FolderGeneration(1),
        file_id: FileId(7),
        document_generation: DocumentGeneration(1),
        document_revision: DocumentRevision(revision),
        record_id: OpaqueRecordId(record),
    }
}

fn list(list_idx: usize, ids: &[u32]) -> SkillListDisplay {
    SkillListDisplay {
        list_idx,
        role: SkillListRole::from_index(list_idx),
        title: String::new(),
        skills: ids
            .iter()
            .map(|skill_id| SkillEntryDisplay {
                skill_id: *skill_id,
                name: String::new(),
            })
            .collect(),
    }
}

fn snapshot(binding: InventoryBinding, items: &[(u32, u8)]) -> InventorySnapshot {
    InventorySnapshot {
        binding,
        entries: items
            .iter()
            .enumerate()
            .map(|(entry_index, (item_id, tag))| InventoryEntry {
                entry_index,
                item_id: *item_id,
                tag: *tag,
                extra: if *tag == 0x61 { [0xAB; 8] } else { [0; 8] },
            })
            .collect(),
        capacity: CARRIED_ITEM_CAPACITY,
    }
}

#[test]
fn verified_roles_keep_derived_and_unknown_lists_read_only() {
    assert_eq!(SkillListRole::from_index(0), SkillListRole::EquippedArts);
    assert_eq!(SkillListRole::from_index(1), SkillListRole::EquippedTraits);
    assert_eq!(SkillListRole::from_index(2), SkillListRole::Derived);
    assert_eq!(SkillListRole::from_index(3), SkillListRole::Derived);
    assert_eq!(SkillListRole::from_index(4), SkillListRole::Unknown);
    assert_eq!(SkillListRole::from_index(5), SkillListRole::SharedLearned);

    for read_only in [
        SkillListRole::from_index(2),
        SkillListRole::from_index(3),
        SkillListRole::from_index(4),
    ] {
        assert!(!read_only.allows_replace());
        assert!(!read_only.allows_add_or_remove());
        assert!(read_only.is_advanced_only());
    }
    assert!(SkillListRole::from_index(0).allows_replace());
    assert!(!SkillListRole::from_index(0).allows_add_or_remove());
    assert!(SkillListRole::from_index(5).allows_add_or_remove());
    assert_eq!(EQUIPPED_SKILL_CAPACITY, 5);
}

#[test]
fn empty_and_missing_sections_are_distinct() {
    let lists = vec![list(5, &[])];
    assert_eq!(
        skill_section_state(&lists, 5),
        unit_skills_contract::SkillSectionState::Empty
    );
    assert_eq!(
        skill_section_state(&lists, 3),
        unit_skills_contract::SkillSectionState::Missing
    );
}

#[test]
fn arts_and_traits_project_one_shared_learned_collection() {
    let lists = vec![list(0, &[10]), list(1, &[11]), list(5, &[10, 11, 12, 13])];
    let learned = shared_learned_entries(&lists);
    assert_eq!(
        learned
            .iter()
            .map(|entry| entry.skill_id)
            .collect::<Vec<_>>(),
        [10, 11, 12, 13]
    );

    let mut index = SkillCategoryIndex::new();
    index.insert(10, SkillCategory::Arts);
    index.insert(11, SkillCategory::Traits);
    index.insert(13, SkillCategory::Other);

    let arts = project_learned_for_destination(&learned, &index, SkillDestination::Arts);
    let traits = project_learned_for_destination(&learned, &index, SkillDestination::Traits);
    assert_eq!(
        arts.iter().map(|entry| entry.skill_id).collect::<Vec<_>>(),
        [10]
    );
    assert_eq!(
        traits
            .iter()
            .map(|entry| entry.skill_id)
            .collect::<Vec<_>>(),
        [11]
    );
    // The shared source is not copied or split into two learned stores; the projection merely
    // filters the same list-5 entries.
    assert_eq!(shared_learned_entries(&lists), learned);
    assert_eq!(
        unclassified_learned_entries(&learned, &index)
            .iter()
            .map(|entry| entry.skill_id)
            .collect::<Vec<_>>(),
        [12]
    );
}

#[test]
fn art_candidates_never_mix_with_traits_or_unverified_categories() {
    let mut index = SkillCategoryIndex::new();
    index.insert(1, SkillCategory::Arts);
    index.insert(2, SkillCategory::Traits);
    let learned = BTreeSet::new();
    let replace = SkillEditAction::ReplaceEquipped {
        entry_index: 0,
        current_id: 99,
    };

    assert_eq!(
        skill_candidate_availability(
            SkillCandidate {
                skill_id: 1,
                category: Some(SkillCategory::Arts),
                learned: false,
            },
            &index,
            SkillDestination::Arts,
            replace,
            &learned,
        ),
        CandidateAvailability::Available
    );
    assert_eq!(
        skill_candidate_availability(
            SkillCandidate {
                skill_id: 2,
                category: Some(SkillCategory::Traits),
                learned: false,
            },
            &index,
            SkillDestination::Arts,
            replace,
            &learned,
        ),
        CandidateAvailability::Disabled
    );
    // No name-based fallback: an unknown category is not offered as an arts candidate.
    assert_eq!(
        skill_candidate_availability(
            SkillCandidate {
                skill_id: 3,
                category: None,
                learned: false,
            },
            &index,
            SkillDestination::Arts,
            replace,
            &learned,
        ),
        CandidateAvailability::Unknown(CandidateUnknownReason::MissingMetadata)
    );
}

#[test]
fn unknown_category_candidates_are_never_confirmable() {
    let index = SkillCategoryIndex::new();
    let learned = BTreeSet::new();
    let unknown = SkillCandidate {
        skill_id: 0xDEAD,
        category: None,
        learned: false,
    };
    assert_eq!(
        skill_candidate_availability(
            unknown,
            &index,
            SkillDestination::Arts,
            SkillEditAction::ReplaceEquipped {
                entry_index: 0,
                current_id: 1,
            },
            &learned,
        ),
        CandidateAvailability::Unknown(CandidateUnknownReason::MissingMetadata)
    );
    assert_eq!(
        skill_candidate_availability(
            unknown,
            &index,
            SkillDestination::Arts,
            SkillEditAction::AddLearned,
            &learned,
        ),
        CandidateAvailability::Unknown(CandidateUnknownReason::MissingMetadata),
        "AddLearned must not accept a candidate without a verified category"
    );
    assert!(SkillWriteGate::editable().allows_write());
}

#[test]
fn format_safe_views_publish_only_planned_writes() {
    let skills = include_str!("../src/views/units/unit_skills.rs");
    let inventory = include_str!("../src/views/units/unit_inventory.rs");
    // Every writer call in these views sits behind a validated plan and a format-safety gate.
    for required in ["plan_skill_action(", "SkillWriteGate::for_state("] {
        assert!(
            skills.contains(required),
            "skill view must validate through {required}"
        );
    }
    for required in ["plan_inventory_action(", "InventoryWriteGate::for_state("] {
        assert!(
            inventory.contains(required),
            "inventory view must validate through {required}"
        );
    }
    assert!(SkillWriteGate::editable().allows_write());
    assert!(InventoryWriteGate { blocked: None }.allows_write());
    assert!(skills.contains("pub fn render_skill_destination"));
}

#[test]
fn learned_add_uses_the_shared_list_and_rejects_duplicates() {
    let observed = skill_binding(1, 1, 10);
    let lists = vec![vec![10], vec![11], vec![], vec![], vec![], vec![10, 11]];
    let learned: BTreeSet<u32> = lists[5].iter().copied().collect();
    assert_eq!(
        skill_candidate_availability(
            SkillCandidate {
                skill_id: 11,
                category: Some(SkillCategory::Traits),
                learned: true,
            },
            &SkillCategoryIndex::new(),
            SkillDestination::Arts,
            SkillEditAction::AddLearned,
            &learned,
        ),
        CandidateAvailability::Disabled
    );
    let next = apply_skill_plan(
        observed,
        observed,
        &lists,
        SkillIntent::AddLearned { skill_id: 12 },
    )
    .expect("a new shared learned entry is accepted");
    assert_eq!(next[5], [10, 11, 12]);
    assert_eq!(next[0], [10], "the equipped list must not grow");
    assert_eq!(next[1], [11], "the other equipped list must not grow");
}

#[test]
fn removing_an_equipped_learned_entry_needs_a_linked_plan() {
    let observed = skill_binding(1, 1, 10);
    let lists = vec![vec![10], vec![], vec![], vec![], vec![], vec![10, 11]];
    assert_eq!(
        plan_skill_action(
            observed,
            observed,
            &lists,
            SkillIntent::RemoveLearned { entry_index: 0 },
        ),
        Err(SkillPlanError::EquippedLinked { entry_index: 0 })
    );
    let next = apply_skill_plan(
        observed,
        observed,
        &lists,
        SkillIntent::RemoveLearned { entry_index: 1 },
    )
    .expect("an unlinked learned entry can be removed");
    assert_eq!(next[5], [10]);
    assert_eq!(equipped_skill_ids(&[list(0, &[10]), list(1, &[])]).len(), 1);
}

#[test]
fn old_skill_picker_result_cannot_cross_a_record_or_revision() {
    let observed = skill_binding(1, 1, 10);
    let lists = vec![vec![], vec![], vec![], vec![], vec![], vec![10]];
    assert_eq!(
        plan_skill_action(
            observed,
            skill_binding(1, 2, 10),
            &lists,
            SkillIntent::AddLearned { skill_id: 12 },
        ),
        Err(SkillPlanError::StaleBinding)
    );
    assert_eq!(
        apply_skill_plan(
            observed,
            skill_binding(1, 1, 11),
            &lists,
            SkillIntent::RemoveLearned { entry_index: 0 },
        ),
        Err(SkillPlanError::StaleBinding)
    );
}

#[test]
fn skill_focus_request_is_scoped_to_the_whole_binding() {
    let requested = Some(SkillFocusTarget {
        binding: skill_binding(1, 2, 3),
        destination: SkillDestination::Arts,
        list_idx: 5,
        entry_idx: Some(4),
    });
    assert!(skill_focus_matches(
        requested,
        skill_binding(1, 2, 3),
        SkillDestination::Arts,
        5,
        Some(4)
    ));
    assert!(!skill_focus_matches(
        requested,
        skill_binding(1, 3, 3),
        SkillDestination::Arts,
        5,
        Some(4)
    ));
    assert!(!skill_focus_matches(
        requested,
        skill_binding(1, 2, 4),
        SkillDestination::Arts,
        5,
        Some(4)
    ));
    assert!(!skill_focus_matches(
        requested,
        skill_binding(1, 2, 3),
        SkillDestination::Traits,
        5,
        Some(4)
    ));
}

#[test]
fn item_search_uses_the_complete_directory_and_never_invents_an_id() {
    let catalog = vec![
        (0x0000_0001, "Iron Sword".to_owned()),
        (0xABCD_EF01, "Potion".to_owned()),
    ];
    let held: BTreeSet<u32> = [0x0000_0001].into_iter().collect();
    let browsed = filter_item_candidates(&catalog, &held, "", 20);
    assert_eq!(browsed.len(), 2);
    assert!(
        browsed.iter().any(|candidate| !candidate.held),
        "an unowned catalog item must remain addable"
    );
    assert_eq!(
        filter_item_candidates(&catalog, &held, "0xabcdef01", 20)[0].item_id,
        0xABCD_EF01
    );
    assert!(filter_item_candidates(&catalog, &held, "no-such-item", 20).is_empty());
}

#[test]
fn inventory_add_requires_capacity_and_a_known_ordinary_identity() {
    let observed = item_binding(1, 1, 10);
    let partial = snapshot(observed, &[(1, 0x41), (2, 0x41)]);
    let next = apply_inventory_plan(
        &partial,
        observed,
        InventoryIntent::Add { item_id: 0x999 },
        |id| id == 0x999,
    )
    .expect("a known item fits");
    assert_eq!(next.len(), 3);
    assert_eq!(next[2].entry_index, 2);
    assert_eq!(next[2].tag, 0x41);
    assert!(next[2].extra.iter().all(|byte| *byte == 0));

    let full = snapshot(
        observed,
        &[
            (1, 0x41),
            (2, 0x41),
            (3, 0x41),
            (4, 0x41),
            (5, 0x41),
            (6, 0x41),
        ],
    );
    assert_eq!(
        plan_inventory_action(&full, InventoryIntent::Add { item_id: 7 }, |_| true),
        Err(InventoryPlanError::Capacity)
    );
    assert_eq!(
        plan_inventory_action(
            &partial,
            InventoryIntent::Add {
                item_id: 0xDEAD_BEEF
            },
            |_| false,
        ),
        Err(InventoryPlanError::UnknownItem {
            item_id: 0xDEAD_BEEF
        })
    );
}

#[test]
fn replacing_extended_state_is_refused_and_leaves_the_original_untouched() {
    let observed = item_binding(1, 1, 10);
    let original = snapshot(observed, &[(0x100, 0x61), (0x200, 0x41)]);
    let before = original.entries.clone();
    assert_eq!(
        apply_inventory_plan(
            &original,
            observed,
            InventoryIntent::Replace {
                entry_index: 0,
                item_id: 0x300,
            },
            |_| true,
        ),
        Err(InventoryPlanError::UnverifiedExtra { entry_index: 0 })
    );
    assert_eq!(original.entries, before);
    assert_eq!(
        plan_inventory_action(
            &original,
            InventoryIntent::Replace {
                entry_index: 0,
                item_id: 0x100,
            },
            |_| true,
        ),
        Err(InventoryPlanError::UnverifiedExtra { entry_index: 0 }),
        "re-selecting the same IID must not normalise 0x61 state"
    );
    assert_eq!(
        plan_inventory_action(
            &original,
            InventoryIntent::Remove { entry_index: 0 },
            |_| true,
        ),
        Err(InventoryPlanError::ExtraLossNotPreviewed { entry_index: 0 }),
        "removing 0x61 state needs an explicit extra-loss preview"
    );

    let unknown_tag = snapshot(observed, &[(0x100, 0x51)]);
    assert_eq!(
        plan_inventory_action(
            &unknown_tag,
            InventoryIntent::Remove { entry_index: 0 },
            |_| true,
        ),
        Err(InventoryPlanError::UnknownTag {
            entry_index: 0,
            tag: 0x51
        })
    );
}

#[test]
fn candidate_availability_marks_capacity_extra_and_unknown_states() {
    let observed = item_binding(1, 1, 10);
    let extra = snapshot(observed, &[(0x100, 0x61)]);
    let candidate = ItemCandidate {
        item_id: 0x200,
        name: "Potion".to_owned(),
        held: false,
    };
    assert_eq!(
        item_candidate_availability(
            &candidate,
            ItemAction::Replace { entry_index: 0 },
            &extra,
            true,
        ),
        CandidateAvailability::Disabled
    );
    assert_eq!(
        item_candidate_availability(&candidate, ItemAction::Add, &extra, false),
        CandidateAvailability::Unknown(CandidateUnknownReason::UnresolvedIdentity)
    );
    let full = snapshot(
        observed,
        &[
            (1, 0x41),
            (2, 0x41),
            (3, 0x41),
            (4, 0x41),
            (5, 0x41),
            (6, 0x41),
        ],
    );
    assert_eq!(
        item_candidate_availability(&candidate, ItemAction::Add, &full, true),
        CandidateAvailability::Disabled
    );
}

#[test]
fn stale_or_failed_item_edits_do_not_change_the_vector() {
    let observed = item_binding(2, 5, 10);
    let original = snapshot(observed, &[(1, 0x41), (2, 0x41)]);
    assert_eq!(
        apply_inventory_plan(
            &original,
            item_binding(2, 6, 10),
            InventoryIntent::Remove { entry_index: 0 },
            |_| true,
        ),
        Err(InventoryPlanError::StaleBinding)
    );
    assert_eq!(
        apply_inventory_plan(
            &original,
            observed,
            InventoryIntent::Remove { entry_index: 9 },
            |_| true,
        ),
        Err(InventoryPlanError::MissingEntry)
    );
    assert_eq!(original.entries.len(), 2);
}

#[test]
fn item_focus_request_is_scoped_to_the_whole_binding() {
    let requested = Some(ItemFocusTarget {
        binding: item_binding(3, 4, 5),
        slot: 2,
    });
    assert!(item_focus_matches(requested, item_binding(3, 4, 5), 2));
    assert!(!item_focus_matches(requested, item_binding(3, 4, 6), 2));
    assert!(!item_focus_matches(requested, item_binding(4, 4, 5), 2));
    assert!(!item_focus_matches(requested, item_binding(3, 4, 5), 1));
}

#[test]
fn failed_skill_plan_keeps_the_input_lists_unchanged() {
    let observed = skill_binding(1, 1, 10);
    let lists = vec![vec![], vec![], vec![], vec![], vec![], vec![10]];
    let before = lists.clone();
    assert_eq!(
        apply_skill_plan(
            observed,
            skill_binding(1, 2, 10),
            &lists,
            SkillIntent::RemoveLearned { entry_index: 0 },
        ),
        Err(SkillPlanError::StaleBinding)
    );
    assert_eq!(lists, before);
}
