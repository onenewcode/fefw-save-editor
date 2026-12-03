//! Cross-platform headless UI workflows for the real application root.

mod support;

use support::{IsolatedApp, WorkspaceMode, start_headless, start_headless_desktop};

fn visible_text(headless: &nsh_testing::Headless) -> String {
    headless.screen().texts().join("\n")
}

fn mounted_view_id(
    headless: &nsh_testing::Headless,
    test_id: &str,
) -> Result<nsh_core::NodeId, String> {
    headless
        .screen()
        .layout_nodes()
        .into_iter()
        .find(|node| node.test_id.as_deref() == Some(test_id))
        .map(|node| node.id)
        .ok_or_else(|| format!("view {test_id:?} is mounted"))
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
        headless
            .screen()
            .matches("id:nav-files >> role:button[Files]")?,
        "Files is available in the archive section of the sidebar"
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
    support::select_setting(&mut headless, "appearance", "Light")?;
    support::select_setting(&mut headless, "language", "简体中文")?;
    headless.wait_for("设置")?;
    support::select_setting(&mut headless, "language", "English")?;
    headless.wait_for("Settings")?;
    headless.press_key("escape")?;
    headless.wait_for_gone("role:dialog[Settings]", std::time::Duration::from_secs(1))?;
    Ok(())
}

#[test]
fn shared_select_popups_match_the_trigger_without_covering_it() -> Result<(), String> {
    let _fixture = IsolatedApp::new("en-US", "dark", WorkspaceMode::AutoLoad);
    let mut app = start_headless_desktop();
    app.wait_for("Character Roster")?;
    let selector = "id:workspace-slot-select >> role:combobox";
    app.press(selector)?;
    app.wait_for("role:listbox")?;
    assert!(app.settle(), "slot popup layout settles");
    let trigger = app
        .screen()
        .layout(selector)?
        .expect("slot Select trigger")
        .bounds;
    let list = app
        .screen()
        .layout("role:listbox")?
        .expect("slot Select list")
        .bounds;
    assert!(
        list.size.width.0 <= trigger.size.width.0 + 0.5
            && list.size.width.0 >= trigger.size.width.0 - 12.5,
        "slot popup content must fit the trigger width, allowing for popup insets: {list:?} vs {trigger:?}",
    );
    assert!(
        list.origin.y.0 >= trigger.origin.y.0 + trigger.size.height.0,
        "slot popup must open below the trigger rather than covering it: {list:?} vs {trigger:?}",
    );
    app.press_key("escape")?;
    app.wait_for_gone("role:listbox", std::time::Duration::from_secs(1))?;
    support::press_recovery_action(&mut app, "Settings")?;
    app.wait_for("role:dialog[Settings]")?;
    let selector = "id:settings-language >> role:combobox";
    app.press(selector)?;
    app.wait_for("role:listbox")?;
    assert!(app.settle(), "language popup layout settles");
    let trigger = app
        .screen()
        .layout(selector)?
        .expect("language Select trigger")
        .bounds;
    let list = app
        .screen()
        .layout("role:listbox")?
        .expect("language Select list")
        .bounds;
    assert!(
        list.size.width.0 <= trigger.size.width.0 + 0.5
            && list.size.width.0 >= trigger.size.width.0 - 12.5,
        "language popup content must fit its trigger: {list:?} vs {trigger:?}",
    );
    assert!(
        list.origin.y.0 >= trigger.origin.y.0 + trigger.size.height.0,
        "language popup must open below its trigger: {list:?} vs {trigger:?}",
    );
    app.press_key("escape")?;
    app.wait_for_gone("role:listbox", std::time::Duration::from_secs(1))?;
    Ok(())
}

#[test]
fn long_slot_names_fit_the_popup_and_keep_their_full_accessible_name() -> Result<(), String> {
    let fixture = IsolatedApp::new("en-US", "dark", WorkspaceMode::AutoLoad);
    let workspace = fixture.workspace().expect("synthetic workspace");
    let name = "Chapter_Led_1_6_with_a_long_distinguishing_save_name";
    std::fs::copy(workspace.join("Auto"), workspace.join(name))
        .expect("add a save with a long name");
    let mut app = start_headless_desktop();
    app.wait_for("Character Roster")?;
    app.press("id:workspace-slot-select >> role:combobox")?;
    app.wait_for("role:listbox")?;
    let option = format!("role:option[{name}]");
    let row = app
        .screen()
        .layout(&option)?
        .expect("long-name option")
        .bounds;
    let label = app
        .screen()
        .layout(&format!("{option} >> text:{name}"))?
        .expect("long-name label")
        .bounds;
    let ordinary = app
        .screen()
        .layout("role:option[Auto] >> text:Auto")?
        .expect("ordinary label")
        .bounds;
    support::assert_contained("long-name label", &label, "option", &row, "slot popup");
    assert!(
        label.size.height.0 <= ordinary.size.height.0 + 0.5,
        "long save names stay on one line: {label:?} vs {ordinary:?}",
    );
    app.hover(&format!("{option} >> text:{name}"))?;
    app.wait_for(&format!("text:{name} >> nth=1"))?;
    app.press(&option)?;
    app.wait_for(&format!("id:workspace-slot-select >> text:{name}"))?;
    app.press("id:workspace-slot-select >> role:combobox")?;
    app.wait_for("role:listbox")?;
    assert!(
        app.screen().selected(&option)?,
        "the full name remains selectable"
    );
    Ok(())
}

