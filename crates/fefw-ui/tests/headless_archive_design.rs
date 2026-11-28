mod support;

use std::time::Duration;

use nsh_core::prelude::*;
use nsh_testing::Headless;
use support::{IsolatedApp, WorkspaceMode, start_headless_desktop};

fn visible_list(app: &Headless, test_id: &str) {
    let nodes = app.screen().layout_nodes();
    let list = nodes
        .iter()
        .find(|node| node.test_id.as_deref() == Some(test_id))
        .expect("list is mounted");
    assert!(
        list.bounds.size.height.0 > 30.0,
        "{test_id} has a real viewport: {:?}",
        list.bounds
    );
    assert!(
        nodes.iter().any(|node| node.parent == list.id),
        "{test_id} mounts visible content"
    );
}

fn set_level(app: &mut Headless, level: &str) -> Result<(), String> {
    app.clear("label:Level")?;
    app.type_text("label:Level", level)?;
    app.submit("label:Level")?;
    app.wait_for("text:/The change was applied/")
}

#[test]
fn comparison_and_restore_show_their_file_rows_at_minimum_width() -> Result<(), String> {
    let _fixture = IsolatedApp::new("en-US", "light", WorkspaceMode::AutoLoad);
    let mut app = start_headless_desktop();
    app.wait_for("label:Level")?;
    for (level, version) in [("17", 2), ("18", 3)] {
        set_level(&mut app, level)?;
        app.press("role:button[Save All]")?;
        app.wait_for(&format!("text:/version #{version}/"))?;
    }
    app.press("role:button[History]")?;
    app.wait_for("role:button[/^Version #2 · /]")?;
    app.press("role:button[/^Version #2 · /]")?;
    app.press("role:button[Compare]")?;
    app.wait_for("id:history-comparison-rows >> text:Auto")?;
    assert_eq!(app.screen().count("text:Version Comparison")?, 1);
    app.set_viewport(Size::new(px(800.0), px(600.0)))?;
    visible_list(&app, "history-comparison-rows");
    app.wait_for("id:history-comparison-rows >> text:Auto")?;
    app.press("role:button[Back to Versions]")?;
    app.press("role:button[Restore]")?;
    app.wait_for("id:history-restore-rows >> text:Auto")?;
    visible_list(&app, "history-restore-rows");
    app.wait_for("role:button[/Restore Folder to Version/]")?;
    Ok(())
}

#[test]
fn change_groups_collapse_and_field_discard_requires_a_native_confirmation() -> Result<(), String> {
    let _fixture = IsolatedApp::new("en-US", "dark", WorkspaceMode::AutoLoad);
    let mut app = start_headless_desktop();
    app.answer_dialogs_myself();
    app.wait_for("label:Level")?;
    set_level(&mut app, "17")?;
    app.press("role:button[/^Changes/]")?;
    app.wait_for("role:button[Discard Field]")?;
    app.press("role:button[Auto]")?;
    app.wait_for_gone("role:button[Discard Field]", Duration::from_secs(2))?;
    assert!(!app.screen().selected("role:button[Auto]")?);
    app.press("role:button[Auto]")?;
    app.wait_for("role:button[Discard Field]")?;
    app.press("role:button[Discard Field]")?;
    support::answer_confirmation(&mut app, "Discard This Change?", "Cancel")?;
    app.wait_for("text:/Current: 17/")?;
    assert!(app.screen().enabled("role:button[Save All]")?);
    app.press("role:button[Discard Field]")?;
    support::answer_confirmation(&mut app, "Discard This Change?", "Discard Field")?;
    app.wait_for("No Pending Changes")?;
    assert!(!app.screen().matches("id:commit-dock")?);
    Ok(())
}

#[test]
fn file_details_prioritize_checksums_and_blocks_before_raw_bytes() -> Result<(), String> {
    let _fixture = IsolatedApp::new("en-US", "light", WorkspaceMode::AutoLoad);
    let mut app = start_headless_desktop();
    app.wait_for("label:Level")?;
    support::press_file_details(&mut app)?;
    app.wait_for("text:Header FNV-1a32: Valid")?;
    app.wait_for("text:Payload FNV-1 32: Valid")?;
    app.wait_for("id:file-details-blocks >> text:UnitPool")?;
    visible_list(&app, "file-details-blocks");
    assert!(!app.screen().matches("text:/^0000 /")?);
    app.press("role:button[Binary view]")?;
    app.wait_for("text:/^0000 /")?;
    app.press_key("escape")?;
    app.wait_for_gone("id:inspector-sheet", Duration::from_secs(2))?;
    Ok(())
}

