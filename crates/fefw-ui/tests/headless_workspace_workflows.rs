//! Cross-platform headless workspace loading, navigation, refresh, and close flows.

mod support;

use std::fs;
use std::path::PathBuf;
use std::time::Duration;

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
    headless.wait_for("Character Roster")?;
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
    headless.wait_for("Character Roster")?;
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
    headless.wait_for("Character Roster")?;

    // The folder the picker returns may be gone by the time it is opened.
    let missing = PathBuf::from("/nonexistent-fefw-save-folder");
    headless.on_pick_paths(vec![missing.clone()])?;
    headless.press("id:workspace-open-folder >> role:button")?;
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
    support::wait_slot(&mut headless, "Auto")?;
    Ok(())
}

#[test]
fn switching_folders_with_unsaved_work_confirms_then_opens_the_picker() -> Result<(), String> {
    let app = IsolatedApp::new("en-US", "dark", WorkspaceMode::AutoLoad);
    let workspace = app.workspace().expect("synthetic workspace").to_path_buf();
    let mut headless = start_headless();
    headless.wait_for("Character Roster")?;
    headless.clear("label:Level")?;
    headless.type_text("label:Level", "17")?;

    headless.on_pick_paths(vec![workspace.clone()])?;
    headless.answer_dialogs_myself();
    headless.press("id:workspace-open-folder >> role:button")?;
    support::answer_confirmation(&mut headless, "Change Save Folder?", "Choose Folder…")?;
    support::wait_slot(&mut headless, "Auto")?;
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

    headless.wait_for("Character Roster")?;
    assert!(
        !headless.screen().matches("label:Next File")?,
        "file switching must use the single document selector"
    );
    headless.press("role:combobox[Choose save slot]")?;
    headless.wait_for("role:listbox")?;
    headless.press("role:option[Chapter_One]")?;
    support::wait_slot(&mut headless, "Chapter_One")?;
    headless.press("role:combobox[Choose save slot]")?;
    headless.press("role:option[/^Auto/]")?;
    support::wait_slot(&mut headless, "Auto")?;

    Ok(())
}

