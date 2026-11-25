//! Deterministic headless navigation scenarios replacing legacy Python/Swift/OCR probe scripts.
//!
//! Covers all core views and workflows:
//! - Welcome screen / Unloaded state
//! - Primary Editor Shell & Section Destinations (Units, Convoy, Resources, Supports, Flags, More)
//! - Unit detail tabs navigation & roster inspection
//! - Convoy warehouse inspection
//! - Economy & Treasury currencies
//! - Support matrix operations
//! - Story & Progression Flag registry
//! - Recovery & Settings dialog lifecycle
//! - Pending Changes inspection and discard
//! - Numeric draft editing lifecycle (blur, escape rollback, enter commit)

mod support;

use std::time::Duration;

use support::{
    IsolatedApp, WorkspaceMode, assert_no_overflow, assert_node_budget, assert_safe_insets,
    press_recovery_action, start_headless, start_headless_at,
};

#[test]
fn scenario_welcome_unloaded_state() -> Result<(), String> {
    let _app = IsolatedApp::new("en-US", "dark", WorkspaceMode::Available);
    let mut headless = start_headless_at(1280.0, 840.0);

    headless.wait_for("No Save File Loaded")?;
    assert!(
        headless
            .screen()
            .matches("role:button >> text:/Open (Game )?Folder/")?
    );
    assert_no_overflow(&headless, 1280.0, 840.0);

    Ok(())
}

#[test]
fn scenario_editor_shell_and_navigation_sections() -> Result<(), String> {
    let _app = IsolatedApp::new("en-US", "dark", WorkspaceMode::AutoLoad);
    let mut headless = start_headless_at(1280.0, 840.0);

    headless.wait_for("Character Roster")?;
    assert_safe_insets(&headless, 80.0, 30.0, "macOS chrome traffic light inset");
    assert_no_overflow(&headless, 1280.0, 840.0);

    // Verify main section buttons exist
    assert!(headless.screen().matches("role:button[Units]")?);
    assert!(headless.screen().matches("role:button[Convoy]")?);
    assert!(headless.screen().matches("role:button[Resources]")?);
    assert!(headless.screen().matches("role:button[Supports]")?);
    assert!(headless.screen().matches("role:button[Flags]")?);
    assert!(
        headless
            .screen()
            .matches("role:combobox[/More|その他|更多/]")?
    );

    // 1. Units View (Character Roster & Unit tabs)
    headless.press("role:button[Units]")?;
    headless.wait_for("Character Roster")?;
    assert_node_budget(&headless, 350, "units roster view");

    // 2. Convoy View
    headless.press("role:button[Convoy]")?;
    headless.wait_for("Storage Warehouse Operations")?;
    assert_node_budget(&headless, 1500, "convoy warehouse view");
    assert_no_overflow(&headless, 1280.0, 840.0);

    // 3. Resources / Economy View
    headless.press("role:button[Resources]")?;
    headless.wait_for("Treasury & Game Currencies")?;
    assert_no_overflow(&headless, 1280.0, 840.0);

    // 4. Supports View
    headless.press("role:button[Supports]")?;
    headless.wait_for("Relationship Matrix Operations")?;
    assert_no_overflow(&headless, 1280.0, 840.0);

    // 5. Flags View
    headless.press("role:button[Flags]")?;
    headless.wait_for("Flag Registry Explorer")?;
    assert_no_overflow(&headless, 1280.0, 840.0);

    // Return to Units
    headless.press("role:button[Units]")?;
    headless.wait_for("Character Roster")?;

    Ok(())
}

#[test]
fn scenario_unit_detail_tabs_interaction() -> Result<(), String> {
    let _app = IsolatedApp::new("en-US", "dark", WorkspaceMode::AutoLoad);
    let mut headless = start_headless();

    headless.wait_for("Character Roster")?;

    // Overview & Growth tab
    headless.press("role:tab[Overview & Growth]")?;
    headless.wait_for("Level")?;

    // Masteries tab
    headless.press("role:tab[Masteries]")?;
    headless.wait_for("Skill & Weapon Proficiencies")?;

    // Combat Arts tab
    headless.press("role:tab[Combat Arts]")?;
    headless.wait_for("Combat arts & skills")?;

    // Passive Skills tab
    headless.press("role:tab[Passive Skills]")?;
    headless.wait_for("Combat arts & skills")?;

    // Carried Items tab
    headless.press("role:tab[Carried Items]")?;
    headless.wait_for("Carried Equipment & Items")?;

    // Advanced tab
    headless.press("role:tab[Advanced]")?;
    headless.wait_for("Raw Unit Record")?;

    Ok(())
}

