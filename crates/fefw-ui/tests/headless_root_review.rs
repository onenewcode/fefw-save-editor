mod support;

use std::time::Duration;

use fefw_ui::ui::{NumberInputLabels, NumberInputProps, ui_number_input};
use nsh_core::element::desktop::window as desktop_window;
use nsh_core::platform::{Environment, Idiom, Os};
use nsh_core::prelude::*;
use nsh_engine::{EngineConfig, Root};
use nsh_testing::Headless;
use support::{IsolatedApp, WorkspaceMode, start_headless_desktop};

#[component]
fn NumericFocusHarness() -> impl IntoElement {
    desktop_window()
        .id("main")
        .default_size(window())
        .content(numeric_focus_surface)
}

fn numeric_focus_surface() -> impl IntoElement {
    let value = signal(2u32);
    view()
        .flex_1()
        .child(ui_number_input(
            NumberInputProps::new(
                value,
                0,
                10,
                1,
                NumberInputLabels::new("Value", "Increase", "Decrease"),
                move |next| {
                    value.set(next);
                    true
                },
            )
            .accessibility_label("Amount"),
        ))
        .child(text(move || format!("Committed {}", value.get())))
}

#[test]
fn numeric_stepper_keeps_keyboard_focus_and_identity_across_commits() -> Result<(), String> {
    let mut app = Headless::start(EngineConfig {
        viewport: Size::new(px(800.0), px(600.0)),
        environment: Environment {
            os: Os::MacOs,
            idiom: Idiom::Desktop,
            ..Environment::default()
        },
        ..EngineConfig::new(Root::of::<NumericFocusHarness>())
    })
    .map_err(|error| error.to_string())?;
    app.wait_for("text:Committed 2")?;
    let increment = app
        .screen()
        .press_target("role:button[Increase Amount]")?
        .expect("the enabled increment button is mounted");
    for _ in 0..3 {
        app.press_key("tab")?;
    }
    app.press_key("enter")?;
    app.wait_for("text:Committed 3")?;
    assert_eq!(
        app.screen().press_target("role:button[Increase Amount]")?,
        Some(increment),
        "committing a value must preserve the focused native button"
    );
    app.press_key("space")?;
    app.wait_for("text:Committed 4")?;
    assert_eq!(
        app.screen().press_target("role:button[Increase Amount]")?,
        Some(increment)
    );
    assert_eq!(app.screen().input_text("label:Amount")?, Some("4"));
    Ok(())
}

#[component]
fn NumericRejectionHarness() -> impl IntoElement {
    desktop_window()
        .id("main")
        .default_size(window())
        .content(numeric_rejection_surface)
}

fn numeric_rejection_surface() -> impl IntoElement {
    let value = signal(2u32);
    let reported = signal(None::<String>);
    view()
        .flex_1()
        .child(ui_number_input(
            NumberInputProps::new(
                value,
                0,
                10,
                1,
                NumberInputLabels::new("Value", "Increase", "Decrease"),
                |next| next != 7,
            )
            .accessibility_label("Amount")
            .on_draft(Box::new(move |text, _| {
                reported.set(text.map(str::to_owned))
            })),
        ))
        .child(text(move || {
            format!(
                "Committed {}, draft {reported:?}",
                value.get(),
                reported = reported.get()
            )
        }))
}

#[test]
fn rejected_numeric_commits_preserve_raw_text_and_allow_correction() -> Result<(), String> {
    let mut app = Headless::start(EngineConfig {
        environment: Environment {
            os: Os::MacOs,
            idiom: Idiom::Desktop,
            ..Environment::default()
        },
        ..EngineConfig::new(Root::of::<NumericRejectionHarness>())
    })
    .map_err(|error| error.to_string())?;
    app.wait_for("label:Amount")?;
    app.clear("label:Amount")?;
    app.type_text("label:Amount", "0007")?;
    app.submit("label:Amount")?;
    app.wait_for("Committed 2, draft Some(\"0007\")")?;
    assert_eq!(
        app.screen().input_text("label:Amount")?,
        Some("0007"),
        "rejection must retain the exact text, including leading zeros"
    );
    // Enter blurs a native single-line input; return focus before cancelling its draft.
    app.type_text("label:Amount", "")?;
    app.press_key("escape")?;
    app.wait_for("Committed 2, draft None")?;
    assert_eq!(app.screen().input_text("label:Amount")?, Some("2"));
    app.clear("label:Amount")?;
    app.type_text("label:Amount", "6")?;
    app.submit("label:Amount")?;
    app.wait_for("Committed 6, draft None")?;
    app.press("role:button[Increase Amount]")?;
    app.wait_for("Committed 6, draft Some(\"7\")")?;
    assert_eq!(app.screen().input_text("label:Amount")?, Some("7"));
    app.press("role:button[Increase Amount]")?;
    app.wait_for("Committed 8, draft None")?;
    Ok(())
}

