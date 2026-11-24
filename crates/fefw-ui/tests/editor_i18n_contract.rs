//! Contract tests for the WP00 i18n adapters that fill shared UI labels.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use fefw_ui::app::EditorTextContext;
use fefw_ui::i18n::{EditorLabels, UiI18n};
use fefw_ui::ui::{
    ActionError, ActionErrorKind, ActionRequestId, CatalogEmptyState, CatalogPickerLabels,
    ReadOnlyReason, ReadOnlyState, StaleAction, StaleReason,
};

fn locales_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("locales")
}

fn adapter(code: &str) -> EditorLabels {
    let i18n = Arc::new(UiI18n::from_dir(locales_dir()).expect("workspace locales should load"));
    assert!(i18n.set_locale(code), "{code} should be registered");
    EditorLabels::new(&i18n)
}

fn picker_labels(adapter: &EditorLabels) -> CatalogPickerLabels {
    adapter.catalog_picker()
}

#[test]
fn section_locales_distinguish_all_six_unit_sections() {
    let expected = [
        (
            "en-US",
            "Overview & Growth",
            "Masteries",
            "Combat Arts",
            "Passive Skills",
            "Carried Items",
            "Advanced",
        ),
        (
            "zh-CN",
            "概览与成长",
            "熟练度",
            "战技",
            "特技",
            "携带物品",
            "高级资料",
        ),
        (
            "ja-JP",
            "概要と成長",
            "熟練度",
            "戦技",
            "パッシブスキル",
            "所持品",
            "詳細資料",
        ),
    ];
    for (code, overview_growth, masteries, arts, traits, carried, advanced) in expected {
        let i18n =
            Arc::new(UiI18n::from_dir(locales_dir()).expect("workspace locales should load"));
        assert!(i18n.set_locale(code), "{code} should be registered");
        let labels = [
            i18n.t("units.section_overview_growth").to_string(),
            i18n.t("units.section_masteries").to_string(),
            i18n.t("units.section_arts").to_string(),
            i18n.t("units.section_traits").to_string(),
            i18n.t("units.section_carried").to_string(),
            i18n.t("units.section_advanced").to_string(),
        ];
        assert_eq!(
            labels,
            [overview_growth, masteries, arts, traits, carried, advanced],
            "{code}"
        );
        assert_ne!(
            labels[2], labels[3],
            "{code} must distinguish arts from traits"
        );
        assert_ne!(
            labels[0], labels[5],
            "{code} must distinguish overview growth from advanced"
        );
    }
}

#[test]
fn composition_root_context_consumes_registered_catalog_copy() {
    let i18n = Arc::new(UiI18n::from_dir(locales_dir()).expect("workspace locales should load"));
    assert!(i18n.set_locale("zh-CN"));
    let context = EditorTextContext::new(&i18n);

    assert_eq!(context.catalog_picker_labels().title, "从目录中选择");
    assert_eq!(
        context.catalog_empty_text(CatalogEmptyState::Directory),
        "此目录不包含任何条目"
    );
    assert_eq!(
        context.catalog_empty_text(CatalogEmptyState::NoMatches),
        "没有条目匹配此搜索"
    );

    let labels = context.catalog_picker_labels();
    assert_eq!(labels.empty_directory, "此目录不包含任何条目");
    assert_eq!(labels.empty_no_matches, "没有条目匹配此搜索");
    let localizer = context.catalog_picker_localizer();
    assert_eq!(
        localizer("editor.picker.empty_directory"),
        Some("此目录不包含任何条目".to_owned())
    );
}

#[test]
fn editor_picker_labels_are_distinct_and_locale_specific() {
    let english = picker_labels(&adapter("en-US"));
    let chinese = picker_labels(&adapter("zh-CN"));
    let japanese = picker_labels(&adapter("ja-JP"));

    assert_eq!(english.title, "Choose from catalog");
    assert_eq!(chinese.title, "从目录中选择");
    assert_eq!(japanese.title, "カタログから選択");
    assert_eq!(english.choose, "Apply");
    assert_eq!(chinese.choose, "应用");
    assert_eq!(japanese.choose, "適用");
    assert_eq!(english.cancel, "Cancel");
    assert_eq!(chinese.cancel, "取消");
    assert_eq!(japanese.cancel, "キャンセル");

    assert_eq!(english.empty, "No catalog entries match this search");
    assert_eq!(chinese.empty, "没有条目匹配此搜索");
    assert_eq!(japanese.empty, "この検索に一致する項目はありません");
}

#[test]
fn directory_and_no_matches_are_distinct_in_every_locale() {
    for (code, directory, no_matches) in [
        (
            "en-US",
            "This catalog contains no entries",
            "No catalog entries match this search",
        ),
        ("zh-CN", "此目录不包含任何条目", "没有条目匹配此搜索"),
        (
            "ja-JP",
            "このカタログには項目がありません",
            "この検索に一致する項目はありません",
        ),
    ] {
        let adapter = adapter(code);
        assert_eq!(
            adapter.empty_state_text(CatalogEmptyState::Directory),
            directory,
            "{code} directory copy"
        );
        assert_eq!(
            adapter.empty_state_text(CatalogEmptyState::NoMatches),
            no_matches,
            "{code} no-matches copy"
        );
        assert_ne!(
            directory, no_matches,
            "{code} must distinguish empty states"
        );
    }
}

#[test]
fn registered_reason_keys_resolve_specific_text() {
    let chinese = adapter("zh-CN");
    let japanese = adapter("ja-JP");

    assert_eq!(
        chinese.text("editor.picker.query.unavailable"),
        "目录不可用"
    );
    assert_eq!(
        japanese.text("editor.picker.query.unavailable"),
        "カタログを利用できません"
    );
    assert_eq!(
        chinese.text("editor.not.registered"),
        "editor.not.registered"
    );
}

#[test]
fn readonly_and_action_labels_are_locale_specific() {
    let chinese = adapter("zh-CN");
    let japanese = adapter("ja-JP");
    let state = ReadOnlyState::ReadOnly {
        reason: ReadOnlyReason::Protected {
            subject: "角色 7".to_owned(),
        },
    };

    assert_eq!(chinese.readonly_state(&state).read_only, "只读");
    assert_eq!(japanese.readonly_state(&state).read_only, "読み取り専用");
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
    assert_eq!(chinese.action_error(&error).stale, "需要刷新");
    assert_eq!(japanese.action_error(&error).stale, "更新が必要");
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