#[test]
fn scenario_recovery_and_settings_dialog_lifecycle() -> Result<(), String> {
    let _app = IsolatedApp::new("en-US", "dark", WorkspaceMode::AutoLoad);
    let mut headless = start_headless();

    headless.wait_for("Character Roster")?;

    // Open History view
    press_recovery_action(&mut headless, "History")?;
    headless.wait_for("Version History Catalog")?;

    // Open Settings modal dialog
    press_recovery_action(&mut headless, "Settings")?;
    headless.wait_for("role:dialog[Settings]")?;
    headless.wait_for("Appearance")?;

    // Toggle theme to Light and back to Dark
    headless.press("role:dialog[Settings] >> role:radio[Light]")?;
    support::wait_selected(
        &mut headless,
        "role:dialog[Settings] >> role:radio[Light]",
        "Light appearance",
    )?;

    headless.press("role:dialog[Settings] >> role:radio[Dark]")?;
    support::wait_selected(
        &mut headless,
        "role:dialog[Settings] >> role:radio[Dark]",
        "Dark appearance",
    )?;

    // Dismiss dialog using Escape
    headless.press_key("escape")?;
    headless.wait_for_gone("role:dialog[Settings]", Duration::from_secs(2))?;

    Ok(())
}

#[test]
fn scenario_pending_changes_review_and_discard() -> Result<(), String> {
    let _app = IsolatedApp::new("en-US", "dark", WorkspaceMode::AutoLoad);
    let mut headless = start_headless();

    headless.wait_for("Character Roster")?;

    // Initial state: no pending changes
    headless.press("role:button[/^Changes/]")?;
    headless.wait_for("Pending Changes")?;
    headless.wait_for("No Pending Changes")?;

    // Navigate back to Units and apply a level change
    headless.press("role:button[Units]")?;
    headless.wait_for("Character Roster")?;
    headless.clear("label:Level")?;
    headless.type_text("label:Level", "15")?;
    headless.submit("label:Level")?;
    headless.wait_for("text:/The change was applied/")?;

    // Verify Pending Changes shows the edit
    headless.press("role:button[/Changes/]")?;
    headless.wait_for("Pending Changes")?;
    assert!(headless.screen().matches("role:button[Discard Field]")?);

    // Discard all changes; the destructive scope is confirmed explicitly.
    headless.press("role:button[Discard All]")?;
    headless.wait_for("role:dialog[Discard Every Pending Change?]")?;
    headless
        .press("role:dialog[Discard Every Pending Change?] >> role:button[Discard All Changes]")?;
    headless.wait_for("text:/Pending changes were discarded/")?;
    headless.wait_for("No Pending Changes")?;

    Ok(())
}

#[test]
fn scenario_numeric_draft_lifecycle() -> Result<(), String> {
    let _app = IsolatedApp::new("en-US", "dark", WorkspaceMode::AutoLoad);
    let mut headless = start_headless();

    headless.wait_for("Character Roster")?;
    headless.wait_for("label:Level")?;

    // Read current value
    let initial_level = headless
        .screen()
        .input_text("label:Level")?
        .unwrap_or_default()
        .to_owned();

    // 1. Edit but press Escape: cancels draft, reverts to initial value
    headless.clear("label:Level")?;
    headless.type_text("label:Level", "99")?;
    headless.press_key("escape")?;
    let reverted_level = headless
        .screen()
        .input_text("label:Level")?
        .unwrap_or_default();
    assert_eq!(
        reverted_level, initial_level,
        "escape should revert draft to initial value"
    );

    // 2. Edit and submit with Enter: commits change
    headless.clear("label:Level")?;
    headless.type_text("label:Level", "25")?;
    headless.submit("label:Level")?;
    headless.wait_for("text:/The change was applied/")?;

    let committed_level = headless
        .screen()
        .input_text("label:Level")?
        .unwrap_or_default();
    assert_eq!(committed_level, "25", "submitted value should be committed");

    Ok(())
}

#[test]
fn scenario_catalog_picker_search_and_dismiss() -> Result<(), String> {
    let _app = IsolatedApp::new("en-US", "dark", WorkspaceMode::AutoLoad);
    let mut headless = start_headless();

    headless.wait_for("Character Roster")?;

    // Open Combat Arts and open skill picker
    headless.press("role:tab[Combat Arts]")?;
    headless.wait_for("Combat arts & skills")?;
    headless.press("role:button[Add…] >> nth=0")?;
    support::open_skill_picker(&mut headless)?;

    // Filter skills using catalog search input
    headless.type_text("label:Search skill name or id", "0xCD7E6704")?;
    headless.wait_for("role:button >> text:/0xCD7E6704/")?;

    // Dismiss picker dialog with Cancel
    headless.press("role:button[Cancel] >> nth=0")?;
    headless.wait_for_gone("Search skill name or id", Duration::from_secs(3))?;

    Ok(())
}
