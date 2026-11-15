//! Cross-platform headless UI workflows for the real application root.

mod support;

use support::{IsolatedApp, WorkspaceMode, start_headless};

fn visible_text(headless: &nsh_testing::Headless) -> String {
    headless.screen().texts().join("\n")
}

#[test]
fn welcome_screen_is_rendered_headlessly() -> Result<(), String> {
    let app = IsolatedApp::new("en-US", "dark", WorkspaceMode::Available);
    let mut headless = start_headless();

    headless.wait_for("No Save File Loaded")?;
    headless.press("role:button >> text:/Open Game Folder/")?;
    headless.wait_for("Open Save Folder")?;
    assert!(headless.screen().matches("label:Folder path")?);
    headless.back()?;
    headless.wait_for_gone("Open Save Folder", std::time::Duration::from_secs(1))?;

    headless.press("role:button >> text:/Open Game Folder/")?;
    headless.type_text(
        "label:Folder path",
        app.workspace()
            .expect("synthetic workspace")
            .to_str()
            .expect("UTF-8 workspace"),
    )?;
    headless.submit("label:Folder path")?;
    headless.wait_for("Unit Studio")?;
    assert!(headless.screen().matches("text:/Characters/")?);
    assert!(app.path().join("app").is_dir());
    Ok(())
}

#[test]
fn workspace_navigation_and_settings_are_headless_accessible() -> Result<(), String> {
    let _app = IsolatedApp::new("en-US", "dark", WorkspaceMode::AutoLoad);
    let mut headless = start_headless();

    headless.wait_for("Unit Studio")?;
    let initial = visible_text(&headless);
    for retired in ["Undo", "Redo", "Open File"] {
        assert!(
            !initial.contains(retired),
            "retired application command remains visible: {retired}"
        );
    }

    headless.press("role:button[Files]")?;
    headless.wait_for("Workspace Files Registry")?;
    let files = visible_text(&headless);
    for managed in ["Auto", "Chapter_One", "Chapter_Two", "Route_Ism"] {
        assert!(
            files.contains(managed),
            "managed file is missing: {managed}"
        );
    }
    assert!(files.contains("Global"));
    assert!(files.contains("Excluded"));
    assert!(!files.contains("Auto.bak"));

    headless.press("role:button[Studio]")?;
    headless.wait_for("Characters & Unit Studio")?;
    headless.press("role:button[Convoy Storage]")?;
    headless.wait_for("Convoy Storage Warehouse")?;
    headless.press("role:button[Treasury & Rules]")?;
    headless.wait_for("Treasury, Rules & Progression")?;
    headless.press("role:button[Support Matrix]")?;
    headless.wait_for("Social Relationship Matrix")?;
    headless.press("role:button[Flag Registry]")?;
    headless.wait_for("Game Flag Registry")?;

    headless.press("role:button[History]")?;
    headless.wait_for("Version History Catalog")?;
    headless.press("role:button[Recovery]")?;
    headless.wait_for("Crash Recovery")?;
    headless.wait_for("Transactions Are Consistent")?;

    headless.press("role:button[Settings]")?;
    headless.wait_for("role:dialog[Settings]")?;
    headless.wait_for("Appearance")?;
    headless.press("role:dialog[Settings] >> role:radio[Light]")?;
    assert!(
        headless
            .screen()
            .selected("role:dialog[Settings] >> role:radio[Light]")?,
        "theme radio did not expose its selected state"
    );
    headless.press("role:dialog[Settings] >> role:radio[ZH Simplified Chinese]")?;
    headless.wait_for("偏好设置")?;
    headless.press("role:radio[EN 英语]")?;
    headless.wait_for("Settings")?;
    headless.press("role:button[Close] >> nth=1")?;
    headless.wait_for_gone("role:dialog[Settings]", std::time::Duration::from_secs(1))?;
    Ok(())
}
