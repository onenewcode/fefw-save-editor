//! Support selection, row density and retained drafts across window and divider changes.

mod support;

use nsh_core::NodeId;
use nsh_core::prelude::*;
use nsh_testing::{Headless, LayoutNode};
use support::{IsolatedApp, WorkspaceMode};

fn node(app: &Headless, test_id: &str) -> LayoutNode {
    app.screen()
        .layout_nodes()
        .into_iter()
        .find(|node| node.test_id.as_deref() == Some(test_id) && !node.hidden)
        .unwrap_or_else(|| panic!("{test_id} must have visible geometry"))
}

fn descendants(nodes: &[LayoutNode], parent: NodeId) -> Vec<NodeId> {
    let mut descendants = Vec::new();
    let mut pending = vec![parent];
    while let Some(parent) = pending.pop() {
        for child in nodes.iter().filter(|node| node.parent == parent) {
            descendants.push(child.id);
            pending.push(child.id);
        }
    }
    descendants
}

#[test]
fn filtered_character_highlight_matches_the_displayed_partner_list() -> Result<(), String> {
    let _fixture = IsolatedApp::new("en-US", "dark", WorkspaceMode::AutoLoad);
    let mut app = support::start_headless_desktop();
    app.press("role:button[Supports]")?;
    app.wait_for("id:support-characters")?;
    let panel = node(&app, "support-characters");
    let nodes = app.screen().layout_nodes();
    let inside = descendants(&nodes, panel.id);
    let names: Vec<String> = nodes
        .iter()
        .filter(|node| inside.contains(&node.id) && !node.hidden)
        .filter_map(|node| node.text.as_ref())
        .map(|text| text.text.visible_text().into_owned())
        .filter(|text| !text.is_empty() && text != "Characters")
        .collect();
    assert!(
        names.len() >= 2,
        "fixture exposes multiple support characters"
    );
    let original = &names[1];
    let filtered = &names[0];
    app.press(&format!("id:support-characters >> role:button[{original}]"))?;
    app.type_text("label:Search character names…", filtered)?;
    app.wait_for(&format!("id:support-partners >> text:{filtered}"))?;
    assert!(
        app.screen()
            .selected(&format!("id:support-characters >> role:button[{filtered}]"))?,
        "the filtered fallback must be highlighted while its partners are displayed"
    );
    app.clear("label:Search character names…")?;
    app.wait_for(&format!("id:support-partners >> text:{original}"))?;
    assert!(
        app.screen()
            .selected(&format!("id:support-characters >> role:button[{original}]"))?,
        "clearing the query restores the remembered selection"
    );
    Ok(())
}

#[test]
fn unverified_conversations_share_one_compact_status() -> Result<(), String> {
    let _fixture = IsolatedApp::new("en-US", "dark", WorkspaceMode::AutoLoad);
    let mut app = support::start_headless_desktop();
    app.press("role:button[Supports]")?;
    app.wait_for("text:/C.B.A.S · Conversation metadata is unverified/")?;
    let nodes = app.screen().layout_nodes();
    let summary = nodes
        .iter()
        .find(|node| {
            node.test_id
                .as_deref()
                .is_some_and(|id| id.starts_with("support-unverified-"))
        })
        .expect("unverified conversation metadata has one summary");
    let pair_id = summary
        .test_id
        .as_deref()
        .expect("summary identity")
        .replace("support-unverified-", "support-pair-");
    let row = node(&app, &pair_id);
    assert!(
        row.bounds.size.height.0 <= 112.0,
        "unknown conversation metadata must not occupy four repeated status rows: {:?}",
        row.bounds
    );
    let inside = descendants(&nodes, row.id);
    let metadata_rows = nodes
        .iter()
        .filter(|node| inside.contains(&node.id))
        .filter_map(|node| node.text.as_ref())
        .filter(|text| text.text.visible_text().contains("unverified"))
        .count();
    assert_eq!(metadata_rows, 1);
    Ok(())
}

#[test]
fn resizing_preserves_support_drafts_and_keeps_controls_in_their_rows() -> Result<(), String> {
    for (locale, label, points, rank) in [
        ("en-US", "Supports", "Points", "Rank"),
        ("zh-CN", "支援", "点数", "羁绊等级"),
        ("ja-JP", "支援", "ポイント", "絆ランク"),
    ] {
        let _fixture = IsolatedApp::new(locale, "dark", WorkspaceMode::AutoLoad);
        let mut app = support::start_headless_desktop();
        app.press(&format!("role:button[{label}]"))?;
        app.wait_for("id:support-partners-scroll")?;
        let first_row = app
            .screen()
            .layout_nodes()
            .into_iter()
            .find(|node| {
                node.test_id
                    .as_deref()
                    .is_some_and(|id| id.starts_with("support-pair-"))
            })
            .expect("the fixture has support relationships");
        let row_id = first_row
            .test_id
            .expect("support rows have stable identities");
        let input = format!("id:{row_id} >> label:/^{points} /");
        app.clear(&input)?;
        app.type_text(&input, "3210")?;
        app.drag_and_hold(
            "role:adjustable",
            Point::new(px(100.0), px(0.0)),
            nsh_testing::DragOptions::default(),
        )?;
        app.drop_held()?;
        let original_inputs: Vec<_> = app
            .screen()
            .layout_nodes()
            .into_iter()
            .filter(|node| node.kind == nsh_core::ViewKind::Input && !node.hidden)
            .map(|node| node.id)
            .collect();
        for (width, height) in [(800.0, 600.0), (1000.0, 720.0), (1180.0, 740.0)] {
            app.set_viewport(Size::new(px(width), px(height)))?;
            let _ = app.settle();
            assert_eq!(app.screen().input_text(&input)?, Some("3210"));
            let nodes = app.screen().layout_nodes();
            for original in &original_inputs {
                assert!(
                    nodes.iter().any(|node| node.id == *original),
                    "{locale}: resizing retains mounted support editors"
                );
            }
            let row = node(&app, &row_id);
            let inside = descendants(&nodes, row.id);
            support::assert_panel_text_is_contained_and_disjoint(
                &nodes,
                &row,
                &inside,
                &format!("support row in {locale} at {width}"),
            );
            let panel = node(&app, "support-partners-scroll");
            let filter = node(&app, "support-rank-filter");
            let partners = node(&app, "support-partners");
            support::assert_contained(
                "rank filter",
                &filter.bounds,
                "partners",
                &partners.bounds,
                locale,
            );
            assert!(filter.bounds.size.width.0 >= 180.0);
            app.press(&format!("role:combobox[{rank}]"))?;
            app.wait_for("role:listbox")?;
            app.press_key("escape")?;
            assert_eq!(app.screen().input_text(&input)?, Some("3210"));
            assert!(
                panel.bounds.size.height.0 >= 220.0,
                "support list keeps room for usable rows at {width}: {:?}",
                panel.bounds
            );
        }
    }
    Ok(())
}
