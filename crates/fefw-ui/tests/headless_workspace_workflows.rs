//! Cross-platform headless workspace loading, navigation, refresh, and close flows.

mod support;

use std::fs;

use support::{IsolatedApp, WorkspaceMode, start_headless};

#[test]
fn folder_dialog_rejects_invalid_paths_and_loads_a_valid_folder() -> Result<(), String> {
    let app = IsolatedApp::new("en-US", "dark", WorkspaceMode::Available);
    let mut headless = start_headless();

    headless.wait_for("No Save File Loaded")?;
    headless.press("role:button[/Open Game Folder/]")?;
    headless.wait_for("Open Save Folder")?;
    headless.type_text("label:Folder path", "/path/that/does/not/exist")?;
    headless.submit("label:Folder path")?;
    headless.wait_for("Enter the path to an existing folder.")?;

    headless.back()?;
    headless.wait_for_gone("Open Save Folder", std::time::Duration::from_secs(1))?;
    headless.press("role:button[/Open Game Folder/]")?;
    headless.clear("label:Folder path")?;
    headless.type_text(
        "label:Folder path",
        app.workspace()
            .expect("synthetic workspace")
            .to_str()
            .expect("UTF-8 workspace"),
    )?;
    headless.press("role:button[Open Folder]")?;
    headless.wait_for("Unit Studio")?;
    Ok(())
}

#[test]
fn dynamic_file_refresh_and_previous_next_navigation_are_accessible() -> Result<(), String> {
    let app = IsolatedApp::new("en-US", "dark", WorkspaceMode::AutoLoad);
    let workspace = app.workspace().expect("synthetic workspace");
    let mut headless = start_headless();

    headless.wait_for("Unit Studio")?;
    headless.wait_for("role:button[Next File]")?;
    headless.press("role:button[Next File]")?;
    assert!(
        headless
            .screen()
            .texts()
            .iter()
            .any(|text| text.contains("(2/4)"))
    );
    headless.wait_for("File: Chapter_One")?;
    headless.press("role:button[Previous File]")?;
    assert!(
        headless
            .screen()
            .texts()
            .iter()
            .any(|text| text.contains("(1/4)"))
    );
    headless.wait_for("File: Auto")?;

    fs::write(
        workspace.join("Dynamic_Chapter"),
        support::synthetic_save_bytes(),
    )
    .map_err(|error| error.to_string())?;
    headless.press("role:button[Refresh Files]")?;
    headless.wait_for("text:/Save folder refreshed/")?;
    headless.press("role:button[Files]")?;
    headless.wait_for("Workspace Files Registry")?;
    headless.wait_for("Dynamic_Chapter")?;
    Ok(())
}

#[test]
fn dirty_close_cancel_preserves_the_workspace_and_confirm_discards_it() -> Result<(), String> {
    let app = IsolatedApp::new("en-US", "dark", WorkspaceMode::AutoLoad);
    let mut headless = start_headless();

    headless.wait_for("Unit Studio")?;
    headless.clear("label:Level (1..99)")?;
    headless.type_text("label:Level (1..99)", "17")?;
    headless.submit("label:Level (1..99)")?;
    headless.wait_for("Unsaved Changes")?;

    headless.press("role:button[Close Save]")?;
    headless.wait_for("Discard Unsaved Changes?")?;
    headless.press("role:dialog[Discard Unsaved Changes?] >> role:button[Cancel] >> nth=0")?;
    headless.wait_for_gone(
        "Discard Unsaved Changes?",
        std::time::Duration::from_secs(1),
    )?;
    headless.wait_for("Unit Studio")?;
    assert!(app.workspace().expect("workspace").is_dir());

    headless.press("role:button[Close Save]")?;
    headless.press("role:dialog[Discard Unsaved Changes?] >> role:button[Discard & Close]")?;
    headless.wait_for("No Save File Loaded")?;
    Ok(())
}

#[test]
fn save_file_creates_a_version_and_reports_success() -> Result<(), String> {
    let app = IsolatedApp::new("en-US", "dark", WorkspaceMode::AutoLoad);
    let mut headless = start_headless();

    headless.wait_for("Unit Studio")?;
    headless.clear("label:Level (1..99)")?;
    headless.type_text("label:Level (1..99)", "17")?;
    headless.submit("label:Level (1..99)")?;
    headless.press("role:button[/Save File/]")?;
    headless.wait_for("role:button[Save File]")?;
    headless.wait_for("text:/version #2/")?;

    let saved = fefw_core::domain::SaveFile::from_bytes(
        fs::read(app.workspace().expect("workspace").join("Auto"))
            .map_err(|error| error.to_string())?,
        None,
    )
    .map_err(|error| error.to_string())?;
    let level = saved.unit_at(0).map_err(|error| error.to_string())?.level;
    assert_eq!(level, 17);
    Ok(())
}
