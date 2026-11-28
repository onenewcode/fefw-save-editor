use std::fs;

mod support;

use fefw_core::domain::SaveFile;
use fefw_ui::application::workspace::{NumericField, UnitStat};
use fefw_ui::state::AppState;
use tempfile::tempdir;

#[test]
fn typed_numeric_batch_publishes_once_and_persists_values() {
    let temp = tempdir().expect("temporary directory");
    let app_dir = temp.path().join("app");
    let workspace_dir = temp.path().join("workspace");
    fs::create_dir_all(&app_dir).expect("application directory");
    fs::create_dir_all(&workspace_dir).expect("workspace directory");
    fs::write(workspace_dir.join("Auto"), support::synthetic_save_bytes()).expect("synthetic save");

    let mut state = AppState::new_in(app_dir.clone());
    state
        .load_folder(workspace_dir.clone())
        .expect("load workspace");
    let file_id = state.current_file_id.expect("active save document");
    let initial_revision = state
        .workspace()
        .expect("workspace session")
        .session_revision();

    let outcome = state
        .apply_numeric_edits(&[
            (NumericField::Gold, 9_999_999),
            (NumericField::Renown, 999_999),
            (NumericField::Karma, 999_999),
            (NumericField::Difficulty, 2),
            (NumericField::Mode, 1),
            (NumericField::Playthrough, 7),
            (NumericField::ConvoyQuantity(0), 42),
            (NumericField::ConvoyQuantity(1), 99),
        ])
        .expect("typed numeric publication");

    assert_eq!(outcome.changed_files, vec![file_id]);
    assert_eq!(
        state
            .workspace()
            .expect("workspace session")
            .session_revision(),
        initial_revision + 1
    );
    assert!(state.is_dirty());

    let save = state.active_save().expect("active domain save");
    let economy = save.economy().expect("economy").expect("economy block");
    assert_eq!(
        (economy.gold, economy.renown, economy.karma_shards),
        (9_999_999, 999_999, 999_999)
    );
    let settings = save.settings().expect("settings block");
    assert_eq!(
        (settings.difficulty, settings.mode, settings.playthrough),
        (2, 1, 7)
    );
    let convoy = save.convoy().expect("convoy").expect("convoy block");
    assert_eq!(
        (
            convoy.slots[0].qty,
            convoy.slots[0].item.as_ref().expect("first convoy item").id,
            convoy.slots[1].qty,
            convoy.slots[1]
                .item
                .as_ref()
                .expect("second convoy item")
                .id,
        ),
        (42, 0x5001, 99, 0x5002)
    );

    let pending = state
        .workspace()
        .expect("workspace session")
        .compute_pending_changes();
    for field_key in [
        "economy.gold",
        "economy.renown",
        "economy.karma",
        "settings.difficulty",
        "settings.mode",
        "settings.playthrough",
        "convoy.slot.0.qty",
        "convoy.slot.1.qty",
    ] {
        assert!(
            pending
                .diffs
                .iter()
                .any(|difference| difference.field_id.as_str() == field_key),
            "missing pending field {field_key}"
        );
    }

    let save_outcome = state.save_all().expect("save workspace");
    assert!(
        save_outcome.is_some(),
        "a pending change prepares a save job"
    );
    assert!(!state.is_dirty());

    let saved = SaveFile::from_bytes(
        fs::read(workspace_dir.join("Auto")).expect("saved bytes"),
        None,
    )
    .expect("saved container");
    let saved_economy = saved.economy().expect("economy").expect("economy block");
    assert_eq!(saved_economy.gold, 9_999_999);
    let saved_settings = saved.settings().expect("settings block");
    assert_eq!(
        (
            saved_settings.difficulty,
            saved_settings.mode,
            saved_settings.playthrough
        ),
        (2, 1, 7)
    );
    let saved_convoy = saved.convoy().expect("convoy").expect("convoy block");
    assert_eq!(
        (saved_convoy.slots[0].qty, saved_convoy.slots[1].qty),
        (42, 99)
    );

    let first_record = state.unit_record_id(0).expect("first stable unit record");
    let before_unit_revision = state
        .workspace()
        .expect("workspace session")
        .session_revision();
    let unit_outcome = state
        .apply_record_numeric_edits(
            first_record,
            &[
                (NumericField::UnitLevel, 12),
                (NumericField::UnitExp, 87),
                (NumericField::UnitHpCurrent, 7),
                (NumericField::UnitStat(UnitStat::HpGained), 1),
                (NumericField::UnitStat(UnitStat::Strength), 2),
                (NumericField::UnitStat(UnitStat::Magic), 3),
                (NumericField::UnitStat(UnitStat::Dexterity), 4),
                (NumericField::UnitStat(UnitStat::Speed), 5),
                (NumericField::UnitStat(UnitStat::Luck), 6),
                (NumericField::UnitStat(UnitStat::Defense), 7),
                (NumericField::UnitStat(UnitStat::Resistance), 8),
                (NumericField::UnitStat(UnitStat::Charm), 9),
                (NumericField::UnitMastery(0), 2240),
                (NumericField::UnitMastery(1), 2560),
            ],
        )
        .expect("unit numeric publication");
    assert_eq!(unit_outcome.changed_files, vec![file_id]);
    assert_eq!(
        state
            .workspace()
            .expect("workspace session")
            .session_revision(),
        before_unit_revision + 1
    );
    assert!(state.is_dirty());

    let first = state
        .active_save()
        .expect("active save")
        .unit_at(0)
        .expect("first unit");
    assert_eq!((first.level, first.exp), (12, 87));
    assert_eq!(first.hp, 7);
    assert_eq!(first.stats.to_array(), [1, 2, 3, 4, 5, 6, 7, 8, 9]);
    assert_eq!(
        first
            .masteries
            .iter()
            .map(|mastery| mastery.exp)
            .collect::<Vec<_>>(),
        vec![2240, 2560]
    );
    let second = state
        .active_save()
        .expect("active save")
        .unit_at(1)
        .expect("second unit");
    assert_eq!((second.level, second.exp), (1, 0));
    assert_eq!(second.hp, 20);
    assert_eq!(
        second
            .masteries
            .iter()
            .map(|mastery| mastery.exp)
            .collect::<Vec<_>>(),
        vec![400, 800]
    );

    let unit_save = state.save_all().expect("save unit edits");
    assert!(unit_save.is_some(), "a pending change prepares a save job");
    assert!(!state.is_dirty());
    let saved_units = SaveFile::from_bytes(
        fs::read(workspace_dir.join("Auto")).expect("saved unit bytes"),
        None,
    )
    .expect("saved unit container")
    .units()
    .expect("saved units");
    assert_eq!((saved_units[0].level, saved_units[0].exp), (12, 87));
    assert_eq!(saved_units[0].hp, 7);
    assert_eq!(saved_units[0].stats.to_array(), [1, 2, 3, 4, 5, 6, 7, 8, 9]);
    assert_eq!(
        saved_units[0]
            .masteries
            .iter()
            .map(|mastery| mastery.exp)
            .collect::<Vec<_>>(),
        vec![2240, 2560]
    );
}