#[test]
fn settings_radio_and_language_controls_keep_keyboard_behavior_when_preferences_change()
-> Result<(), String> {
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

    let appearance_group = mounted_view_id(&headless, "settings-appearance-options")?;
    let language_trigger = headless
        .screen()
        .press_target("id:settings-language >> role:combobox")?
        .expect("language select has a native trigger");
    headless.press_key("tab")?;
    headless.press_key("right")?;
    headless.wait_for("id:settings-appearance-options >> role:radio[System]")?;
    headless.press_key("right")?;
    headless.wait_for("id:settings-appearance >> text:Light")?;
    assert!(
        headless
            .screen()
            .selected("id:settings-appearance-options >> role:radio[Light]")?
    );
    assert_eq!(
        mounted_view_id(&headless, "settings-appearance-options")?,
        appearance_group,
        "appearance changes preserve the mounted radio group"
    );

    headless.press_key("tab")?;
    headless.press_key("enter")?;
    headless.wait_for("role:listbox")?;
    headless.press_key("down")?;
    headless.press_key("enter")?;
    headless.wait_for("role:dialog[设置]")?;
    headless.wait_for("id:settings-language >> text:简体中文")?;
    headless.wait_for("id:settings-appearance >> text:浅色")?;
    assert_eq!(
        mounted_view_id(&headless, "settings-appearance-options")?,
        appearance_group,
        "locale changes translate the selected appearance without remounting the radio group"
    );
    assert_eq!(
        headless
            .screen()
            .press_target("id:settings-language >> role:combobox")?,
        Some(language_trigger),
        "locale changes preserve the focused language trigger"
    );
    headless.press_key("enter")?;
    headless.wait_for("role:listbox")?;
    headless.press_key("down")?;
    headless.press_key("enter")?;
    headless.wait_for("role:dialog[設定]")?;
    headless.wait_for("id:settings-language >> text:日本語")?;

    headless.press_key("enter")?;
    headless.wait_for("role:listbox")?;
    headless.press_key("escape")?;
    headless.wait_for_gone("role:listbox", std::time::Duration::from_secs(1))?;
    assert!(headless.screen().matches("role:dialog[設定]")?);
    headless.press_key("escape")?;
    headless.wait_for_gone("role:dialog", std::time::Duration::from_secs(1))?;
    support::press_recovery_action(&mut headless, "Settings")?;
    headless.wait_for("role:dialog[設定]")?;
    Ok(())
}

#[test]
fn preference_persistence_failure_keeps_the_applied_value_and_recovers_in_place()
-> Result<(), String> {
    let fixture = IsolatedApp::new("en-US", "dark", WorkspaceMode::AutoLoad);
    let mut app = start_headless_desktop();
    app.wait_for("Character Roster")?;
    support::press_recovery_action(&mut app, "Settings")?;
    app.wait_for("role:dialog[Settings]")?;
    let language_trigger = app
        .screen()
        .press_target("id:settings-language >> role:combobox")?;
    let appearance_group = mounted_view_id(&app, "settings-appearance-options")?;

    let config_path = fixture.app_dir().join("config.json");
    std::fs::remove_file(&config_path).expect("remove this fixture's configuration");
    std::fs::create_dir(&config_path).expect("block configuration replacement with a directory");
    support::select_setting(&mut app, "appearance", "Light")?;
    app.wait_for("id:settings-save-error")?;
    app.wait_for("Changes applied; preferences have not been saved")?;
    app.wait_for("id:settings-appearance >> text:Light")?;
    assert_eq!(
        app.screen()
            .press_target("id:settings-language >> role:combobox")?,
        language_trigger
    );
    assert!(
        app.screen()
            .selected("id:settings-appearance-options >> role:radio[Light]")?
    );
    assert_eq!(
        mounted_view_id(&app, "settings-appearance-options")?,
        appearance_group
    );

    std::fs::remove_dir(&config_path).expect("unblock this fixture's configuration");
    app.press("role:button[Retry save]")?;
    app.wait_for_gone("id:settings-save-error", std::time::Duration::from_secs(2))?;
    app.wait_for("Changes apply and save automatically")?;
    let saved = fefw_ui::config::AppConfig::load_from(&config_path);
    assert_eq!(saved.theme_mode.as_deref(), Some("light"));
    assert_eq!(
        app.screen()
            .press_target("id:settings-language >> role:combobox")?,
        language_trigger
    );
    assert_eq!(
        mounted_view_id(&app, "settings-appearance-options")?,
        appearance_group
    );
    Ok(())
}
