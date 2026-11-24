//! Rendered contracts for WP03's shared catalog picker.
//!
//! These tests mount a small Rust NSH component headlessly. They verify that keyboard state
//! changes repaint the real result region and that a caller-owned translator reaches rendered
//! text; model-only assertions cannot catch a stale `dynamic` dependency.

use std::rc::Rc;
use std::time::Duration;

use fefw_ui::i18n::UiI18n;
use fefw_ui::ui::{
    ActionError, CandidateAvailability, CatalogCandidate, CatalogEmptyState, CatalogPickerLabels,
    CatalogPickerModel, CatalogPickerProps, CatalogQueryError, CatalogSearchResult,
    CatalogSnapshotId, PickerRequest, PickerRequestId, PickerTriggerId, ReadOnlyReason,
    ReadOnlyState, ValidationAction, ValidationReason, action_error_detail, catalog_picker,
    picker_empty_text, picker_empty_text_with_labels, picker_error_text, picker_row_role,
    picker_row_text, picker_unknown_text, readonly_state_detail, readonly_state_title,
    ui_action_error_with_localizer, ui_readonly_state_with_localizer,
};
use nsh_core::AccessibilityCurrent;
use nsh_core::prelude::*;
use nsh_engine::{EngineConfig, Root};
use nsh_testing::Headless;

type TestLocalizer = Rc<dyn Fn(&str) -> Option<String>>;

mod picker_harness_component {
    use super::*;

    #[derive(Debug, Clone, PartialEq, Props)]
    pub struct PickerHarnessProps {
        pub empty: bool,
        pub empty_override: bool,
    }

    #[component]
    pub fn PickerContractHarness(
        props: PickerHarnessProps,
        _cx: Scope<NoEvent>,
    ) -> impl IntoElement {
        let model = signal(CatalogPickerModel::open(
            PickerRequest::new(
                PickerRequestId::new(1),
                "session".to_owned(),
                7_u32,
                CatalogSnapshotId::new(11),
            ),
            PickerTriggerId::new(2),
        ));
        if props.empty {
            let query = model.get().begin_query("missing");
            let mut picker = model.get();
            picker.apply_search_result(
                &query,
                Ok(CatalogSearchResult {
                    snapshot: CatalogSnapshotId::new(11),
                    candidates: Vec::new(),
                    directory_size: 4,
                    total_matches: 0,
                }),
            );
            model.set(picker);
        } else {
            let query = model.get().begin_query("");
            let mut picker = model.get();
            picker.apply_search_result(
                &query,
                Ok(CatalogSearchResult {
                    snapshot: CatalogSnapshotId::new(11),
                    candidates: vec![
                        CatalogCandidate::new(
                            101_u32,
                            "alpha",
                            "Alpha",
                            CandidateAvailability::Available,
                        ),
                        CatalogCandidate::new(
                            102_u32,
                            "beta",
                            "Beta",
                            CandidateAvailability::Available,
                        ),
                    ],
                    directory_size: 2,
                    total_matches: 2,
                }),
            );
            model.set(picker);
        }
        let mut picker = model.get();
        let query = picker.begin_query("after");
        picker.apply_search_result(
            &query,
            Ok(CatalogSearchResult {
                snapshot: CatalogSnapshotId::new(11),
                candidates: if props.empty {
                    Vec::new()
                } else {
                    vec![
                        CatalogCandidate::new(
                            101_u32,
                            "alpha",
                            "Alpha",
                            CandidateAvailability::Available,
                        ),
                        CatalogCandidate::new(
                            102_u32,
                            "beta",
                            "Beta",
                            CandidateAvailability::Available,
                        ),
                    ]
                },
                directory_size: if props.empty { 4 } else { 2 },
                total_matches: if props.empty { 0 } else { 2 },
            }),
        );
        model.set(picker);

        catalog_picker(CatalogPickerProps {
            model,
            labels: CatalogPickerLabels::default(),
            on_query: Rc::new(|_| {}),
            on_confirm: Rc::new(|_| {}),
            on_close: Rc::new(|_| {}),
            empty_directory_label: props.empty_override.then(|| "目录覆盖".to_owned()),
            empty_no_matches_label: props.empty_override.then(|| "匹配覆盖".to_owned()),
            localizer: Some(Rc::new(|key: &str| match key {
                "editor.picker.candidate.unknown.unknown_version" => Some("版本不明".to_owned()),
                "editor.picker.query.unavailable" => Some("目录不可用".to_owned()),
                "editor.picker.empty_directory" => Some("目录为空".to_owned()),
                "editor.picker.empty_no_matches" => Some("没有匹配项".to_owned()),
                _ => None,
            })),
        })
    }

    pub use PickerContractHarness as Harness;
}

