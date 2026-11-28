//! Contract tests for the i18n adapters that fill shared UI labels.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use fefw_ui::i18n::{EditorLabels, UiI18n};
use fefw_ui::ui::{ActionError, ActionErrorKind, ActionRequestId, StaleAction, StaleReason};

fn locales_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("locales")
}

fn adapter(code: &str) -> EditorLabels {
    let i18n = Arc::new(UiI18n::from_dir(locales_dir()).expect("workspace locales should load"));
    assert!(i18n.set_locale(code), "{code} should be registered");
    EditorLabels::new(&i18n)
}

#[test]
fn section_locales_name_current_unit_editing_sections() {
    let expected = [
        ("en-US", ["Profile & Stats", "Inventory", "Skills"]),
        ("zh-CN", ["档案与属性", "背包", "技能"]),
        ("ja-JP", ["基本情報・能力", "所持品", "スキル"]),
    ];
    for (code, expected_labels) in expected {
        let i18n =
            Arc::new(UiI18n::from_dir(locales_dir()).expect("workspace locales should load"));
        assert!(i18n.set_locale(code), "{code} should be registered");
        let labels = fefw_ui::views::units::unit_growth::UnitSection::ALL
            .map(|section| i18n.t(section.locale_key()).to_string());
        assert_eq!(labels, expected_labels, "{code}");
    }
}

#[test]
fn readonly_and_action_labels_are_locale_specific() {
    let chinese = adapter("zh-CN");
    let japanese = adapter("ja-JP");
    assert_eq!(chinese.readonly_labels().read_only, "只读");
    assert_eq!(japanese.readonly_labels().read_only, "読み取り専用");
    assert_eq!(chinese.protected_reason("角色 7"), "角色 7 受保护");
    assert_eq!(
        japanese.protected_reason("キャラクター 7"),
        "キャラクター 7 は保護されています"
    );

    let error = ActionError::Stale(StaleAction {
        reason: StaleReason::TargetGone,
        request_id: ActionRequestId::new(4),
        expected_revision: Some(8),
        actual_revision: None,
    });
    assert_eq!(error.kind(), ActionErrorKind::Stale);
    assert_eq!(chinese.action_error_labels().stale, "需要刷新");
    assert_eq!(japanese.action_error_labels().stale, "更新が必要");
}

#[test]
fn editor_keys_keep_placeholders_in_every_locale() {
    for code in ["en-US", "zh-CN", "ja-JP"] {
        let adapter = adapter(code);
        let with_subject = adapter.text("editor.readonly.reason.protected");
        let with_format = adapter.text("editor.readonly.reason.unsupported_format");
        assert!(with_subject.contains("{subject}"), "{code} lost subject");
        assert!(with_format.contains("{format}"), "{code} lost format");
        assert!(
            adapter.protected_reason("Unit").contains("Unit"),
            "{code} failed to format subject"
        );
    }
}

#[test]
fn missing_catalog_entities_use_interface_language_and_preserve_known_names() {
    let directory = tempfile::tempdir().expect("isolated app directory");
    let mut state = fefw_ui::state::AppState::new_in(directory.path().to_path_buf());
    for (language, labels, numbered_unit) in [
        (
            "en-US",
            [
                "Unknown character",
                "Unknown class",
                "Unknown item",
                "Unknown skill",
            ],
            "Unit #3",
        ),
        (
            "zh-CN",
            ["未知角色", "未知兵种", "未知道具", "未知技能"],
            "角色 #3",
        ),
        (
            "ja-JP",
            [
                "不明なキャラクター",
                "不明な兵種",
                "不明なアイテム",
                "不明なスキル",
            ],
            "ユニット #3",
        ),
    ] {
        state.set_app_language(language).expect("switch language");
        let missing = u32::MAX;
        let catalog = &state.catalog;
        assert!(catalog.unit_info(missing).is_none());
        assert!(catalog.job_info(missing).is_none());
        assert!(catalog.item_info(missing).is_none());
        assert!(catalog.skill_info(missing).is_none());
        let known_item = catalog.item_info(0xCAC4_F645).expect("Iron Sword entry");
        assert_eq!(state.item_name(known_item.hash), known_item.name);

        assert_eq!(
            [
                state.unit_name(missing, None),
                state.job_name(missing),
                state.item_name(missing),
                state.skill_name(missing),
            ],
            labels,
            "{language} must localize missing names without exposing internal identities"
        );
        assert_eq!(state.unit_name(missing, Some(2)), numbered_unit);
        assert_eq!(
            state.support_char_name("UnmappedCanonicalCharacter"),
            labels[0]
        );
        for raw in [
            "JID_無職",
            "SID_剣術ＬＶ１",
            "MID_LGV_TEST",
            "PID_MISSING",
            "Item 0xFFFFFFFF",
        ] {
            let (display, _) = state.flag_display_info(missing);
            assert_eq!(
                state.flag_display_name(raw, raw),
                display,
                "raw catalog identity must stay hidden in {language}"
            );
        }
    }
}
