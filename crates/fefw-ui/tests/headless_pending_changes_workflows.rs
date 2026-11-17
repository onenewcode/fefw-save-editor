//! Cross-platform headless scoped-discard workflows.

mod support;

use support::{IsolatedApp, WorkspaceMode, start_headless};

fn set_level(headless: &mut nsh_testing::Headless, level: &str) -> Result<(), String> {
    headless.clear("label:Level")?;
    headless.type_text("label:Level", level)?;
    headless.submit("label:Level")?;
    headless.wait_for("text:/The change was applied/")
}

#[test]
fn field_document_and_workspace_discard_are_operational() -> Result<(), String> {
    let _app = IsolatedApp::new("en-US", "dark", WorkspaceMode::AutoLoad);
    let mut headless = start_headless();

    headless.wait_for("Unit Studio")?;
    set_level(&mut headless, "17")?;
    headless.press("role:button[Next File]")?;
    set_level(&mut headless, "18")?;
    headless.press("role:button[/Changes/]")?;
    headless.wait_for("Pending Changes")?;
    headless.wait_for("role:button[Discard Field] >> nth=0")?;

    headless.press("role:button[Discard Field] >> nth=0")?;
    headless.wait_for("text:/Pending changes were discarded/")?;
    headless.wait_for("role:button[/Discard Changes in/] >> nth=0")?;
    headless.press("role:button[/Discard Changes in/] >> nth=0")?;
    headless.wait_for("No Pending Changes in This File")?;

    headless.press("role:button[Studio]")?;
    set_level(&mut headless, "19")?;
    headless.press("role:button[Next File]")?;
    set_level(&mut headless, "20")?;
    headless.press("role:button[/Changes/]")?;
    headless.wait_for("Pending Changes")?;
    headless.press("role:button[Discard All]")?;
    headless.wait_for("text:/Pending changes were discarded/")?;
    headless.wait_for("No Pending Changes in This File")?;
    Ok(())
}

#[test]
fn skill_edit_enters_pending_changes_and_can_be_discarded() -> Result<(), String> {
    let app = IsolatedApp::new("en-US", "dark", WorkspaceMode::AutoLoad);
    let mut headless = start_headless();
    headless.wait_for("Combat arts & skills")?;
    headless.press("role:button[Change…] >> nth=0")?;
    headless.wait_for("Search skill name or id")?;
    headless.type_text("label:Search skill name or id", "Battle")?;
    headless.wait_for("role:button >> text:/Battle Blow/ >> nth=0")?;
    headless.press("role:button >> text:/Battle Blow/ >> nth=0")?;
    headless.wait_for("text:/Skill entry updated/")?;

    // The edit must be a tracked pending change, not an untracked payload write.
    headless.press("role:button[/^Changes/]")?;
    headless.wait_for("Pending Changes")?;
    let pending = headless.screen().texts().join("\n");
    assert!(
        pending.contains("Skills"),
        "a skill edit does not appear in the pending change list: {pending}"
    );

    // Discarding the workspace scope must restore the stored id.
    headless.press("role:button >> text:/Discard/ >> nth=0")?;
    let after = headless.screen().texts().join("\n");
    assert!(
        !after.contains("Skills"),
        "the discarded skill edit still appears as pending: {after}"
    );
    let saved = fefw_core::domain::SaveFile::from_file(
        app.workspace().expect("synthetic workspace").join("Auto"),
    )
    .map_err(|error| error.to_string())?;
    let unit = saved.unit_at(0).map_err(|error| error.to_string())?;
    assert_eq!(
        unit.skill_lists
            .first()
            .and_then(|list| list.first())
            .copied(),
        Some(0xCD7E_6704),
        "discarding left the edited id in the working copy"
    );
    Ok(())
}
