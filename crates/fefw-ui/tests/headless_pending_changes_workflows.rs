//! Cross-platform headless scoped-discard workflows.

mod support;

use support::{IsolatedApp, WorkspaceMode, start_headless};

fn set_level(headless: &mut nsh_testing::Headless, level: &str) -> Result<(), String> {
    headless.clear("label:Level (1..99)")?;
    headless.type_text("label:Level (1..99)", level)?;
    headless.submit("label:Level (1..99)")?;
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
    headless.wait_for("No Pending Changes")?;

    headless.press("role:button[Studio]")?;
    set_level(&mut headless, "19")?;
    headless.press("role:button[Next File]")?;
    set_level(&mut headless, "20")?;
    headless.press("role:button[/Changes/]")?;
    headless.wait_for("Pending Changes")?;
    headless.press("role:button[Discard All]")?;
    headless.wait_for("text:/Pending changes were discarded/")?;
    headless.wait_for("No Pending Changes")?;
    Ok(())
}