mod shared_text_harness_component {
    use super::*;

    #[derive(Debug, Clone, PartialEq, Props)]
    pub struct SharedTextHarnessProps {
        pub mode: u32,
    }

    #[component]
    pub fn SharedTextContractHarness(
        props: SharedTextHarnessProps,
        _cx: Scope<NoEvent>,
    ) -> impl IntoElement {
        let localizer: TestLocalizer = Rc::new(|key| match key {
            "editor.readonly.reason.capability" => Some("能力受限".to_owned()),
            "editor.action_error.validation.invalid_format" => Some("格式错误".to_owned()),
            _ => None,
        });
        match props.mode {
            0 => ui_readonly_state_with_localizer(
                ReadOnlyState::ReadOnly {
                    reason: ReadOnlyReason::Capability {
                        action: "Edit".to_owned(),
                        subject: "Unit".to_owned(),
                    },
                },
                Default::default(),
                Some(localizer),
            )
            .into_element(),
            _ => ui_action_error_with_localizer(
                ActionError::Validation(ValidationAction {
                    field: "Level".to_owned(),
                    raw_input: "x".to_owned(),
                    reason: ValidationReason::InvalidFormat,
                }),
                Default::default(),
                Some(localizer),
            )
            .into_element(),
        }
    }

    pub use SharedTextContractHarness as Harness;
}

fn start_component<C: Component>(props: C::Props) -> Headless
where
    C::Props: Send + Sync + 'static,
{
    Headless::start(EngineConfig::new(Root::new::<C>(move || props.clone())))
        .expect("shared component should render headlessly")
}

fn wait_for_current(headless: &mut Headless, selector: &str) -> Result<(), String> {
    headless.wait_until(
        &format!("{selector} to be the current highlighted option"),
        Duration::from_secs(3),
        |screen| {
            screen
                .accessibility_state(selector)
                .is_ok_and(|state| state.current == Some(AccessibilityCurrent::True))
        },
    )
}

#[test]
fn arrow_keys_update_the_rendered_highlight_without_changing_selection() -> Result<(), String> {
    let mut headless = start_component::<picker_harness_component::Harness>(
        picker_harness_component::PickerHarnessProps {
            empty: false,
            empty_override: false,
        },
    );
    headless.wait_for("Alpha")?;
    headless.type_text("label:Search catalog", "")?;

    assert!(!headless.screen().selected("id:catalog-option-0")?);
    headless.press_key("down")?;
    wait_for_current(&mut headless, "id:catalog-option-0")?;
    assert!(!headless.screen().selected("id:catalog-option-0")?);

    headless.press_key("down")?;
    wait_for_current(&mut headless, "id:catalog-option-1")?;
    assert_eq!(
        headless
            .screen()
            .accessibility_state("id:catalog-option-0")?
            .current,
        None
    );
    headless.press_key("return")?;
    headless.wait_until(
        "the explicit candidate selection to be visible",
        Duration::from_secs(3),
        |screen| {
            screen
                .selected("id:catalog-option-1")
                .is_ok_and(|selected| selected)
        },
    )?;

    headless.press_key("up")?;
    wait_for_current(&mut headless, "id:catalog-option-0")?;
    assert!(headless.screen().selected("id:catalog-option-1")?);
    assert!(!headless.screen().selected("id:catalog-option-0")?);
    Ok(())
}

#[test]
fn rendered_empty_paths_and_injected_reason_text_are_distinct() -> Result<(), String> {
    let mut headless = start_component::<picker_harness_component::Harness>(
        picker_harness_component::PickerHarnessProps {
            empty: true,
            empty_override: false,
        },
    );
    headless.wait_for("没有匹配项")?;
    assert!(!headless.screen().shows("目录为空"));

    let mut overridden = start_component::<picker_harness_component::Harness>(
        picker_harness_component::PickerHarnessProps {
            empty: true,
            empty_override: true,
        },
    );
    overridden.wait_for("匹配覆盖")?;
    assert!(!overridden.screen().shows("没有匹配项"));

    assert_eq!(
        picker_empty_text(CatalogEmptyState::Directory, None),
        "This catalog contains no entries"
    );
    assert_eq!(
        picker_empty_text(CatalogEmptyState::NoMatches, None),
        "No catalog entries match this search"
    );
    assert_eq!(
        picker_error_text(&CatalogQueryError::Unavailable, None),
        "The catalog is unavailable"
    );
    assert_eq!(
        picker_unknown_text(
            &fefw_ui::ui::CandidateUnknownReason::UnknownVersion,
            Some(&|key| {
                (key == "editor.picker.candidate.unknown.unknown_version")
                    .then(|| "版本不明".to_owned())
            }),
        ),
        "版本不明"
    );

    let unavailable = CandidateAvailability::Disabled;
    assert_eq!(
        picker_row_text(
            picker_row_role(&unavailable, Some(1), None::<&u32>, 1, &101_u32),
            "Item",
            None,
            &unavailable,
            None,
        ),
        "Item · This candidate cannot be selected"
    );

    assert_eq!(
        readonly_state_detail(
            &ReadOnlyState::ReadOnly {
                reason: ReadOnlyReason::Capability {
                    action: "Edit".to_owned(),
                    subject: "Unit".to_owned(),
                },
            },
            Some(&|_key| Some("能力受限".to_owned())),
        ),
        "能力受限"
    );
    assert_eq!(
        action_error_detail(
            &ActionError::Validation(ValidationAction {
                field: "Level".to_owned(),
                raw_input: "x".to_owned(),
                reason: ValidationReason::InvalidFormat,
            }),
            Some(&|_key| Some("格式错误".to_owned())),
        ),
        "格式错误"
    );

    let mut readonly = start_component::<shared_text_harness_component::Harness>(
        shared_text_harness_component::SharedTextHarnessProps { mode: 0 },
    );
    readonly.wait_for("能力受限")?;
    let mut error = start_component::<shared_text_harness_component::Harness>(
        shared_text_harness_component::SharedTextHarnessProps { mode: 1 },
    );
    error.wait_for("格式错误")?;
    Ok(())
}

