//! Contract tests for the first units slice.
//!
//! This integration test includes the WP05-owned source file directly so the assertions exercise
//! the delivered implementation. The tests use stable record identities and shared capability
//! presentation instead of a writer.

// The included module uses `crate::app`, `crate::state`, `crate::theme` and `crate::ui`.
// Re-export them at this integration test's crate root so the source can compile verbatim here.
pub use fefw_ui::{app, state, theme, ui};

#[allow(dead_code)]
#[path = "../src/views/units/unit_growth.rs"]
mod unit_growth_contract;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use fefw_core::app::workspace::{
    ActionCapability, FileId, NumericField, OpaqueRecordId, UnitRecordView, UnitStat, UnitStatsView,
};
use fefw_core::domain::convoy_topology::{
    CapabilityAccess, CapabilityReason, EditAction, EvidenceLevel,
};
use fefw_ui::i18n::UiI18n;
use fefw_ui::ui::{ReadOnlyState, readonly_state_detail};
use unit_growth_contract::{
    UnitBatchOutcome, UnitBatchPreview, UnitRosterRow, UnitSection, UnitSelection,
    capability_state, draft_key, duplicate_pid_counts, filtered_roster_rows, section_tab,
    unit_evidence_state, unit_readonly_copy,
};

fn locales_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("locales")
}

fn localized_read_only_copy(
    locale: &str,
    read_only: &ReadOnlyState,
) -> unit_growth_contract::UnitReadOnlyCopy {
    let app = localized_app(locale);
    unit_readonly_copy(&app, read_only)
}

fn localized_app(locale: &str) -> state::AppState {
    let i18n = Arc::new(UiI18n::from_dir(locales_dir()).expect("workspace locales should load"));
    assert!(i18n.set_locale(locale), "{locale} should be registered");
    let mut app = state::AppState::new();
    app.i18n = i18n;
    app
}

fn record_view(record_id: OpaqueRecordId, person_id: u32) -> UnitRecordView {
    UnitRecordView {
        record_id,
        person_id,
        active_class: 0,
        flags: 0,
        progress: [0; 9],
        stats: UnitStatsView {
            hp_gained: 0,
            strength: 0,
            magic: 0,
            dexterity: 0,
            speed: 0,
            luck: 0,
            defense: 0,
            resistance: 0,
            charm: 0,
        },
        level: 1,
        exp: 0,
        hp: 20,
        max_hp: 20,
        masteries: Vec::new(),
        classes: Vec::new(),
        carried_items: Vec::new(),
        carried_add_target: None,
        skill_lists: Vec::new(),
        write_capability: ActionCapability::new(
            EditAction::Read,
            CapabilityAccess::Readable,
            CapabilityReason::Readable,
            EvidenceLevel::Unknown,
        ),
    }
}

fn row(record_id: u64, person_id: u32, ordinal: usize, name: &str) -> UnitRosterRow {
    UnitRosterRow {
        record_id: OpaqueRecordId(record_id),
        person_id,
        ordinal,
        name: name.to_owned(),
        class_name: "Class".to_owned(),
        level: 1,
        hp: 20,
        max_hp: 20,
    }
}

#[test]
fn local_navigation_keeps_all_six_sections_in_order() {
    assert_eq!(
        UnitSection::ALL.map(UnitSection::id),
        [
            "overview_growth",
            "masteries",
            "arts",
            "traits",
            "carried",
            "advanced"
        ]
    );
    assert_eq!(
        UnitSection::OverviewGrowth.step(false),
        UnitSection::Advanced
    );
    assert_eq!(
        UnitSection::Advanced.step(true),
        UnitSection::OverviewGrowth
    );
}

#[test]
fn local_navigation_uses_distinct_keys_and_tab_semantics() {
    let keys = UnitSection::ALL.map(UnitSection::locale_key);
    assert_eq!(
        keys,
        [
            "units.section_overview_growth",
            "units.section_masteries",
            "units.section_arts",
            "units.section_traits",
            "units.section_carried",
            "units.section_advanced",
        ]
    );
    assert_ne!(
        UnitSection::Arts.locale_key(),
        UnitSection::Traits.locale_key()
    );
    assert_ne!(
        UnitSection::OverviewGrowth.locale_key(),
        UnitSection::Advanced.locale_key()
    );

    for section in UnitSection::ALL {
        let tab = section_tab(UnitSection::Arts, section);
        assert_eq!(tab.role, nsh_core::AccessibilityRole::Tab);
        assert_eq!(tab.selected, section == UnitSection::Arts);
    }
}