#[test]
fn settings_returns_focus_to_its_retained_trigger_after_resizing() -> Result<(), String> {
    let _fixture = IsolatedApp::new("en-US", "dark", WorkspaceMode::AutoLoad);
    let mut app = start_headless_desktop();
    app.set_viewport(Size::new(px(1000.0), px(720.0)))?;
    app.wait_for("id:open-settings")?;
    let previous_trigger = app
        .screen()
        .press_target("id:open-settings >> role:button")?
        .expect("the Settings trigger is mounted");
    app.press("id:open-settings >> role:button")?;
    app.wait_for("role:dialog[Settings]")?;
    app.set_viewport(Size::new(px(800.0), px(600.0)))?;
    app.press_key("escape")?;
    app.wait_for_gone("role:dialog[Settings]", Duration::from_secs(2))?;
    let current_trigger = app
        .screen()
        .press_target("id:open-settings >> role:button")?
        .expect("the Settings trigger remains mounted");
    assert_eq!(previous_trigger, current_trigger);
    app.press_key("enter")?;
    app.wait_for("role:dialog[Settings]")?;
    Ok(())
}

#[test]
fn closing_file_details_from_its_body_preserves_the_files_destination() -> Result<(), String> {
    let _fixture = IsolatedApp::new("en-US", "dark", WorkspaceMode::AutoLoad);
    let mut app = start_headless_desktop();
    app.wait_for("role:button[Files]")?;
    support::press_file_details(&mut app)?;
    app.wait_for("id:file-details-content")?;
    app.press("id:file-details-content >> role:button[Close]")?;
    app.wait_for_gone("id:inspector-sheet", Duration::from_secs(2))?;
    app.wait_for("Workspace Files Registry")?;
    assert!(app.screen().selected("role:button[Files]")?);
    assert!(!app.screen().selected("role:button[History]")?);
    assert!(!app.screen().selected("role:button[Units]")?);
    Ok(())
}

#[test]
fn retained_unit_presets_open_confirmations_in_the_current_language() -> Result<(), String> {
    let _fixture = IsolatedApp::new("en-US", "light", WorkspaceMode::AutoLoad);
    let mut app = start_headless_desktop();
    app.answer_dialogs_myself();
    app.wait_for("label:Level")?;
    let original_inputs: Vec<_> = app
        .screen()
        .layout_nodes()
        .into_iter()
        .filter(|node| node.kind == nsh_core::ViewKind::Input)
        .map(|node| node.id)
        .collect();
    app.press("id:open-settings >> role:button")?;
    app.wait_for("role:dialog[Settings]")?;
    support::select_setting(&mut app, "language", "简体中文")?;
    app.wait_for("role:dialog[设置]")?;
    app.press_key("escape")?;
    app.wait_for_gone("role:dialog", Duration::from_secs(2))?;

    for (trigger, title) in [
        ("成长属性设为上限", "将 9 项已获得成长全部设为 50？"),
        ("成长点归零", "重置成长加点确认"),
        ("熟练度设为上限", "将已有熟练度设为 2560？"),
    ] {
        app.press(&format!("role:button[{trigger}]"))?;
        support::answer_confirmation(&mut app, title, "取消")?;
    }
    let current_inputs: Vec<_> = app
        .screen()
        .layout_nodes()
        .into_iter()
        .filter(|node| node.kind == nsh_core::ViewKind::Input)
        .map(|node| node.id)
        .collect();
    assert_eq!(
        current_inputs, original_inputs,
        "translating and cancelling presets retains the editor inputs"
    );
    Ok(())
}

#[test]
fn locating_a_unit_draft_overrides_the_remembered_inventory_section() -> Result<(), String> {
    let _fixture = IsolatedApp::new("en-US", "light", WorkspaceMode::AutoLoad);
    let mut app = start_headless_desktop();
    app.wait_for("label:Level")?;
    app.clear("label:Level")?;
    app.type_text("label:Level", "150")?;
    app.press("role:tab[Inventory]")?;
    app.press("role:button[/^Changes/]")?;
    app.wait_for("role:button[Locate] >> nth=0")?;
    app.press("role:button[Locate] >> nth=0")?;
    app.wait_for("label:Level")?;
    assert_eq!(app.screen().input_text("label:Level")?, Some("150"));
    assert!(app.screen().selected("role:tab[Profile & Stats]")?);
    Ok(())
}
