mod support;

use std::fs;

use fefw_assets::CatalogResolver;
use fefw_core::domain::SaveFile;
use fefw_ui::application::workspace::NumericField;
use fefw_ui::application::workspace::identity::FileId;
use fefw_ui::state::AppState;
use fefw_ui::views::economy::projection::{
    CampaignRules, EconomyProjection, EconomyValues, RuleValue, Section,
};
use fefw_ui::views::flags::application_flag_write_capabilities;
use fefw_ui::views::flags::projection::{
    DirectionCapability as FlagDirectionCapability, FlagOccurrenceKey, FlagSemantics, FlagSort,
    FlagWriteCapabilities, FlagWriteGates, compare_flags, matches_query, project_flag,
};
use fefw_ui::views::supports::application_support_conversation_capabilities;
use fefw_ui::views::supports::projection::{
    ConversationTarget, ConversationWriteCapabilities,
    DirectionCapability as ConversationCapability, FlagOccurrenceFact, PhaseState, PointTier,
    StageSupport, SupportPairProjection, SupportRank, WriteEligibility, project_conversation,
    relationship_rank,
};
use tempfile::tempdir;

#[test]
fn economy_missing_sections_and_unknown_rules_are_not_fabricated() {
    let missing = EconomyProjection::new(None, None);
    assert_eq!(missing.treasury, Section::Missing);
    assert_eq!(missing.rules, Section::Missing);

    let present = EconomyProjection::new(
        Some(EconomyValues {
            gold: 10_000_000,
            renown: 1_000_000,
            karma_shards: 1_000_000,
        }),
        Some(CampaignRules {
            difficulty: RuleValue::Unknown(7),
            mode: RuleValue::Unknown(2),
            playthrough: RuleValue::Unknown(150),
        }),
    );
    assert_eq!(
        present.treasury.value(),
        Some(EconomyValues {
            gold: 10_000_000,
            renown: 1_000_000,
            karma_shards: 1_000_000,
        })
    );
    let rules = present.rules.value().expect("present rules");
    assert_eq!(rules.difficulty.raw(), 7);
    assert_eq!(rules.mode.raw(), 2);
    assert_eq!(rules.playthrough.raw(), 150);
    assert!(!rules.difficulty.is_known());
    assert!(!rules.mode.is_known());
    assert!(!rules.playthrough.is_known());
}

#[test]
fn economy_drafts_are_owned_by_file_and_field() {
    let first = fefw_ui::views::economy::projection::draft_key(FileId(1), "gold");
    let second = fefw_ui::views::economy::projection::draft_key(FileId(2), "gold");
    let playthrough = fefw_ui::views::economy::projection::draft_key(FileId(1), "playthrough");
    assert_ne!(first, second);
    assert_ne!(first, playthrough);
    assert!(first.contains("file-id-1") || first.contains(":1:"));
}

#[test]
fn numeric_batch_rejects_the_whole_set_without_advancing_revision() {
    let temp = tempdir().expect("temporary directory");
    let app_dir = temp.path().join("app");
    let workspace_dir = temp.path().join("workspace");
    fs::create_dir_all(&app_dir).expect("application directory");
    fs::create_dir_all(&workspace_dir).expect("workspace directory");
    fs::write(workspace_dir.join("Auto"), support::synthetic_save_bytes()).expect("synthetic save");

    let mut state = AppState::new_in(app_dir);
    assert!(state.load_folder(workspace_dir));
    let before_revision = state
        .session
        .as_ref()
        .expect("workspace session")
        .session_revision;
    let before_gold = state
        .save_file
        .as_ref()
        .expect("save")
        .economy()
        .expect("economy result")
        .expect("economy block")
        .gold;

    let rejected = state.apply_numeric_edits(&[
        (NumericField::Gold, 9_999_999),
        (NumericField::Playthrough, 150),
    ]);
    assert!(rejected.is_err(), "an invalid field must reject the batch");
    assert_eq!(
        state
            .session
            .as_ref()
            .expect("workspace session")
            .session_revision,
        before_revision
    );
    assert_eq!(
        state
            .save_file
            .as_ref()
            .expect("save")
            .economy()
            .expect("economy result")
            .expect("economy block")
            .gold,
        before_gold,
        "a rejected batch must not publish the valid fields"
    );

    state
        .apply_numeric_edits(&[
            (NumericField::Gold, 9_999_999),
            (NumericField::Renown, 999_999),
            (NumericField::Karma, 999_999),
        ])
        .expect("valid atomic currency batch");
    assert_eq!(
        state
            .session
            .as_ref()
            .expect("workspace session")
            .session_revision,
        before_revision + 1,
        "one typed batch advances the revision exactly once"
    );
}

