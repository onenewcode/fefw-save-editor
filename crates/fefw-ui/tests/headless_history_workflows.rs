//! Cross-platform headless version-history management workflows.

mod support;

use std::fs;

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
    headless.press("role:button[/Save File/]")?;
    headless.wait_for(&format!("text:/version #{version}/"))
}

fn open_history_with_versions() -> Result<(IsolatedApp, nsh_testing::Headless), String> {
    let app = IsolatedApp::new("en-US", "dark", WorkspaceMode::AutoLoad);
    let mut headless = start_headless();
    headless.wait_for("Unit Studio")?;
    save_level(&mut headless, "17", 2)?;
    save_level(&mut headless, "18", 3)?;
    save_level(&mut headless, "19", 4)?;
    headless.press("role:button[History]")?;
    headless.wait_for("Version History Catalog")?;
    Ok((app, headless))
}

#[test]
fn history_note_compare_restore_export_and_preview_are_operational() -> Result<(), String> {
    let (app, mut headless) = open_history_with_versions()?;

    headless.press("role:button[Add note…] >> nth=0")?;
    headless.wait_for("role:dialog")?;
    headless.type_text("label:Version Note", "Chapter checkpoint")?;
    headless.press("role:button[/Save note/]")?;
    headless.wait_until(
        "the note save to finish",
        std::time::Duration::from_secs(5),
        |screen| {
            screen
                .enabled("role:dialog >> role:button[Done]")
                .unwrap_or(false)
        },
    )?;
    headless.press("role:dialog >> role:button[Done]")?;
    headless.wait_for("Version History Catalog")?;
    headless.wait_for("text:/Chapter checkpoint/")?;

    headless.press("role:button[Compare] >> nth=0")?;
    headless.wait_for("Version Comparison")?;
    headless.press("role:button[← Back to Versions]")?;
    headless.wait_for("Version History Catalog")?;

    headless.press("role:button[Restore] >> nth=1")?;
    headless.wait_for("Restore Version Preview")?;
    headless.wait_for("Confirm Restore #3")?;
    headless.press("role:button[Confirm Restore #3]")?;
    headless.wait_for("text:/Restored version #5/")?;
    headless.wait_for("Version History Catalog")?;

    // The restored workspace must show the restored document and start clean.
    headless.press("role:button[Studio]")?;
    headless.wait_for("label:Level")?;
    assert_eq!(
        headless.screen().input_text("label:Level")?,
        Some("18"),
        "restoring version #3 must load its Level 18 document"
    );
    assert!(
        !headless.screen().matches("Unsaved Changes")?,
        "a successful restore must leave the workspace clean"
    );
    headless.press("role:button[History]")?;
    headless.wait_for("Version History Catalog")?;

    headless.press("role:button[Export…] >> nth=0")?;
    headless.wait_for("Export Managed Version Package")?;
    let export_root = app.path().join("exports");
    headless.type_text(
        "label:Destination folder",
        export_root.to_str().expect("UTF-8 export path"),
    )?;
    headless.press("role:button[Generate Export Package]")?;
    headless.wait_for("text:/The version package was exported/")?;
    let packages = fs::read_dir(&export_root)
        .map_err(|error| error.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| error.to_string())?;
    assert_eq!(
        packages.len(),
        1,
        "one immutable export package was expected"
    );
    Ok(())
}

#[test]
fn restore_is_blocked_with_reason_when_an_inactive_file_has_a_draft() -> Result<(), String> {
    let (_app, mut headless) = open_history_with_versions()?;

    headless.press("role:button[Studio]")?;
    headless.wait_for("label:Level")?;
    headless.press("role:button >> text:/Next File/")?;
    headless.wait_for("text:/Chapter_One/")?;
    headless.clear("label:Level")?;
    headless.type_text("label:Level", "150")?;
    headless.press("role:button >> text:/Previous File/")?;
    headless.wait_for(r"text:/Auto \(1/4\)/")?;

    headless.press("role:button[History]")?;
    headless.wait_for("Version History Catalog")?;
    headless.press("role:button[Restore] >> nth=1")?;
    headless.wait_for("Restore Version Preview")?;
    headless.press("role:button[Confirm Restore #3]")?;
    headless.wait_for("text:/Resolve or discard pending changes/")?;
    assert!(
        !headless.screen().matches("text:/Restored version/")?,
        "a dirty workspace must not restore a version"
    );
    Ok(())
}

#[test]
fn history_batch_trash_restore_and_permanent_purge_are_operational() -> Result<(), String> {
    let (_app, mut headless) = open_history_with_versions()?;

    headless.press("role:button[Select version #3]")?;
    headless.press("role:button[Select version #2]")?;
    headless.wait_for("2 selected")?;
    headless.press("role:button[Move Selected to Recycle Bin]")?;
    headless.wait_for("text:/Moved 2 version\\(s\\) to the recycle bin/")?;

    headless.press("role:button[View Recycle Bin]")?;
    headless.wait_for("role:button[View Active Versions]")?;
    headless.press("role:button[Select version #3]")?;
    headless.press("role:button[Select version #2]")?;
    headless.wait_for("2 selected")?;
    headless.press("role:button[Restore Selected to Active]")?;
    headless.wait_for("text:/Restored 2 version\\(s\\) to active history/")?;
    headless.wait_for_gone("2 selected", std::time::Duration::from_secs(1))?;

    headless.press("role:button[View Active Versions]")?;
    headless.wait_for("Version History Catalog")?;
    headless.press("role:button[Select version #3]")?;
    headless.press("role:button[Move Selected to Recycle Bin]")?;
    headless.wait_for("text:/Moved 1 version\\(s\\) to the recycle bin/")?;

    headless.press("role:button[View Recycle Bin]")?;
    headless.wait_for("role:button[View Active Versions]")?;
    headless.press("role:button[Permanent Purge…] >> nth=0")?;
    headless.wait_for("Permanent Version Purge Preview")?;
    headless.press("role:button[Permanently Purge Version & Run GC]")?;
    headless.wait_for("text:/The version was permanently purged/")?;
    headless.wait_for("Recycle bin is empty. No trashed versions.")?;
    Ok(())
}