#[test]
fn localized_templates_substitute_typed_values_in_all_locales() {
    let i18n = Rc::new(
        UiI18n::from_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/locales"))
            .expect("workspace locales should load"),
    );
    let state = ReadOnlyState::Unknown {
        reason: fefw_ui::ui::UnknownReason::MissingMetadata {
            subject: "Unit 7".to_owned(),
        },
    };
    let validation = ActionError::Validation(ValidationAction {
        field: "Level".to_owned(),
        raw_input: "x".to_owned(),
        reason: ValidationReason::OutOfRange {
            minimum: "1".to_owned(),
            maximum: "99".to_owned(),
        },
    });
    let codec = ActionError::CodecReadBack {
        stage: "encode".to_owned(),
        detail: "bad checksum".to_owned(),
    };

    for locale in ["en-US", "zh-CN", "ja-JP"] {
        assert!(i18n.set_locale(locale));
        let localizer_i18n = Rc::clone(&i18n);
        let localizer = move |key: &str| {
            let text = localizer_i18n.t(key);
            (text.as_ref() != key).then(|| text.to_string())
        };
        let title = readonly_state_title(&state, &Default::default(), Some(&localizer));
        assert!(!title.contains('{'), "{locale}: {title}");
        assert_ne!(title, "editor.readonly.unknown", "{locale}: {title}");
        let readonly = readonly_state_detail(&state, Some(&localizer));
        assert!(readonly.contains("Unit 7"), "{locale}: {readonly}");
        assert!(!readonly.contains('{'), "{locale}: {readonly}");

        let validation = action_error_detail(&validation, Some(&localizer));
        assert!(validation.contains("Level"), "{locale}: {validation}");
        assert!(validation.contains('1'), "{locale}: {validation}");
        assert!(validation.contains("99"), "{locale}: {validation}");
        assert!(!validation.contains('{'), "{locale}: {validation}");

        let codec = action_error_detail(&codec, Some(&localizer));
        assert!(codec.contains("encode"), "{locale}: {codec}");
        assert!(codec.contains("bad checksum"), "{locale}: {codec}");
        assert!(!codec.contains('{'), "{locale}: {codec}");
    }
}

#[test]
fn picker_empty_label_precedence_is_explicit_then_localized_then_labels() {
    let labels = CatalogPickerLabels {
        empty_directory: "label directory".to_owned(),
        empty_no_matches: "label no matches".to_owned(),
        ..CatalogPickerLabels::default()
    };
    let localizer = |key: &str| match key {
        "editor.picker.empty_directory" => Some("localized directory".to_owned()),
        "editor.picker.empty_no_matches" => Some("localized no matches".to_owned()),
        _ => None,
    };

    assert_eq!(
        picker_empty_text_with_labels(
            CatalogEmptyState::Directory,
            &labels,
            Some("explicit directory"),
            Some(&localizer),
        ),
        "explicit directory"
    );
    assert_eq!(
        picker_empty_text_with_labels(
            CatalogEmptyState::NoMatches,
            &labels,
            None,
            Some(&localizer),
        ),
        "localized no matches"
    );
    assert_eq!(
        picker_empty_text_with_labels(CatalogEmptyState::Directory, &labels, None, None),
        "label directory"
    );
    assert_eq!(
        picker_empty_text_with_labels(CatalogEmptyState::NoMatches, &labels, None, None),
        "label no matches"
    );
}
