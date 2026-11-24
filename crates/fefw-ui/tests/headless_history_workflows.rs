//! Cross-platform headless version-history workflows for the W1 facade gate.

mod support;

use support::{IsolatedApp, WorkspaceMode, start_headless};

fn save_level(
    headless: &mut nsh_testing::Headless,
    level: &str,
    version: u32,
) -> Result<(), String> {
    headless.clear("label:Level")?;
    headless.type_text("label:Level", level)?;
    headless.submit("label:Level")?;
    headless.wait_for("Unsaved Changes")?;
    headless.press("role:button[/Save All/]")?;
    headless.wait_for(&format!("text:/version #{version}/"))
}

fn open_history_with_versions() -> Result<(IsolatedApp, nsh_testing::Headless), String> {
    let app = IsolatedApp::new("en-US", "dark", WorkspaceMode::AutoLoad);
    let mut headless = start_headless();
    headless.wait_for("Character Roster")?;
    save_level(&mut headless, "17", 2)?;
    save_level(&mut headless, "18", 3)?;
    save_level(&mut headless, "19", 4)?;
    support::press_recovery_action(&mut headless, "History")?;
    headless.wait_for("Version History Catalog")?;
    Ok((app, headless))
}

#[test]
fn history_actions_are_disabled_with_typed_port_reasons() -> Result<(), String> {
    let (app, mut headless) = open_history_with_versions()?;

    headless.wait_for("text:/WP02: expose WorkspaceApplication::list_versions/")?;
    for label in ["Compare", "Restore", "Export…", "Delete…"] {
        assert!(
            !headless
                .screen()
                .enabled(&format!("role:button[{label}]"))?,
            "{label} must stay disabled until the facade history port is wired"
        );
    }

    assert!(
        !app.path().join("exports").exists(),
        "a disabled export must not create an output directory"
    );
    Ok(())
}

#[test]
fn delete_is_disabled_with_a_typed_port_reason() -> Result<(), String> {
    let (_app, mut headless) = open_history_with_versions()?;

    assert!(
        !headless.screen().enabled("role:button[Delete…]")?,
        "delete must stay disabled until the facade delete port is wired"
    );
    headless.wait_for("text:/WP02: expose WorkspaceApplication::list_versions/")?;
    Ok(())
}

#[test]
fn restore_stays_disabled_when_an_inactive_file_has_a_draft() -> Result<(), String> {
    let (_app, mut headless) = open_history_with_versions()?;

    headless.press("role:button[Units]")?;
    headless.wait_for("label:Level")?;
    support::select_next_file(&mut headless)?;
    headless.wait_for("text:/Chapter_One/")?;
    headless.clear("label:Level")?;
    headless.type_text("label:Level", "150")?;
    support::select_auto_file(&mut headless)?;
    headless.wait_for(r"text:/Auto \(1/4\)/")?;

    support::press_recovery_action(&mut headless, "History")?;
    headless.wait_for("Version History Catalog")?;
    assert!(
        !headless.screen().enabled("role:button[Restore]")?,
        "restore must stay disabled while the facade port is missing"
    );
    headless.wait_for("text:/WP02: expose WorkspaceApplication::list_versions/")?;
    Ok(())
}

#[test]
fn history_filter_and_order_state_survive_a_tab_switch_without_a_real_job() -> Result<(), String> {
    let (_app, mut headless) = open_history_with_versions()?;

    headless.type_text("Filter versions…", "3")?;
    assert_eq!(
        headless.screen().input_text("Filter versions…")?,
        Some("3"),
        "the filter input retains typed state without a history job"
    );
    assert!(
        !headless
            .screen()
            .enabled("role:button[/Sort: Newest First/]")?,
        "the sort action must stay disabled until the facade history port is wired"
    );

    headless.press("role:button[Units]")?;
    headless.wait_for("label:Level")?;
    support::press_recovery_action(&mut headless, "History")?;
    headless.wait_for("Version History Catalog")?;

    assert_eq!(
        headless.screen().input_text("Filter versions…")?,
        Some("3"),
        "the history filter must survive a tab switch instead of resetting the catalog"
    );
    Ok(())
}
