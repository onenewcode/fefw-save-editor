//! Cross-platform headless version-history workflows: list, compare, restore, export, delete.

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
fn history_compare_restore_and_export_are_operational() -> Result<(), String> {
    let (app, mut headless) = open_history_with_versions()?;

    headless.press("role:button[Compare] >> nth=0")?;
    headless.wait_for("Version Comparison")?;
    headless.press("role:button[← Back to Versions]")?;
    headless.wait_for("Version History Catalog")?;

    // Rows are newest first, so the second Restore belongs to version #3.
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
fn deleting_a_version_removes_it_from_the_catalog() -> Result<(), String> {
    let (_app, mut headless) = open_history_with_versions()?;

    headless.press("role:button[Delete…] >> nth=0")?;
    headless.press("role:button[Confirm delete]")?;
    headless.wait_for("text:/Version #3 deleted/")?;
    headless.wait_for_gone(
        r"text:/Version #3 \(Saved\)/",
        std::time::Duration::from_secs(3),
    )?;
    assert!(
        headless.screen().matches(r"text:/Version #4 \(Saved\)/")?,
        "the current version stays listed after a sibling is deleted"
    );
    Ok(())
}

#[test]
fn restore_is_blocked_with_reason_when_an_inactive_file_has_a_draft() -> Result<(), String> {
    let (_app, mut headless) = open_history_with_versions()?;

    headless.press("role:button[Studio]")?;
    headless.wait_for("label:Level")?;
    headless.press("label:Next File")?;
    headless.wait_for("text:/Chapter_One/")?;
    headless.clear("label:Level")?;
    headless.type_text("label:Level", "150")?;
    headless.press("label:Previous File")?;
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
    Ok(())
}