#[test]
fn merged_overview_and_advanced_keep_explicit_destinations() {
    assert_eq!(UnitSection::default(), UnitSection::OverviewGrowth);
    assert_ne!(UnitSection::OverviewGrowth, UnitSection::Advanced);
}

#[test]
fn roster_filter_keeps_stable_identity_and_distinguishes_duplicate_pid() {
    let rows = vec![
        row(11, 0x1234, 0, "Aster"),
        row(12, 0x1234, 1, "Aster (copy)"),
        row(13, 0x5678, 2, "Briar"),
    ];
    let duplicates: BTreeMap<u32, usize> = duplicate_pid_counts(&rows);
    assert_eq!(duplicates.get(&0x1234), Some(&2));

    let filtered = filtered_roster_rows(rows, "0x1234", false);
    assert_eq!(
        filtered.iter().map(|row| row.record_id).collect::<Vec<_>>(),
        [OpaqueRecordId(11), OpaqueRecordId(12)]
    );
}

#[test]
fn selection_resolves_after_projection_order_changes() {
    let records = [
        record_view(OpaqueRecordId(2), 2),
        record_view(OpaqueRecordId(1), 1),
    ];
    let selection = UnitSelection::new(FileId(7), OpaqueRecordId(1), 0);
    assert_eq!(selection.resolve_index(&records), Some(1));
}

#[test]
fn batch_preview_and_partial_result_keep_retry_subset() {
    let preview = UnitBatchPreview::level(
        vec![
            UnitSelection::new(FileId(1), OpaqueRecordId(10), 0),
            UnitSelection::new(FileId(1), OpaqueRecordId(11), 1),
        ],
        42,
    );
    assert_eq!(
        preview.record_ids().collect::<Vec<_>>(),
        [OpaqueRecordId(10), OpaqueRecordId(11)]
    );
    let outcome = UnitBatchOutcome {
        applied: vec![OpaqueRecordId(10)],
        failed: vec![(OpaqueRecordId(11), "stale target".to_owned())],
    };
    assert_eq!(outcome.retry_ids(), vec![OpaqueRecordId(11)]);
}

#[test]
fn numeric_targets_and_missing_capability_are_typed() {
    let target = unit_growth_contract::UnitNumericTarget::new(
        FileId(4),
        OpaqueRecordId(9),
        NumericField::UnitStat(UnitStat::Strength),
    );
    assert_eq!(target.record_id, OpaqueRecordId(9));
    assert_ne!(
        draft_key(FileId(4), OpaqueRecordId(9), "level"),
        draft_key(FileId(4), OpaqueRecordId(10), "level")
    );
    assert!(capability_state(None, "gained growth").is_blocked());
}

#[test]
fn unit_evidence_copy_uses_the_active_locale() {
    let chinese_app = localized_app("zh-CN");
    let read_only = unit_evidence_state(&chinese_app, "stats.hp");
    let chinese = localized_read_only_copy("zh-CN", &read_only);
    assert_eq!(chinese.labels.evidence_required, "需要证据");
    let chinese_detail = readonly_state_detail(&read_only, Some(&*chinese.localizer));
    assert!(chinese_detail.contains("生命值"));
    assert!(!chinese_detail.contains("{subject}"));
    assert!(!chinese_detail.contains("current HP"));
    assert_ne!(
        chinese_detail, "Read-back evidence is required for current HP",
        "the units row must not fall back to the English default"
    );

    let japanese_app = localized_app("ja-JP");
    let japanese_read_only = unit_evidence_state(&japanese_app, "stats.hp");
    let japanese = unit_readonly_copy(&japanese_app, &japanese_read_only);
    assert_eq!(japanese.labels.evidence_required, "証拠が必要");
    let japanese_detail = readonly_state_detail(&japanese_read_only, Some(&*japanese.localizer));
    assert!(japanese_detail.contains("HP"));
    assert!(!japanese_detail.contains("{subject}"));
    assert!(!japanese_detail.contains("current HP"));
    assert_ne!(
        japanese_detail, "Read-back evidence is required for current HP",
        "the units row must not fall back to the English default"
    );

    let chinese_growth_app = localized_app("zh-CN");
    let growth = unit_evidence_state(&chinese_growth_app, "units.stats_title");
    let growth_copy = unit_readonly_copy(&chinese_growth_app, &growth);
    let growth_detail = readonly_state_detail(&growth, Some(&*growth_copy.localizer));
    assert!(growth_detail.contains("9 维成长属性"));
    assert!(!growth_detail.contains("gained growth"));
}