fn support_fact(
    map_index: usize,
    entry_index: usize,
    occurrence: u32,
    hash: u32,
    value: i32,
) -> FlagOccurrenceFact {
    FlagOccurrenceFact {
        key: fefw_ui::views::supports::projection::FlagOccurrenceKey {
            map_index,
            entry_index,
            occurrence,
            hash,
        },
        value,
        is_wide: false,
    }
}

#[test]
fn points_and_conversation_rank_are_independent_and_extra_is_retained() {
    let capabilities = ConversationWriteCapabilities::READ_ONLY;
    let conversations = [
        project_conversation(
            SupportRank::C,
            Some("S"),
            Some(11),
            &[support_fact(0, 0, 0, 11, 1)],
            capabilities,
        ),
        project_conversation(
            SupportRank::B,
            Some("S"),
            Some(12),
            &[support_fact(0, 1, 0, 12, 1)],
            capabilities,
        ),
        project_conversation(
            SupportRank::A,
            Some("S"),
            Some(13),
            &[support_fact(0, 2, 0, 13, 0)],
            capabilities,
        ),
        project_conversation(
            SupportRank::S,
            Some("S"),
            Some(14),
            &[support_fact(0, 3, 0, 14, 0)],
            capabilities,
        ),
    ];
    let pair = SupportPairProjection::new(3200, 0xDEAD_BEEF, conversations);
    assert_eq!(pair.point_tier, PointTier::S);
    assert_eq!(pair.relationship_rank(), Some(SupportRank::B));
    assert_eq!(relationship_rank(&pair.conversations), Some(SupportRank::B));
    assert_eq!(pair.extra, 0xDEAD_BEEF);
    assert_eq!(
        pair.conversations[2].state,
        PhaseState::NotReached,
        "max points must not unlock A by itself"
    );
}

#[test]
fn unverified_reverse_and_ambiguous_occurrence_disable_writes() {
    let unverified_reverse = project_conversation(
        SupportRank::C,
        Some("C"),
        Some(21),
        &[support_fact(0, 0, 0, 21, 1)],
        ConversationWriteCapabilities::set_true_only(0),
    );
    // A set-true-only capability leaves the reverse direction without a verified writer, so the
    // UI reports the missing capability rather than an unverified reverse direction.
    assert_eq!(
        unverified_reverse.set_false,
        WriteEligibility::CapabilityUnavailable
    );

    let ambiguous = project_conversation(
        SupportRank::C,
        Some("C"),
        Some(21),
        &[support_fact(0, 0, 0, 21, 0), support_fact(1, 0, 0, 21, 0)],
        ConversationWriteCapabilities::verified(0),
    );
    assert_eq!(ambiguous.target, ConversationTarget::Ambiguous { count: 2 });
    assert_eq!(ambiguous.set_true, WriteEligibility::AmbiguousTarget);
    assert_eq!(ambiguous.set_false, WriteEligibility::AmbiguousTarget);
}

#[test]
fn missing_or_stale_support_capability_disables_set_true() {
    // With no editable document open, the application reports read-only scope.
    let read_only_state = AppState::new();
    assert_eq!(
        application_support_conversation_capabilities(&read_only_state),
        ConversationWriteCapabilities::READ_ONLY
    );
    let unavailable = project_conversation(
        SupportRank::C,
        Some("C"),
        Some(31),
        &[support_fact(0, 0, 0, 31, 0)],
        ConversationWriteCapabilities::READ_ONLY,
    );
    assert_eq!(
        unavailable.set_true,
        WriteEligibility::CapabilityUnavailable
    );

    let stale = project_conversation(
        SupportRank::C,
        Some("C"),
        Some(31),
        &[support_fact(0, 0, 0, 31, 0)],
        ConversationWriteCapabilities {
            observed_revision: 9,
            set_true: ConversationCapability::Verified { revision: 8 },
            set_false: ConversationCapability::Unavailable,
        },
    );
    assert_eq!(stale.set_true, WriteEligibility::StaleCapability);
}

