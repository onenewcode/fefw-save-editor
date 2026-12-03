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
    headless.answer_dialogs_myself();

    headless.wait_for("Character Roster")?;
    set_level(&mut headless, "17")?;
    support::select_next_file(&mut headless)?;
    set_level(&mut headless, "18")?;
    headless.press("role:button[/Changes/]")?;
    headless.wait_for("Pending Changes")?;
    headless.wait_for("role:button[Discard Field] >> nth=0")?;

    headless.press("role:button[Discard Field] >> nth=0")?;
    support::answer_confirmation(&mut headless, "Discard This Change?", "Discard Field")?;
    headless.wait_for("text:/Pending changes were discarded/")?;
    headless.wait_for("role:button[/Discard Changes in/] >> nth=0")?;
    headless.press("role:button[/Discard Changes in/] >> nth=0")?;
    assert_eq!(
        headless
            .pending_dialog()
            .and_then(|dialog| dialog.title.as_deref()),
        Some("Discard Changes in This File?")
    );
    headless.answer_dialog(nsh_testing::DialogAnswer::Press(
        "Discard File Changes".to_owned(),
    ))?;
    headless.wait_for("No Pending Changes")?;

    headless.press("role:button[Units]")?;
    set_level(&mut headless, "19")?;
    support::select_next_file(&mut headless)?;
    set_level(&mut headless, "20")?;
    headless.press("role:button[/Changes/]")?;
    headless.wait_for("Pending Changes")?;
    headless.press("role:button[Discard All]")?;
    assert_eq!(
        headless
            .pending_dialog()
            .and_then(|dialog| dialog.title.as_deref()),
        Some("Discard Every Pending Change?")
    );
    headless.answer_dialog(nsh_testing::DialogAnswer::Press(
        "Discard All Changes".to_owned(),
    ))?;
    headless.wait_for("text:/Pending changes were discarded/")?;
    headless.wait_for("No Pending Changes")?;
    Ok(())
}

#[test]
fn skill_preview_does_not_enter_pending_changes() -> Result<(), String> {
    let app = IsolatedApp::new("en-US", "dark", WorkspaceMode::AutoLoad).with_verified_catalog();
    let mut headless = start_headless();
    headless.press("role:tab[Skills]")?;
    headless.wait_for("Combat arts & skills")?;
    headless.press("id:unit-skills-arts >> role:button[Add]")?;
    support::open_skill_picker(&mut headless)?;
    headless.type_text("label:Search skill name", "0xCD7E6704")?;
    headless.wait_for("id:skill-option-0")?;
    headless.press("id:skill-option-0")?;
    headless.wait_for("role:button[/^Apply/]")?;
    assert!(
        headless.screen().enabled("role:button[/^Apply/]")?,
        "a learned-list add is a format-safe write and must be applicable"
    );
    headless.press("role:button[Cancel] >> nth=0")?;
    headless.wait_for_gone("Search skill name", std::time::Duration::from_secs(3))?;

    // Previewing the replacement must not create a domain diff or an untracked payload write.
    assert!(
        !headless.screen().matches("id:commit-dock")?,
        "a preview-only skill interaction must leave the workspace clean"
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
        "previewing left the edited id in the working copy"
    );
    Ok(())
}