#[test]
fn file_details_secondary_actions_remain_reachable_at_minimum_width() -> Result<(), String> {
    let _fixture = IsolatedApp::new("en-US", "dark", WorkspaceMode::AutoLoad);
    let mut app = start_headless_desktop();
    app.set_viewport(Size::new(px(800.0), px(600.0)))?;
    support::press_file_details(&mut app)?;
    app.wait_for("id:file-details-content")?;
    app.scroll("id:file-details-content", px(10_000.0))?;
    let nodes = app.screen().layout_nodes();
    let content = nodes
        .iter()
        .find(|node| node.test_id.as_deref() == Some("file-details-content"))
        .ok_or("file details content is mounted")?;
    let mut parent = content.parent;
    let viewport = loop {
        let node = nodes
            .iter()
            .find(|node| node.id == parent)
            .ok_or("details scroll viewport exists")?;
        if node.scroll.is_some() {
            break node;
        }
        parent = node.parent;
    };
    for label in ["Binary view", "Close"] {
        let selector = format!("id:file-details-content >> role:button[{label}]");
        let target = app
            .screen()
            .press_target(&selector)?
            .ok_or_else(|| format!("{label} is reachable"))?;
        let button = nodes
            .iter()
            .find(|node| node.id == target)
            .ok_or("details action geometry exists")?;
        support::assert_contained(
            label,
            &button.bounds,
            "details viewport",
            &viewport.bounds,
            "800×600 details actions",
        );
    }
    app.press("id:file-details-content >> role:button[Binary view]")?;
    app.wait_for("text:/^0000 /")?;
    app.scroll("id:file-details-content", px(10_000.0))?;
    app.press("id:file-details-content >> role:button[Close]")?;
    app.wait_for_gone("id:inspector-sheet", Duration::from_secs(2))?;
    app.wait_for("Workspace Files Registry")?;
    Ok(())
}

#[test]
fn welcome_five_long_recent_folders_remain_reachable_at_minimum_width() -> Result<(), String> {
    let fixture = IsolatedApp::new("en-US", "light", WorkspaceMode::Available);
    let mut recent_folders = Vec::new();
    for index in 0..5 {
        let folder = fixture
            .path()
            .join(format!("Recent_{index}_{}", "LongFolder".repeat(12)));
        std::fs::create_dir(&folder).map_err(|error| error.to_string())?;
        std::fs::copy(
            fixture.workspace().expect("fixture workspace").join("Auto"),
            folder.join("Auto"),
        )
        .map_err(|error| error.to_string())?;
        recent_folders.push(folder);
    }
    let config_path = fixture.app_dir().join("config.json");
    let mut config: fefw_ui::config::AppConfig =
        serde_json::from_slice(&std::fs::read(&config_path).map_err(|error| error.to_string())?)
            .map_err(|error| error.to_string())?;
    config.recent_folders = recent_folders;
    std::fs::write(
        config_path,
        serde_json::to_vec(&config).map_err(|error| error.to_string())?,
    )
    .map_err(|error| error.to_string())?;
    let mut app = start_headless_desktop();
    app.set_viewport(Size::new(px(800.0), px(600.0)))?;
    app.wait_for("role:button[Open Game Folder…]")?;
    app.wait_for("text:/Review changes before saving/")?;
    app.wait_until(
        "all recent summaries are available",
        Duration::from_secs(5),
        |screen| {
            screen
                .count("text:1 managed files · names and metadata checked only")
                .ok()
                == Some(5)
        },
    )?;
    support::assert_no_overflow(&app, 800.0, 600.0);
    app.scroll("id:welcome-scroll", px(10_000.0))?;
    let nodes = app.screen().layout_nodes();
    let viewport = nodes
        .iter()
        .find(|node| node.test_id.as_deref() == Some("welcome-scroll"))
        .ok_or("Welcome scroll viewport exists")?;
    let last_recent = nodes
        .iter()
        .find(|node| node.test_id.as_deref() == Some("welcome-recent-4"))
        .ok_or("fifth recent folder is mounted")?;
    support::assert_contained(
        "fifth recent folder",
        &last_recent.bounds,
        "Welcome viewport",
        &viewport.bounds,
        "800×600 recent folders",
    );
    support::assert_no_overflow(&app, 800.0, 600.0);
    app.press("id:welcome-recent-4 >> role:button")?;
    app.wait_for("label:Level")?;
    app.wait_for_gone("id:welcome-screen", Duration::from_secs(2))?;
    Ok(())
}

#[test]
fn long_file_names_fit_the_registry_and_details_at_minimum_width() -> Result<(), String> {
    let fixture = IsolatedApp::new("en-US", "light", WorkspaceMode::AutoLoad);
    let name = format!("Archive_{}", "LongName".repeat(20));
    let workspace = fixture.workspace().expect("fixture workspace");
    std::fs::copy(workspace.join("Auto"), workspace.join(&name))
        .map_err(|error| error.to_string())?;
    let mut app = start_headless_desktop();
    app.wait_for("Character Roster")?;
    app.press("role:button[Files]")?;
    app.set_viewport(Size::new(px(800.0), px(600.0)))?;
    app.wait_for(&format!("text:{name}"))?;
    support::assert_no_overflow(&app, 800.0, 600.0);
    let nodes = app.screen().layout_nodes();
    let row_id = nodes
        .iter()
        .filter(|node| {
            node.text
                .as_ref()
                .is_some_and(|text| text.text.visible_text() == name)
        })
        .find_map(|label| {
            let mut parent = label.parent;
            while let Some(node) = nodes.iter().find(|node| node.id == parent) {
                if node
                    .test_id
                    .as_ref()
                    .is_some_and(|id| id.starts_with("file-registry-"))
                {
                    return Some(node.id);
                }
                parent = node.parent;
            }
            None
        })
        .ok_or("long file name has a registry row")?;
    app.press(&format!("view:{row_id} >> role:button[File Details]"))?;
    app.wait_for("id:file-details-content")?;
    support::assert_no_overflow(&app, 800.0, 600.0);
    app.press_key("escape")?;
    app.wait_for_gone("id:inspector-sheet", Duration::from_secs(2))?;
    app.wait_for("text:Workspace Files Registry")?;
    Ok(())
}
