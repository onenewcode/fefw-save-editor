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

#[test]
fn history_filter_and_order_survive_a_tab_switch() -> Result<(), String> {
    let (_app, mut headless) = open_history_with_versions()?;

    let row_y = |headless: &nsh_testing::Headless, label: &str| -> Result<f32, String> {
        headless
            .screen()
            .layout_nodes()
            .iter()
            .find(|node| {
                node.text
                    .as_ref()
                    .is_some_and(|text| text.text.visible_text().trim() == label)
            })
            .map(|node| node.bounds.origin.y.0)
            .ok_or_else(|| format!("no {label} row"))
    };

    // The catalog lists every saved version newest first: #4 above #1.
    assert!(headless.screen().matches(r"text:/Version #2 \(Saved\)/")?);
    assert!(
        row_y(&headless, "Version #4 (Saved)")?
            < row_y(&headless, "Version #1 (Initial baseline)")?,
        "the default order must list the newest version first"
    );
    headless.press("role:button[/Sort: Newest First/]")?;
    headless.wait_for("role:button[/Sort: Oldest First/]")?;
    assert!(
        row_y(&headless, "Version #1 (Initial baseline)")?
            < row_y(&headless, "Version #4 (Saved)")?,
        "switching the order must reverse the rendered rows, not just the button label"
    );

    // "3" matches only the version number: #2 disappears while #3 stays.
    headless.type_text("Filter versions…", "3")?;
    headless.wait_for_gone(
        r"text:/Version #2 \(Saved\)/",
        std::time::Duration::from_secs(3),
    )?;
    headless.wait_for(r"text:/Version #3 \(Saved\)/")?;

    headless.press("role:button[Studio]")?;
    headless.wait_for("label:Level")?;
    headless.press("role:button[History]")?;
    headless.wait_for("Version History Catalog")?;

    assert_eq!(
        headless.screen().input_text("Filter versions…")?,
        Some("3"),
        "the history filter must survive a tab switch instead of resetting the catalog"
    );
    assert!(
        headless
            .screen()
            .matches("role:button[/Sort: Oldest First/]")?,
        "the history order must survive a tab switch"
    );
    assert!(
        !headless.screen().matches(r"text:/Version #2 \(Saved\)/")?,
        "the restored filter must still narrow the list after the switch"
    );
    assert!(
        headless.screen().matches(r"text:/Version #3 \(Saved\)/")?,
        "the restored filter must keep the matching row instead of hiding every row"
    );
    Ok(())
}

#[test]
fn history_recycle_bin_scope_survives_a_tab_switch() -> Result<(), String> {
    let (_app, mut headless) = open_history_with_versions()?;

    // Trash a version so the recycle bin has content of its own; the first row is the protected
    // current version, so its button is disabled and the second row is the one to trash.
    headless.press("role:button[Move to Trash] >> nth=1")?;
    headless.wait_for("text:/moved to the recycle bin/")?;
    headless.press("role:button[View Recycle Bin]")?;
    headless.wait_for("role:button[View Active Versions]")?;
    headless.wait_for(r"text:/Version #3 \(Saved\)/")?;

    headless.press("role:button[Studio]")?;
    headless.wait_for("label:Level")?;
    headless.press("role:button[History]")?;
    headless.wait_for("Version History Catalog")?;

    // The scope is page state: coming back must still show the recycle bin, not the catalog.
    headless.wait_for("role:button[View Active Versions]")?;
    assert!(
        headless.screen().matches(r"text:/Version #3 \(Saved\)/")?,
        "returning to History must keep showing the trashed version"
    );
    headless.press("role:button[View Active Versions]")?;
    headless.wait_for("role:button[View Recycle Bin]")?;
    assert!(
        !headless.screen().matches(r"text:/Version #3 \(Saved\)/")?,
        "switching back to active versions must hide the trashed version"
    );
    Ok(())
}