#[test]
fn support_points_publish_pending_difference_and_refresh_projection() {
    let temp = tempdir().expect("temporary directory");
    let app_dir = temp.path().join("app");
    let workspace_dir = temp.path().join("workspace");
    fs::create_dir_all(&app_dir).expect("application directory");
    fs::create_dir_all(&workspace_dir).expect("workspace directory");
    fs::write(workspace_dir.join("Auto"), support::synthetic_save_bytes()).expect("synthetic save");

    let mut state = AppState::new_in(app_dir.clone());
    state
        .load_folder(workspace_dir.clone())
        .expect("load workspace");
    let hashes = state.catalog.support_point_hashes().clone();
    let target = hashes.iter().copied().min().expect("support pair");
    assert_eq!(
        state
            .active_save()
            .expect("save")
            .supports(&hashes)
            .expect("matrix")
            .entries[&target]
            .points,
        0
    );
    state
        .set_support_points(target, 1234)
        .expect("support intent");
    assert_eq!(
        state
            .active_save()
            .expect("save")
            .supports(&hashes)
            .expect("matrix")
            .entries[&target]
            .points,
        1234
    );
    let pending = state
        .workspace()
        .expect("session")
        .compute_pending_changes();
    assert!(
        pending
            .diffs
            .iter()
            .any(|diff| diff.field_id.as_str() == format!("support.{target:08X}"))
    );
    assert!(state.is_dirty());

    let original = state
        .active_save()
        .expect("save")
        .supports(&hashes)
        .expect("matrix");
    let second = *original
        .entries
        .keys()
        .filter(|&&hash| hash != target)
        .min()
        .expect("second pair");
    let revision = state.workspace().expect("session").session_revision();
    let payload = state
        .active_save()
        .expect("save")
        .container()
        .payload
        .clone();
    assert!(
        !hashes.contains(&u32::MAX),
        "the missing pair must be unknown"
    );
    assert!(
        state
            .set_support_points_batch(&[(target, 2000), (u32::MAX, 900)])
            .is_err()
    );
    assert_eq!(
        state.active_save().expect("save").container().payload,
        payload
    );
    assert_eq!(
        state.workspace().expect("session").session_revision(),
        revision
    );

    state
        .set_support_points_batch(&[(target, u32::MAX), (second, 1600)])
        .expect("support batch");
    assert_eq!(
        state.workspace().expect("session").session_revision(),
        revision + 1
    );
    let matrix = state
        .active_save()
        .expect("save")
        .supports(&hashes)
        .expect("matrix");
    assert_eq!(matrix.entries[&target].points, 3200);
    assert_eq!(matrix.entries[&second].points, 1600);
    for (hash, entry) in &original.entries {
        assert_eq!(matrix.entries[hash].extra, entry.extra);
        if *hash != target && *hash != second {
            assert_eq!(matrix.entries[hash].points, entry.points);
        }
    }
    state
        .set_support_points_batch(&[(target, 3200), (second, 1600)])
        .expect("unchanged support batch");
    assert_eq!(
        state.workspace().expect("session").session_revision(),
        revision + 1
    );
}