#[test]
fn save_file_creates_a_version_and_reports_success() -> Result<(), String> {
    let app = IsolatedApp::new("en-US", "dark", WorkspaceMode::AutoLoad);
    let mut headless = start_headless();

    headless.wait_for("Character Roster")?;
    headless.clear("label:Level")?;
    headless.type_text("label:Level", "17")?;
    headless.submit("label:Level")?;
    headless.press("role:button[Save All]")?;
    headless.wait_for_gone("id:commit-dock", Duration::from_secs(3))?;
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

#[test]
fn slot_selector_jumps_directly_and_preserves_the_departing_draft() -> Result<(), String> {
    let _app = IsolatedApp::new("en-US", "dark", WorkspaceMode::AutoLoad);
    let mut headless = support::start_headless_desktop();
    headless.wait_for("label:Level")?;
    headless.clear("label:Level")?;
    headless.type_text("label:Level", "150")?;
    headless.press("role:combobox[Choose save slot]")?;
    headless.wait_for("role:listbox")?;
    headless.press("role:option[Chapter_Two]")?;
    support::wait_slot(&mut headless, "Chapter_Two")?;
    headless.press("role:button >> text:/^Changes/")?;
    headless.wait_for("text:/Auto.*Level/")?;
    headless.wait_for("text:/150/")?;
    headless.press("role:combobox[Choose save slot]")?;
    headless.press("role:option[/^Auto/]")?;
    headless.wait_for("label:Level")?;
    assert_eq!(headless.screen().input_text("label:Level")?, Some("150"));
    Ok(())
}

#[test]
fn cancelling_a_confirmed_folder_change_keeps_the_old_draft() -> Result<(), String> {
    let _app = IsolatedApp::new("en-US", "dark", WorkspaceMode::AutoLoad);
    let mut headless = start_headless();
    headless.wait_for("label:Level")?;
    headless.clear("label:Level")?;
    headless.type_text("label:Level", "150")?;
    headless.answer_dialogs_myself();
    headless.press("id:workspace-open-folder >> role:button")?;
    support::answer_confirmation(&mut headless, "Change Save Folder?", "Choose Folder…")?;
    headless.wait_for("role:dialog[Open Save Folder]")?;
    headless.press("role:dialog[Open Save Folder] >> role:button[Cancel]")?;
    headless.wait_for("label:Level")?;
    assert_eq!(headless.screen().input_text("label:Level")?, Some("150"));
    headless.press("role:button >> text:/^Changes/")?;
    headless.wait_for("text:/150/")?;
    Ok(())
}

#[test]
fn returning_to_an_editor_domain_remembers_the_last_section() -> Result<(), String> {
    let _app = IsolatedApp::new("en-US", "dark", WorkspaceMode::AutoLoad);
    let mut headless = start_headless();
    headless.wait_for("Character Roster")?;
    headless.press("role:button[Resources]")?;
    headless.wait_for("label:Gold Treasury")?;
    support::press_recovery_action(&mut headless, "History")?;
    headless.wait_for("Version History Catalog")?;
    headless.press("role:button[Resources]")?;
    headless.wait_for("label:Gold Treasury")?;
    assert!(!headless.screen().matches("label:Level")?);
    Ok(())
}

#[test]
fn failed_folder_replacement_retains_the_session_and_drafts() -> Result<(), String> {
    let app = IsolatedApp::new("en-US", "dark", WorkspaceMode::AutoLoad);
    let invalid = app.path().join("invalid-saves");
    fs::create_dir_all(&invalid).map_err(|error| error.to_string())?;
    let mut headless = start_headless();
    headless.wait_for("label:Level")?;
    headless.clear("label:Level")?;
    headless.type_text("label:Level", "150")?;
    headless.answer_dialogs_myself();
    headless.press("id:workspace-open-folder >> role:button")?;
    support::answer_confirmation(&mut headless, "Change Save Folder?", "Choose Folder…")?;
    headless.wait_for("role:dialog[Open Save Folder]")?;
    headless.clear("label:Folder path")?;
    headless.type_text("label:Folder path", &invalid.display().to_string())?;
    headless.submit("label:Folder path")?;
    headless.wait_for("The save folder could not be opened.")?;
    headless.press("role:dialog[Open Save Folder] >> role:button[Cancel]")?;
    headless.wait_for("label:Level")?;
    assert_eq!(headless.screen().input_text("label:Level")?, Some("150"));
    support::wait_slot(&mut headless, "Auto")?;
    Ok(())
}

#[test]
fn slot_selector_keyboard_dismissal_preserves_the_current_slot() -> Result<(), String> {
    let _app = IsolatedApp::new("en-US", "dark", WorkspaceMode::AutoLoad);
    let mut headless = support::start_headless_desktop();
    headless.wait_for("label:Level")?;
    // NSH restores the pre-popup focus after pointer activation. Enter by keyboard so
    // Escape returns to the trigger and Return can reopen it without another pointer act.
    headless.press_key("tab")?;
    headless.press_key("return")?;
    assert_eq!(
        headless
            .screen()
            .accessibility_state("role:combobox[Choose save slot]")?
            .expanded,
        Some(true),
        "keyboard activation opens the save-slot selector"
    );
    headless.wait_for("role:listbox")?;
    headless.press_key("down")?;
    headless.press_key("escape")?;
    headless.wait_for_gone("role:listbox", std::time::Duration::from_secs(3))?;
    support::wait_slot(&mut headless, "Auto")?;
    headless.press_key("return")?;
    headless.wait_for("role:listbox")?;
    headless.press_key("down")?;
    headless.press_key("return")?;
    support::wait_slot(&mut headless, "Chapter_One")?;
    Ok(())
}

#[test]
fn desktop_close_targets_the_editor_window_and_confirms_unsaved_drafts() -> Result<(), String> {
    let _app = IsolatedApp::new("en-US", "dark", WorkspaceMode::AutoLoad);
    let mut headless = support::start_headless_desktop();
    headless.answer_dialogs_myself();
    headless.wait_for("label:Level")?;
    assert_eq!(headless.window_ids()?, ["main"]);

    headless.clear("label:Level")?;
    headless.type_text("label:Level", "999")?;
    headless.submit("label:Level")?;
    assert!(!headless.screen().enabled("role:button[Save All]")?);
    headless.press_window_close("main")?;
    assert_eq!(
        headless
            .pending_dialog()
            .and_then(|dialog| dialog.title.as_deref()),
        Some("Discard Unsaved Changes?")
    );
    assert!(headless.window_state("main")?.is_some());
    support::answer_confirmation(&mut headless, "Discard Unsaved Changes?", "Cancel")?;
    assert!(headless.pending_dialog().is_none());
    assert!(headless.window_state("main")?.is_some());
    assert_eq!(headless.screen().input_text("label:Level")?, Some("999"));

    headless.press_window_close("main")?;
    support::answer_confirmation(&mut headless, "Discard Unsaved Changes?", "Discard & Close")?;
    assert!(
        headless.window_ids()?.is_empty(),
        "confirmation closes the editor window"
    );

    let mut clean = support::start_headless_desktop();
    clean.wait_for("label:Level")?;
    clean.press_window_close("main")?;
    assert!(
        clean.window_ids()?.is_empty(),
        "a clean editor closes immediately"
    );
    Ok(())
}

#[test]
fn read_only_file_selection_opens_inspection_and_disables_editor_commands() -> Result<(), String> {
    let app = IsolatedApp::new("en-US", "dark", WorkspaceMode::AutoLoad);
    fs::write(
        app.workspace().expect("workspace").join("notes.txt"),
        b"notes",
    )
    .map_err(|error| error.to_string())?;
    let mut headless = support::start_headless_desktop();
    headless.wait_for("Character Roster")?;
    headless.press("role:combobox[Choose save slot]")?;
    headless.wait_for("role:option[notes.txt · Read only]")?;
    headless.press("role:option[notes.txt · Read only]")?;
    headless.wait_for("File Details")?;
    assert!(!headless.screen().enabled("role:button[Units]")?);
    assert!(!headless.screen().matches("label:Level")?);
    Ok(())
}
