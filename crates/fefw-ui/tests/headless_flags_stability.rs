mod support;

use std::time::Duration;

use fefw_core::domain::SaveFile;
use support::{IsolatedApp, WorkspaceMode, start_headless_desktop};

fn fixture() -> Result<IsolatedApp, String> {
    let fixture = IsolatedApp::new("en-US", "dark", WorkspaceMode::AutoLoad);
    let path = fixture
        .workspace()
        .expect("synthetic workspace")
        .join("Auto");
    let mut save = SaveFile::from_file(&path).map_err(|error| error.to_string())?;
    save.set_flag(0x10, 1).map_err(|error| error.to_string())?;
    save.save_atomic(&path, 3)
        .map_err(|error| error.to_string())?;
    Ok(fixture)
}

#[test]
fn flag_direction_changes_keep_the_focused_native_action() -> Result<(), String> {
    let _fixture = fixture()?;
    let mut app = start_headless_desktop();
    app.wait_for("role:button[Flags]")?;
    app.press("role:button[Flags]")?;
    app.type_text("Search flag name…", "0x00000010")?;
    app.wait_for("role:button[Set off]")?;
    let action = app
        .screen()
        .press_target("role:button[Set off]")?
        .expect("verified boolean has an enabled action");
    for _ in 0..9 {
        app.press_key("tab")?;
    }
    app.press_key("enter")?;
    app.wait_for("role:button[Set on]")?;
    assert_eq!(
        app.screen().press_target("role:button[Set on]")?,
        Some(action)
    );
    app.press_key("space")?;
    app.wait_for("role:button[Set off]")?;
    assert_eq!(
        app.screen().press_target("role:button[Set off]")?,
        Some(action)
    );
    assert!(!app.screen().matches("id:commit-dock")?);
    Ok(())
}

#[test]
fn translating_flags_keeps_actions_and_metadata_triggers_mounted() -> Result<(), String> {
    let _fixture = fixture()?;
    let mut app = start_headless_desktop();
    app.wait_for("role:button[Flags]")?;
    app.press("role:button[Flags]")?;
    app.type_text("Search flag name…", "0x00000010")?;
    app.wait_for("role:button[Set off]")?;
    let action = app.screen().press_target("role:button[Set off]")?;
    let details = app.screen().press_target("role:button[Details]")?;
    assert!(action.is_some() && details.is_some());
    app.press("id:open-settings >> role:button")?;
    app.wait_for("role:dialog[Settings]")?;
    support::select_setting(&mut app, "language", "简体中文")?;
    app.wait_for("role:dialog[设置]")?;
    app.press_key("escape")?;
    app.wait_for_gone("role:dialog[设置]", Duration::from_secs(2))?;
    app.wait_for("role:button[设为关闭]")?;
    assert_eq!(app.screen().press_target("role:button[设为关闭]")?, action);
    assert!(
        app.screen()
            .layout_nodes()
            .iter()
            .any(|node| Some(node.id) == details)
    );
    app.press(&format!(
        "view:{}",
        details.expect("metadata trigger exists")
    ))?;
    app.wait_for("text:旗标技术详情")?;
    Ok(())
}

#[test]
fn convoy_row_and_menu_keep_identity_when_labels_translate() -> Result<(), String> {
    let _fixture = IsolatedApp::new("en-US", "dark", WorkspaceMode::AutoLoad);
    let mut app = start_headless_desktop();
    app.wait_for("Character Roster")?;
    app.press("role:button[Convoy]")?;
    app.wait_for("role:button[/^#1 /]")?;
    let row = app.screen().press_target("role:button[/^#1 /]")?;
    let menu = app.screen().press_target("role:button[Actions] >> nth=0")?;
    assert!(row.is_some() && menu.is_some());
    app.press("id:open-settings >> role:button")?;
    app.wait_for("role:dialog[Settings]")?;
    support::select_setting(&mut app, "language", "简体中文")?;
    app.wait_for("role:dialog[设置]")?;
    app.press_key("escape")?;
    app.wait_for_gone("role:dialog[设置]", Duration::from_secs(2))?;
    app.wait_for("role:button[操作] >> nth=0")?;
    assert_eq!(app.screen().press_target("role:button[/^#1 /]")?, row);
    assert_eq!(
        app.screen().press_target("role:button[操作] >> nth=0")?,
        menu
    );
    app.press("role:button[操作] >> nth=0")?;
    app.wait_for("role:menuitem[详情]")?;
    app.wait_for("role:menuitem[更换]")?;
    app.wait_for("role:menuitem[清空]")?;
    app.press("role:menuitem[详情]")?;
    app.wait_for("text:槽位详情")?;
    Ok(())
}
