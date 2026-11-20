//! Cross-platform headless workspace loading, navigation, refresh, and close flows.

mod support;

use std::fs;
use std::path::PathBuf;

use support::{IsolatedApp, WorkspaceMode, start_headless};

/// The in-app path entry is the fallback of [`system_folder_picker_loads_the_chosen_folder`]:
/// a headless platform has no file dialogs, so pressing the hero button opens it.
#[test]
fn folder_dialog_rejects_invalid_paths_and_loads_a_valid_folder() -> Result<(), String> {
    let app = IsolatedApp::new("en-US", "dark", WorkspaceMode::Available);
    let mut headless = start_headless();

    headless.wait_for("No Save File Loaded")?;
    headless.press("role:button[/Open (Game )?Folder/]")?;
    headless.wait_for("Open Save Folder")?;
    headless.type_text("label:Folder path", "/path/that/does/not/exist")?;
    headless.submit("label:Folder path")?;
    headless.wait_for("Enter the path to an existing folder.")?;

    headless.back()?;
    headless.wait_for_gone("Open Save Folder", std::time::Duration::from_secs(1))?;
    headless.press("role:button[/Open (Game )?Folder/]")?;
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
fn system_folder_picker_loads_the_chosen_folder() -> Result<(), String> {
    let app = IsolatedApp::new("en-US", "dark", WorkspaceMode::Available);
    let workspace = app.workspace().expect("synthetic workspace");
    let mut headless = start_headless();

    headless.wait_for("No Save File Loaded")?;
    // Behave like a desktop: the platform has a folder picker, and the user chooses the
    // workspace in it. The in-app path entry never shows.
    headless.on_pick_paths(vec![workspace.to_path_buf()])?;
    headless.press("role:button[/Open (Game )?Folder/]")?;
    headless.wait_for("Unit Studio")?;
    assert!(
        headless
            .screen()
            .file_requests()
            .iter()
            .any(|request| matches!(
                request,
                nsh_core::file_dialog::FileRequest::OpenDialog(dialog)
                    if dialog.kind == nsh_core::file_dialog::OpenDialogKind::Folders
            )),
        "the button asked the system for a folder"
    );
    Ok(())
}

#[test]
fn a_picked_folder_that_cannot_be_opened_returns_to_the_path_entry_with_its_error()
-> Result<(), String> {
    let _app = IsolatedApp::new("en-US", "dark", WorkspaceMode::Available);
    // The folder the picker returns may be gone by the time it is opened.
    let missing = PathBuf::from("/nonexistent-fefw-save-folder");
    let mut headless = start_headless();

    headless.wait_for("No Save File Loaded")?;
    headless.on_pick_paths(vec![missing.clone()])?;
    headless.press("role:button[/Open (Game )?Folder/]")?;
    // The picker's choice is kept and explained, so the user can correct it.
    headless.wait_for("Open Save Folder")?;
    headless.wait_for("The save folder could not be opened.")?;
    let shown_path = missing.display().to_string();
    assert_eq!(
        headless.screen().input_text("label:Folder path")?,
        Some(shown_path.as_str())
    );
    Ok(())
}

#[test]
fn cancelling_the_system_folder_picker_changes_nothing() -> Result<(), String> {
    let _app = IsolatedApp::new("en-US", "dark", WorkspaceMode::Available);
    let mut headless = start_headless();

    headless.wait_for("No Save File Loaded")?;
    headless.on_pick_paths(Vec::new())?;
    headless.press("role:button[/Open (Game )?Folder/]")?;
    headless.wait_for("No Save File Loaded")?;
    headless.wait_for_gone("Open Save Folder", std::time::Duration::from_millis(100))?;
    Ok(())
}

#[test]
fn a_failed_folder_switch_keeps_the_open_workspace_and_explains_why() -> Result<(), String> {
    let _app = IsolatedApp::new("en-US", "dark", WorkspaceMode::AutoLoad);
    let mut headless = start_headless();
    headless.wait_for("Unit Studio")?;

    // The folder the picker returns may be gone by the time it is opened.
    let missing = PathBuf::from("/nonexistent-fefw-save-folder");
    headless.on_pick_paths(vec![missing.clone()])?;
    headless.press("role:button[Open Folder]")?;
    headless.wait_for("Open Save Folder")?;
    headless.wait_for("The save folder could not be opened.")?;
    let shown_path = missing.display().to_string();
    assert_eq!(
        headless.screen().input_text("label:Folder path")?,
        Some(shown_path.as_str())
    );
    assert!(
        headless
            .screen()
            .file_requests()
            .iter()
            .any(|request| matches!(
                request,
                nsh_core::file_dialog::FileRequest::OpenDialog(dialog)
                    if dialog.kind == nsh_core::file_dialog::OpenDialogKind::Folders
            )),
        "the toolbar asked the system for a folder"
    );

    headless.press("role:dialog[Open Save Folder] >> role:button[Cancel] >> nth=0")?;
    headless.wait_for("File: Auto")?;
    Ok(())
}

#[test]
fn switching_folders_with_unsaved_work_confirms_then_opens_the_picker() -> Result<(), String> {
    let app = IsolatedApp::new("en-US", "dark", WorkspaceMode::AutoLoad);
    let workspace = app.workspace().expect("synthetic workspace").to_path_buf();
    let mut headless = start_headless();
    headless.wait_for("Unit Studio")?;
    headless.clear("label:Level")?;
    headless.type_text("label:Level", "17")?;

    headless.on_pick_paths(vec![workspace.clone()])?;
    headless.press("role:button[Open Folder]")?;
    headless.wait_for("Discard Unsaved Changes?")?;
    headless.press("role:button[Discard & Close]")?;
    headless.wait_for("File: Auto")?;
    let dialog = headless
        .screen()
        .file_requests()
        .iter()
        .find_map(|request| match request {
            nsh_core::file_dialog::FileRequest::OpenDialog(dialog) => Some(dialog),
            _ => None,
        })
        .expect("discarding continues into the system folder picker");
    assert_eq!(dialog.kind, nsh_core::file_dialog::OpenDialogKind::Folders);
    // The remembered folder starts the dialog where the work is.
    assert_eq!(dialog.directory.as_deref(), Some(workspace.as_path()));
    Ok(())
}

#[test]
fn dynamic_file_refresh_and_previous_next_navigation_are_accessible() -> Result<(), String> {
    let app = IsolatedApp::new("en-US", "dark", WorkspaceMode::AutoLoad);
    let _workspace = app.workspace().expect("synthetic workspace");
    let mut headless = start_headless();

    headless.wait_for("Unit Studio")?;
    headless.wait_for("label:Next File")?;
    headless.press("label:Next File")?;
    assert!(
        headless
            .screen()
            .texts()
            .iter()
            .any(|text| text.contains("(2/4)"))
    );
    headless.wait_for("File: Chapter_One")?;
    headless.press("label:Previous File")?;
    assert!(
        headless
            .screen()
            .texts()
            .iter()
            .any(|text| text.contains("(1/4)"))
    );
    headless.wait_for("File: Auto")?;

    Ok(())
}

#[test]
fn save_file_creates_a_version_and_reports_success() -> Result<(), String> {
    let app = IsolatedApp::new("en-US", "dark", WorkspaceMode::AutoLoad);
    let mut headless = start_headless();

    headless.wait_for("Unit Studio")?;
    headless.clear("label:Level")?;
    headless.type_text("label:Level", "17")?;
    headless.submit("label:Level")?;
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
