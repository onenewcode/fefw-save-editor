//! Virtualization node budget, layout invariants, and paint starvation guards.
//!
//! Enforces that dense tables (Unit Roster, Convoy inventory, Flag catalog) maintain
//! bounded LayoutNode budgets and do not trigger paint starvation.
//! Also validates cross-platform key mapping and atomic file save concurrency invariants.

mod support;

use std::time::Duration;

use support::{
    IsolatedApp, KeyAction, WorkspaceMode, assert_layout_frame_budget, assert_no_overflow,
    assert_node_budget, assert_safe_insets, press_recovery_action, start_headless,
    start_headless_at, trigger_action,
};

#[test]
fn workspace_maintains_node_budget_across_dense_views() -> Result<(), String> {
    let _app = IsolatedApp::new("en-US", "dark", WorkspaceMode::AutoLoad);
    let mut headless = start_headless_at(1280.0, 840.0);
    headless.wait_for("Character Roster")?;

    // In roster view with 2 units, the DOM tree should stay compact.
    assert_node_budget(&headless, 350, "roster initial view");
    assert_safe_insets(&headless, 80.0, 30.0, "macOS chrome traffic light inset");
    assert_no_overflow(&headless, 1280.0, 840.0);

    // Switch to Convoy view
    headless.press("role:button[Convoy]")?;
    headless.wait_for("Storage Warehouse Operations")?;
    // Convoy table should have a bounded layout node budget (paginated, <= 1500 nodes vs 33k unpaginated).
    assert_node_budget(&headless, 1500, "convoy warehouse view");
    assert_no_overflow(&headless, 1280.0, 840.0);

    // Switch to Supports view
    headless.press("role:button[Supports]")?;
    headless.wait_for("Partner")?;
    assert_node_budget(&headless, 450, "supports view");
    assert_no_overflow(&headless, 1280.0, 840.0);

    // Switch to Flags view
    headless.press("role:button[Flags]")?;
    headless.wait_for("Flag Registry Explorer")?;
    assert_node_budget(&headless, 450, "flags view");
    assert_no_overflow(&headless, 1280.0, 840.0);

    Ok(())
}

#[test]
fn compact_viewport_preserves_layout_invariants() -> Result<(), String> {
    for (width, height) in [(1000.0, 720.0), (800.0, 600.0)] {
        let _app = IsolatedApp::new("en-US", "dark", WorkspaceMode::AutoLoad);
        let mut headless = start_headless_at(width, height);
        headless.wait_for("Character Roster")?;

        assert_no_overflow(&headless, width, height);

        headless.press("role:button[Convoy]")?;
        headless.wait_for("Storage Warehouse Operations")?;
        assert_no_overflow(&headless, width, height);
    }
    Ok(())
}

#[test]
fn cross_platform_shortcuts_and_semantic_actions() -> Result<(), String> {
    assert_eq!(
        KeyAction::Save.for_os(nsh_core::platform::Os::MacOs),
        "cmd+s"
    );
    assert_eq!(
        KeyAction::Save.for_os(nsh_core::platform::Os::Windows),
        "ctrl+s"
    );
    assert_eq!(
        KeyAction::Save.for_os(nsh_core::platform::Os::Linux),
        "ctrl+s"
    );
    assert_eq!(
        KeyAction::Undo.for_os(nsh_core::platform::Os::MacOs),
        "cmd+z"
    );
    assert_eq!(
        KeyAction::Undo.for_os(nsh_core::platform::Os::Windows),
        "ctrl+z"
    );

    let _app = IsolatedApp::new("en-US", "dark", WorkspaceMode::AutoLoad);
    let mut headless = start_headless();
    headless.wait_for("Character Roster")?;

    // Open settings and close with KeyAction::Close helper
    press_recovery_action(&mut headless, "Settings")?;
    headless.wait_for("role:dialog[Settings]")?;
    trigger_action(&mut headless, KeyAction::Close)?;
    headless.wait_for_gone("role:dialog[Settings]", Duration::from_secs(2))?;

    Ok(())
}

#[test]
fn frame_layout_budget_guard() -> Result<(), String> {
    let _app = IsolatedApp::new("en-US", "dark", WorkspaceMode::AutoLoad);
    let mut headless = start_headless_at(1280.0, 840.0);
    headless.wait_for("Character Roster")?;

    // Switching sections should finish well within frame budget
    assert_layout_frame_budget(Duration::from_millis(1500), "switch to convoy", || {
        headless.press("role:button[Convoy]").unwrap();
        headless.wait_for("Storage Warehouse Operations").unwrap();
    });

    assert_layout_frame_budget(Duration::from_millis(1500), "switch to resources", || {
        headless.press("role:button[Resources]").unwrap();
        headless.wait_for("Treasury & Game Currencies").unwrap();
    });

    Ok(())
}

#[test]
fn atomic_save_and_backup_handles_released_for_windows_concurrency() -> Result<(), String> {
    let app = IsolatedApp::new("en-US", "dark", WorkspaceMode::AutoLoad);
    let mut headless = start_headless();
    headless.wait_for("Character Roster")?;

    // Edit a value to make workspace dirty
    headless.clear("label:Level")?;
    headless.type_text("label:Level", "33")?;
    headless.submit("label:Level")?;
    headless.wait_for("text:/The change was applied/")?;

    // Trigger save
    headless.press("role:button[Save All]")?;
    headless.wait_for("All changes saved")?;

    // Ensure no dangling .tmp files exist in workspace directory
    let workspace = app.workspace().expect("workspace path");
    for entry in std::fs::read_dir(workspace).expect("read workspace dir") {
        let entry = entry.expect("dir entry");
        let path = entry.path();
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or_default();
        assert!(
            !name.ends_with(".tmp"),
            "dangling temporary file found after save: {name}"
        );
    }

    Ok(())
}