#[test]
fn support_points_write_preserves_extra_and_does_not_add_conversation_flags() {
    let temp = tempdir().expect("temporary directory");
    let app_dir = temp.path().join("app");
    let workspace_dir = temp.path().join("workspace");
    fs::create_dir_all(&app_dir).expect("application directory");
    fs::create_dir_all(&workspace_dir).expect("workspace directory");
    let save_path = workspace_dir.join("Auto");
    fs::write(&save_path, support::synthetic_save_bytes()).expect("synthetic save");

    let mut catalog = CatalogResolver::new();
    catalog
        .load_active_language("en")
        .expect("language catalog");
    let hashes = catalog.support_point_hashes().clone();
    let mut save = SaveFile::from_file(&save_path).expect("save file");
    let matrix = save.supports(&hashes).expect("support matrix");
    let target = hashes.iter().copied().min().expect("support pair");
    let offset = matrix.entries[&target].offset;
    save.container_mut().payload[offset + 8..offset + 12]
        .copy_from_slice(&0xCAFE_BEEFu32.to_le_bytes());
    save.save_atomic(&save_path, 3).expect("save fixture");

    let mut state = AppState::new_in(app_dir);
    assert!(state.load_folder(workspace_dir));
    let flags_before: Vec<_> = state
        .save_file
        .as_ref()
        .expect("save")
        .flags()
        .maps
        .into_iter()
        .map(|map| {
            map.flags
                .into_iter()
                .map(|flag| (map.map_index, flag.hash, flag.value, flag.is_wide))
                .collect::<Vec<_>>()
        })
        .collect();
    state
        .set_support_points(target, 1234)
        .expect("typed support-point intent");
    let after = state.save_file.as_ref().expect("save");
    let entry = after.supports(&hashes).expect("support matrix").entries[&target];
    assert_eq!(entry.points, 1234);
    assert_eq!(entry.extra, 0xCAFE_BEEF);
    let flags_after: Vec<_> = after
        .flags()
        .maps
        .into_iter()
        .map(|map| {
            map.flags
                .into_iter()
                .map(|flag| (map.map_index, flag.hash, flag.value, flag.is_wide))
                .collect::<Vec<_>>()
        })
        .collect();
    assert_eq!(
        flags_after, flags_before,
        "a points edit must not unlock or rewrite a conversation flag"
    );
}

#[test]
fn narrow_flag_boolean_semantics_keep_delete_separate() {
    let key = FlagOccurrenceKey {
        hash: 0xABCD_0101,
        map_index: 0,
        entry_index: 0,
        occurrence: 0,
    };
    let unknown = project_flag(key, false, 1, FlagWriteCapabilities::READ_ONLY);
    assert_eq!(unknown.semantics, FlagSemantics::Unknown { raw: 1 });
    assert_eq!(unknown.gates, FlagWriteGates::NONE);

    let on = project_flag(
        key,
        false,
        1,
        FlagWriteCapabilities {
            observed_revision: 3,
            set_true: FlagDirectionCapability::Unavailable,
            set_false: FlagDirectionCapability::Verified { revision: 3 },
            delete: FlagDirectionCapability::Unavailable,
        },
    );
    assert_eq!(on.semantics, FlagSemantics::VerifiedBoolean { on: true });
    assert!(on.gates.set_false);
    assert!(!on.gates.delete, "set false is not deletion");

    let off = project_flag(
        key,
        false,
        0,
        FlagWriteCapabilities {
            observed_revision: 3,
            set_true: FlagDirectionCapability::Verified { revision: 3 },
            set_false: FlagDirectionCapability::Unavailable,
            delete: FlagDirectionCapability::Unavailable,
        },
    );
    assert_eq!(off.semantics, FlagSemantics::VerifiedBoolean { on: false });
    assert!(off.gates.set_true);
    assert!(!off.gates.set_false);
    assert!(!off.gates.delete);
}

