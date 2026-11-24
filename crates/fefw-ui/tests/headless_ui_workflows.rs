//! Cross-platform headless UI workflows for the real application root.

mod support;

use support::{IsolatedApp, WorkspaceMode, start_headless, start_headless_desktop};

fn visible_text(headless: &nsh_testing::Headless) -> String {
    headless.screen().texts().join("\n")
}

#[test]
fn welcome_screen_is_rendered_headlessly() -> Result<(), String> {
    let app = IsolatedApp::new("en-US", "dark", WorkspaceMode::Available);
    let mut headless = start_headless();

    headless.wait_for("No Save File Loaded")?;
    headless.press("role:button >> text:/Open (Game )?Folder/")?;
    headless.wait_for("Open Save Folder")?;
    assert!(headless.screen().matches("label:Folder path")?);
    headless.back()?;
    headless.wait_for_gone("Open Save Folder", std::time::Duration::from_secs(1))?;

    headless.press("role:button >> text:/Open (Game )?Folder/")?;
    headless.type_text(
        "label:Folder path",
        app.workspace()
            .expect("synthetic workspace")
            .to_str()
            .expect("UTF-8 workspace"),
    )?;
    headless.submit("label:Folder path")?;
    headless.wait_for("Character Roster")?;
    headless.wait_for("Character Roster")?;
    assert!(app.path().join("app").is_dir());
    Ok(())
}

#[test]
fn workspace_navigation_and_settings_are_headless_accessible() -> Result<(), String> {
    let _app = IsolatedApp::new("en-US", "dark", WorkspaceMode::AutoLoad);
    let mut headless = start_headless();

    headless.wait_for("Character Roster")?;
    let initial = visible_text(&headless);
    for retired in ["Undo", "Redo", "Open File"] {
        assert!(
            !initial.contains(retired),
            "retired application command remains visible: {retired}"
        );
    }

    assert!(
        !headless.screen().matches("role:button[Files]")?,
        "Files must not remain a primary workspace destination"
    );
    assert!(
        !headless.screen().matches("label:Next File")?,
        "file switching must use the single document selector"
    );

    headless.press("role:button[Units]")?;
    headless.wait_for("Character Roster")?;
    headless.press("role:button[Convoy]")?;
    headless.wait_for("Storage Warehouse Operations")?;
    headless.press("role:button[Resources]")?;
    headless.wait_for("Treasury & Game Currencies")?;
    headless.press("role:button[Supports]")?;
    headless.wait_for("Relationship Matrix Operations")?;
    headless.press("role:button[Flags]")?;
    headless.wait_for("Flag Registry Explorer")?;

    support::press_recovery_action(&mut headless, "History")?;
    headless.wait_for("Version History Catalog")?;

    support::press_recovery_action(&mut headless, "Settings")?;
    headless.wait_for("role:dialog[Settings]")?;
    headless.wait_for("Appearance")?;
    headless.press("role:dialog[Settings] >> role:radio[Light]")?;
    support::wait_selected(
        &mut headless,
        "role:dialog[Settings] >> role:radio[Light]",
        "Light appearance",
    )?;
    headless.press("role:dialog[Settings] >> role:radio[简体中文]")?;
    headless.wait_for("偏好设置")?;
    headless.press("role:radio[English]")?;
    headless.wait_for("Settings")?;
    headless.press_key("escape")?;
    headless.wait_for_gone("role:dialog[Settings]", std::time::Duration::from_secs(1))?;
    Ok(())
}

#[test]
fn settings_groups_keep_keyboard_focus_when_preferences_change() -> Result<(), String> {
    let _app = IsolatedApp::new("en-US", "dark", WorkspaceMode::Available);
    let mut headless = start_headless_desktop();
    headless.wait_for("No Save File Loaded")?;
    headless.press("role:button >> text:/Open (Game )?Folder/")?;
    headless.wait_for("Open Save Folder")?;
    headless.type_text(
        "label:Folder path",
        _app.workspace()
            .expect("synthetic workspace")
            .to_str()
            .expect("UTF-8 workspace"),
    )?;
    headless.submit("label:Folder path")?;
    headless.wait_for("Character Roster")?;
    support::press_recovery_action(&mut headless, "Settings")?;
    headless.wait_for("role:dialog[Settings]")?;

    // Tab enters the appearance group at Dark; arrows select and keep focus in the group.
    headless.press_key("tab")?;
    headless.press_key("right")?;
    support::wait_selected(&mut headless, "role:radio[System]", "System appearance")?;
    headless.press_key("right")?;
    support::wait_selected(&mut headless, "role:radio[Light]", "Light appearance")?;
    assert_eq!(
        headless
            .screen()
            .accessibility_state("role:radio[Light]")?
            .checked,
        Some(nsh_core::Checked::True),
        "the selected appearance must expose its checked state"
    );

    // The next Tab enters Language once. Locale changes must keep the same focused radio.
    headless.press_key("tab")?;
    headless.press_key("right")?;
    headless.wait_for("role:dialog[偏好设置]")?;
    support::wait_selected(&mut headless, "role:radio[简体中文]", "Chinese language")?;
    headless.press_key("right")?;
    headless.wait_for("role:dialog[偏好设置]")?;
    support::wait_selected(&mut headless, "role:radio[简体中文]", "Chinese language")?;

    headless.press_key("escape")?;
    headless.wait_for_gone("role:dialog", std::time::Duration::from_secs(1))?;
    support::press_recovery_action(&mut headless, "Settings")?;
    headless.wait_for("role:dialog[偏好设置]")?;
    Ok(())
}
