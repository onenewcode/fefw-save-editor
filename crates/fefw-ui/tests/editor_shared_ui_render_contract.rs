//! Rendered localization contracts for shared read-only and error rows.

use std::rc::Rc;

use fefw_ui::i18n::UiI18n;
use fefw_ui::ui::{
    ActionError, ReadOnlyReason, ReadOnlyState, ValidationAction, ValidationReason,
    action_error_detail, readonly_state_detail, readonly_state_title,
    ui_action_error_with_localizer, ui_readonly_state_with_localizer,
};
use nsh_core::prelude::*;
use nsh_engine::{EngineConfig, Root};
use nsh_testing::Headless;

type TestLocalizer = Rc<dyn Fn(&str) -> Option<String>>;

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

#[test]
fn injected_reason_text_reaches_shared_rows() -> Result<(), String> {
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