#[test]
fn support_flag_membership_does_not_create_boolean_or_set_off_capability() {
    // With no editable document open, the application reports read-only scope.
    let read_only_state = AppState::new();
    assert_eq!(
        application_flag_write_capabilities(&read_only_state),
        FlagWriteCapabilities::READ_ONLY
    );
    let key = FlagOccurrenceKey {
        hash: 0x8244_B3EA,
        map_index: 0,
        entry_index: 0,
        occurrence: 0,
    };
    let unavailable = project_flag(key, false, 1, FlagWriteCapabilities::READ_ONLY);
    assert_eq!(unavailable.semantics, FlagSemantics::Unknown { raw: 1 });
    assert!(!unavailable.gates.set_false);
    assert!(!unavailable.gates.delete);

    let set_on_only = project_flag(key, false, 1, FlagWriteCapabilities::set_true_only(4));
    assert_eq!(
        set_on_only.semantics,
        FlagSemantics::VerifiedBoolean { on: true }
    );
    assert!(!set_on_only.gates.set_false);
    assert!(!set_on_only.gates.delete);
}

#[test]
fn numeric_flags_keep_exact_values_and_have_no_toggle_or_delete() {
    for (value, is_wide) in [(-2, false), (255, false), (1, true)] {
        let flag = project_flag(
            FlagOccurrenceKey {
                hash: u32::MAX,
                map_index: 0,
                entry_index: 0,
                occurrence: 0,
            },
            is_wide,
            value,
            FlagWriteCapabilities::READ_ONLY,
        );
        assert_eq!(flag.semantics, FlagSemantics::Numeric);
        assert_eq!(flag.value, value);
        assert_eq!(flag.gates, FlagWriteGates::NONE);
    }
}

#[test]
fn duplicate_flag_hash_order_uses_map_entry_and_occurrence_as_tie_breaks() {
    let first = project_flag(
        FlagOccurrenceKey {
            hash: 7,
            map_index: 0,
            entry_index: 1,
            occurrence: 0,
        },
        false,
        0,
        FlagWriteCapabilities::READ_ONLY,
    );
    let second = project_flag(
        FlagOccurrenceKey {
            hash: 7,
            map_index: 0,
            entry_index: 2,
            occurrence: 0,
        },
        false,
        0,
        FlagWriteCapabilities::READ_ONLY,
    );
    let third = project_flag(
        FlagOccurrenceKey {
            hash: 7,
            map_index: 1,
            entry_index: 0,
            occurrence: 0,
        },
        false,
        1,
        FlagWriteCapabilities::READ_ONLY,
    );
    let mut flags = [third, second, first];
    flags.sort_by(|left, right| compare_flags(left, right, FlagSort::Hash));
    assert_eq!(
        flags
            .iter()
            .map(|flag| (flag.key.map_index, flag.key.entry_index))
            .collect::<Vec<_>>(),
        vec![(0, 1), (0, 2), (1, 0)]
    );
}

#[test]
fn unknown_flag_identity_remains_searchable_and_targets_are_stable() {
    assert!(matches_query(
        "abcd0101",
        "Flag 0xABCD0101",
        "",
        0xABCD_0101
    ));
    assert!(matches_query(
        "mystery",
        "Flag 0xABCD0101",
        "mystery_flag",
        0xABCD_0101
    ));
    assert!(!matches_query(
        "other",
        "Flag 0xABCD0101",
        "mystery_flag",
        0xABCD_0101
    ));

    let left = project_flag(
        FlagOccurrenceKey {
            hash: 9,
            map_index: 2,
            entry_index: 1,
            occurrence: 0,
        },
        false,
        1,
        FlagWriteCapabilities::READ_ONLY,
    );
    let right = project_flag(
        FlagOccurrenceKey {
            hash: 9,
            map_index: 2,
            entry_index: 1,
            occurrence: 1,
        },
        false,
        1,
        FlagWriteCapabilities::READ_ONLY,
    );
    assert_ne!(left.key, right.key);
}

#[test]
fn support_rank_unknown_metadata_is_not_treated_as_supported() {
    let unknown = project_conversation(
        SupportRank::C,
        Some("?"),
        Some(1),
        &[support_fact(0, 0, 0, 1, 0)],
        ConversationWriteCapabilities::READ_ONLY,
    );
    assert_eq!(unknown.support, StageSupport::Unknown);
    assert_eq!(unknown.set_true, WriteEligibility::Unsupported);
}
