//! Retained unit tabs, compact selection and shared catalog sheets.

mod support;

use std::time::Duration;

use support::{IsolatedApp, WorkspaceMode, start_headless_at};

#[test]
fn complete_unit_profile_fits_default_window_and_keeps_fields_on_resize() -> Result<(), String> {
    use fefw_core::domain::SaveFile;
    use fefw_core::infra::endian::write_u32_le;
    use fefw_core::infra::pointer::encode_ptr;
    use fefw_core::infra::splice::splice;

    for locale in ["en-US", "zh-CN", "ja-JP"] {
        let fixture = IsolatedApp::new(locale, "dark", WorkspaceMode::AutoLoad);
        let path = fixture
            .workspace()
            .expect("synthetic workspace")
            .join("Auto");
        let save = SaveFile::from_file(&path).map_err(|error| error.to_string())?;
        let unit = save.unit_at(0).map_err(|error| error.to_string())?;
        let mut masteries = vec![13];
        for discipline in 0u8..13 {
            masteries.push(discipline);
            masteries.extend_from_slice(&400u16.to_le_bytes());
        }
        masteries.push(0);
        masteries.resize(masteries.len().next_multiple_of(4), 0);
        let mut payload = splice(
            save.tree(),
            &save.container().payload,
            save.tree().node_at(unit.start).expect("unit node"),
            unit.start + 76,
            8,
            &masteries,
        )
        .map_err(|error| error.to_string())?;
        assert_eq!(payload[unit.start + 76], 13, "fixture mastery count");
        write_u32_le(
            &mut payload[unit.start + 72..unit.start + 76],
            encode_ptr(unit.start + 76 + masteries.len(), 0),
        );
        let populated = SaveFile::from_payload(payload).map_err(|error| error.to_string())?;
        assert_eq!(populated.unit_at(0).unwrap().start, unit.start);
        assert_eq!(populated.unit_at(0).unwrap().masteries.len(), 13);
        std::fs::write(
            &path,
            populated.to_bytes(3).map_err(|error| error.to_string())?,
        )
        .map_err(|error| error.to_string())?;

        let mut app = start_headless_at(1180.0, 740.0);
        app.wait_for("id:unit-mastery-12")?;
        let _ = app.settle();
        let nodes = app.screen().layout_nodes();
        let viewport = nodes
            .iter()
            .find(|node| node.test_id.as_deref() == Some("unit-detail-scroll"))
            .expect("detail scroll");
        let (level_label, mastery_label, max_stats, max_masteries) = match locale {
            "zh-CN" => ("等级", "剑", "成长属性设为上限", "熟练度设为上限"),
            "ja-JP" => ("レベル", "剣", "成長獲得値を最大に", "熟練度を最大に"),
            _ => ("Level", "Sword", "Max gained stats", "Max masteries"),
        };
        for selector in [
            format!("id:unit-detail-scroll >> text:/^{level_label}$/"),
            format!("id:unit-mastery-0 >> text:/^{mastery_label}$/"),
        ] {
            assert_eq!(
                app.screen().span_style(&selector)?.font_size.0,
                14.0,
                "{locale} editing labels must remain readable",
            );
        }
        for label in [max_stats, max_masteries] {
            let selector = format!("role:button[{label}]");
            assert!(app.screen().matches(&selector)?);
            let action = app
                .screen()
                .layout(&selector)?
                .expect("preset action layout");
            assert!(!action.hidden && !action.clipped);
        }
        for discipline in 0..13 {
            let id = format!("unit-mastery-{discipline}");
            let row = nodes
                .iter()
                .find(|node| node.test_id.as_deref() == Some(id.as_str()))
                .expect("existing mastery row");
            support::assert_contained(
                &id,
                &row.bounds,
                "unit-detail-scroll",
                &viewport.bounds,
                locale,
            );
        }
        let inputs = nodes
            .iter()
            .filter(|node| node.kind == nsh_core::ViewKind::Input && !node.hidden)
            .map(|node| node.id)
            .collect::<Vec<_>>();
        app.set_viewport(nsh_core::Size::new(
            nsh_core::geometry::Points(800.0),
            nsh_core::geometry::Points(600.0),
        ))?;
        let _ = app.settle();
        assert_eq!(
            app.screen()
                .layout_nodes()
                .iter()
                .filter(|node| node.kind == nsh_core::ViewKind::Input && !node.hidden)
                .map(|node| node.id)
                .collect::<Vec<_>>(),
            inputs,
            "responsive columns must retain {locale} inputs",
        );
    }
    Ok(())
}

#[test]
fn three_unit_sections_remain_reachable_at_every_workbench_width() -> Result<(), String> {
    for (width, height) in [(800.0, 600.0), (1000.0, 720.0), (1180.0, 740.0)] {
        let _fixture = IsolatedApp::new("en-US", "dark", WorkspaceMode::AutoLoad);
        let mut app = start_headless_at(width, height);
        app.wait_for("role:tab[Profile & Stats]")?;
        assert!(!app.screen().matches("text:/ · 0x[0-9A-F]{8}/")?);
        assert!(!app.screen().matches("role:tab[Growth]")?);
        for label in ["Profile & Stats", "Inventory", "Skills"] {
            app.press(&format!("role:tab[{label}]"))?;
            assert!(app.screen().selected(&format!("role:tab[{label}]"))?);
        }
        app.press("role:tab[Profile & Stats]")?;
        app.wait_for("label:Level")?;
        if width < 920.0 {
            assert!(app.screen().matches("role:combobox[Character Roster]")?);
        } else {
            assert!(app.screen().matches("id:roster-row-0")?);
        }
    }
    Ok(())
}

#[test]
fn inventory_rows_align_names_and_actions_with_extra_state() -> Result<(), String> {
    use fefw_core::domain::{CarriedItem, SaveFile};

    for (locale, tab) in [
        ("en-US", "Inventory"),
        ("zh-CN", "背包"),
        ("ja-JP", "所持品"),
    ] {
        let fixture = IsolatedApp::new(locale, "light", WorkspaceMode::AutoLoad);
        let path = fixture
            .workspace()
            .expect("synthetic workspace")
            .join("Auto");
        let mut save = SaveFile::from_file(&path).map_err(|error| error.to_string())?;
        save.write_carried_items(
            0,
            &[
                CarriedItem::forged(0x5001, [0xAB; 8]),
                CarriedItem::normal(0x5002),
            ],
        )
        .map_err(|error| error.to_string())?;
        std::fs::write(&path, save.to_bytes(3).map_err(|error| error.to_string())?)
            .map_err(|error| error.to_string())?;

        let mut app = start_headless_at(800.0, 600.0);
        app.press(&format!("role:tab[{tab}]"))?;
        app.wait_for("id:unit-inventory-slot-5")?;
        let _ = app.settle();
        let nodes = app.screen().layout_nodes();
        let node = |id: &str| {
            nodes
                .iter()
                .find(|node| node.test_id.as_deref() == Some(id))
                .unwrap_or_else(|| panic!("missing {id}"))
        };
        let first_row = node("unit-inventory-slot-0");
        let first_name = node("unit-inventory-name-0");
        let viewport = node("unit-detail-scroll");
        for index in 0..6 {
            let row = node(&format!("unit-inventory-slot-{index}"));
            let name = node(&format!("unit-inventory-name-{index}"));
            assert!(
                (row.bounds.size.height.0 - first_row.bounds.size.height.0).abs() <= 0.5,
                "{locale} inventory slot {index} changes row height with metadata",
            );
            assert!(
                (name.bounds.origin.x.0 - first_name.bounds.origin.x.0).abs() <= 0.5,
                "{locale} inventory slot {index} changes the name column with metadata",
            );
            support::assert_contained(
                "inventory row",
                &row.bounds,
                "detail",
                &viewport.bounds,
                locale,
            );
            support::assert_contained("inventory name", &name.bounds, "row", &row.bounds, locale);
        }
    }
    Ok(())
}

#[test]
fn new_unit_uses_one_shared_search_sheet_and_cancels_without_editing() -> Result<(), String> {
    let _fixture = IsolatedApp::new("en-US", "light", WorkspaceMode::AutoLoad);
    let mut app = start_headless_at(1180.0, 740.0);
    app.wait_for("id:roster-add")?;
    app.press("id:roster-add >> role:button")?;
    app.wait_for("id:inspector-sheet")?;
    app.wait_for("id:catalog-search")?;
    let before = app
        .screen()
        .layout_nodes()
        .iter()
        .filter(|node| {
            node.test_id
                .as_deref()
                .is_some_and(|id| id.starts_with("catalog-option-"))
        })
        .count();
    assert!(
        before <= 24,
        "the catalog must mount only visible rows: {before}"
    );
    app.press_key("escape")?;
    app.wait_for_gone("id:inspector-sheet", Duration::from_secs(2))?;
    app.wait_for("id:roster-row-0")?;
    Ok(())
}

#[test]
fn catalog_sheet_footer_is_visible_above_the_window_edge() -> Result<(), String> {
    let _fixture = IsolatedApp::new("en-US", "light", WorkspaceMode::AutoLoad);
    let mut app = support::start_headless_desktop();
    app.press("id:roster-add >> role:button")?;
    app.wait_for("id:catalog-search")?;
    let _ = app.settle();
    app.wait_for("role:dialog[Add Character] >> role:button[Cancel]")?;
    let cancel = app
        .screen()
        .press_target("role:dialog[Add Character] >> role:button[Cancel]")?
        .ok_or_else(|| "the catalog cancel action has no target".to_owned())?;
    let nodes = app.screen().layout_nodes();
    let root = nodes
        .iter()
        .find(|node| node.test_id.as_deref() == Some("app-root"))
        .ok_or_else(|| "the owning application window has no content".to_owned())?;
    let action = nodes
        .iter()
        .find(|node| node.id == cancel)
        .ok_or_else(|| "the catalog cancel action has no layout".to_owned())?;
    assert!(
        action.bounds.origin.y.0 + action.bounds.size.height.0
            <= root.bounds.origin.y.0 + root.bounds.size.height.0,
        "the catalog footer must fit its actual owning window: {:?} in {:?}",
        action.bounds,
        root.bounds
    );
    app.press("role:dialog[Add Character] >> role:button[Cancel]")?;
    app.wait_for_gone("id:inspector-sheet", Duration::from_secs(2))?;
    Ok(())
}

#[test]
fn shared_catalog_creates_a_unit_only_after_character_class_and_confirmation() -> Result<(), String>
{
    let _fixture = IsolatedApp::new("en-US", "light", WorkspaceMode::AutoLoad);
    let mut app = start_headless_at(1180.0, 740.0);
    app.wait_for("id:roster-add")?;
    app.press("id:roster-add >> role:button")?;
    app.wait_for("role:dialog[Add Character] >> label:Search character name")?;
    app.press("id:catalog-option-0")?;
    app.wait_for("label:Search class name")?;
    app.press("id:catalog-option-0")?;
    app.press("role:button[Add Character]")?;
    app.wait_for_gone("id:inspector-sheet", Duration::from_secs(2))?;
    app.wait_for("id:roster-row-2")?;
    assert!(app.screen().selected("id:roster-row-2 >> role:button")?);
    Ok(())
}

#[test]
fn changing_a_new_unit_character_clears_the_prior_class() -> Result<(), String> {
    let _fixture = IsolatedApp::new("en-US", "light", WorkspaceMode::AutoLoad);
    let mut app = start_headless_at(1180.0, 740.0);
    app.press("id:roster-add >> role:button")?;
    app.type_text(
        "role:dialog[Add Character] >> label:Search character name",
        "Leda",
    )?;
    app.wait_for("role:option[/^Leda /]")?;
    app.press("role:option[/^Leda /]")?;
    app.type_text("label:Search class name", "Hunter")?;
    app.wait_for("role:option[/^Hunter /]")?;
    app.press("role:option[/^Hunter /]")?;
    app.press("id:new-unit-change-character >> role:button")?;
    app.wait_for("role:dialog[Add Character] >> label:Search character name")?;
    assert!(!app.screen().enabled("role:button[Add Character]")?);
    app.type_text(
        "role:dialog[Add Character] >> label:Search character name",
        "Sofia",
    )?;
    app.wait_for("role:option[/^Sofia /]")?;
    app.press("role:option[/^Sofia /]")?;
    assert!(!app.screen().enabled("role:button[Add Character]")?);
    app.type_text("label:Search class name", "Hunter")?;
    app.wait_for("role:option[/^Hunter /]")?;
    app.press("role:option[/^Hunter /]")?;
    app.press("role:button[Add Character]")?;
    app.wait_for("text:/Added Sofia to the roster/")?;
    app.wait_for("3 units")?;
    Ok(())
}

#[test]
fn resizing_keeps_the_numeric_draft_and_mounted_input() -> Result<(), String> {
    let _fixture = IsolatedApp::new("en-US", "dark", WorkspaceMode::AutoLoad);
    let mut app = start_headless_at(1180.0, 740.0);
    app.wait_for("label:Level")?;
    app.type_text("label:Level", "not-a-level")?;
    let draft = app.screen().input_text("label:Level")?.map(str::to_owned);
    for (width, height) in [(1000.0, 720.0), (800.0, 600.0), (1180.0, 740.0)] {
        app.set_viewport(nsh_core::Size::new(
            nsh_core::geometry::Points(width),
            nsh_core::geometry::Points(height),
        ))?;
        app.wait_for("role:tab[Profile & Stats]")?;
        assert_eq!(app.screen().input_text("label:Level")?, draft.as_deref());
    }
    Ok(())
}

#[test]
fn skill_destinations_share_the_unit_detail_scroll_at_every_width() -> Result<(), String> {
    for (width, height) in [(800.0, 600.0), (1000.0, 720.0), (1180.0, 740.0)] {
        let _fixture = IsolatedApp::new("en-US", "dark", WorkspaceMode::AutoLoad);
        let mut app = start_headless_at(width, height);
        app.press("role:tab[Skills]")?;
        app.wait_for("id:unit-skills-traits")?;
        let nodes = app.screen().layout_nodes();
        for destination in ["unit-skills-arts", "unit-skills-traits"] {
            let row = nodes
                .iter()
                .find(|node| node.test_id.as_deref() == Some(destination))
                .ok_or_else(|| format!("missing skill destination {destination}"))?;
            let mut parent = row.parent;
            let owner = loop {
                let node = nodes
                    .iter()
                    .find(|node| node.id == parent)
                    .ok_or_else(|| "skill destination has no scrolling ancestor".to_owned())?;
                if node.scroll.is_some() {
                    break node;
                }
                parent = node.parent;
            };
            assert_eq!(
                owner.test_id.as_deref(),
                Some("unit-detail-scroll"),
                "{destination} must use the full-height detail scroll at {width}"
            );
        }
        app.wait_for("id:unit-skills-traits >> role:button[Add]")?;
        app.press("id:unit-skills-traits >> role:button[Add]")?;
        app.wait_for("id:catalog-search")?;
        app.press_key("escape")?;
        app.wait_for_gone("id:inspector-sheet", Duration::from_secs(3))?;
    }
    Ok(())
}

#[test]
fn populated_skill_collections_mount_visible_rows_at_every_width() -> Result<(), String> {
    for (width, height) in [(800.0, 600.0), (1000.0, 720.0), (1180.0, 740.0)] {
        let fixture = IsolatedApp::new("en-US", "dark", WorkspaceMode::AutoLoad);
        let auto = fixture
            .workspace()
            .expect("synthetic workspace")
            .join("Auto");
        let mut save =
            fefw_core::domain::SaveFile::from_file(&auto).map_err(|error| error.to_string())?;
        let learned: Vec<_> = [0xCD7E_6704, 0x1C38_6B31]
            .into_iter()
            .chain(0xC100_0000..0xC100_0028)
            .collect();
        save.write_skill_list(0, 5, &learned)
            .map_err(|error| error.to_string())?;
        for list_idx in 2..5 {
            save.write_skill_list(0, list_idx, &[0xDEAD_0000 + list_idx as u32])
                .map_err(|error| error.to_string())?;
        }
        std::fs::write(&auto, save.to_bytes(3).map_err(|error| error.to_string())?)
            .map_err(|error| error.to_string())?;

        let mut app = start_headless_at(width, height);
        app.press("role:tab[Skills]")?;
        for (viewport_id, row_id) in [
            ("unit-learned-arts", "unit-skill-5-0"),
            ("unit-learned-traits", "unit-skill-5-1"),
            ("unit-learned-unclassified", "unit-skill-5-2"),
            ("unit-raw-skill-list-2", "unit-raw-skill-2-0"),
            ("unit-raw-skill-list-3", "unit-raw-skill-3-0"),
            ("unit-raw-skill-list-4", "unit-raw-skill-4-0"),
        ] {
            app.wait_for(&format!("id:{viewport_id}"))?;
            let _ = app.settle();
            let nodes = app.screen().layout_nodes();
            let viewport = nodes
                .iter()
                .find(|node| node.test_id.as_deref() == Some(viewport_id))
                .ok_or_else(|| format!("missing skill viewport {viewport_id}"))?;
            let detail = nodes
                .iter()
                .find(|node| node.test_id.as_deref() == Some("unit-detail-scroll"))
                .ok_or_else(|| "missing unit detail scroll".to_owned())?;
            let first_row_top = viewport.bounds.origin.y.0;
            let detail_bottom = detail.bounds.origin.y.0 + detail.bounds.size.height.0;
            if first_row_top < detail.bounds.origin.y.0 || first_row_top + 36.0 > detail_bottom {
                app.scroll(
                    "id:unit-detail-scroll",
                    nsh_core::geometry::Points(first_row_top - detail.bounds.origin.y.0),
                )?;
            }
            let _ = app.settle();
            app.wait_for(&format!("id:{row_id}"))?;
            let nodes = app.screen().layout_nodes();
            let viewport = nodes
                .iter()
                .find(|node| node.test_id.as_deref() == Some(viewport_id))
                .ok_or_else(|| format!("missing skill viewport {viewport_id}"))?;
            let row = nodes
                .iter()
                .find(|node| node.test_id.as_deref() == Some(row_id))
                .ok_or_else(|| format!("missing populated skill row {row_id}"))?;
            assert!(
                !row.hidden && row.bounds.size.height.0 > 0.0 && row.bounds.size.width.0 > 0.0,
                "{row_id} must have visible geometry at {width}: {row:?}"
            );
            support::assert_contained(
                row_id,
                &row.bounds,
                viewport_id,
                &viewport.bounds,
                &format!("populated skill list at {width}"),
            );
            assert!(
                row.bounds.origin.y.0 >= 0.0
                    && row.bounds.origin.y.0 + row.bounds.size.height.0 <= height,
                "{row_id} must scroll into the window at {width}: {:?}",
                row.bounds
            );
        }
        let mounted_learned = app
            .screen()
            .layout_nodes()
            .iter()
            .filter(|node| {
                node.test_id
                    .as_deref()
                    .is_some_and(|id| id.starts_with("unit-skill-5-"))
            })
            .count();
        assert!(
            mounted_learned < learned.len() / 2,
            "learned skills must remain virtualized at {width}: {mounted_learned} mounted"
        );
    }
    Ok(())
}

#[test]
fn oversized_equipped_skill_lists_remain_bounded_and_scroll_to_real_entries() -> Result<(), String>
{
    let fixture = IsolatedApp::new("en-US", "dark", WorkspaceMode::AutoLoad);
    let auto = fixture
        .workspace()
        .expect("synthetic workspace")
        .join("Auto");
    let mut save =
        fefw_core::domain::SaveFile::from_file(&auto).map_err(|error| error.to_string())?;
    let equipped: Vec<_> = (0xD000_0000..0xD000_03E8).collect();
    save.write_skill_list(0, 0, &equipped)
        .map_err(|error| error.to_string())?;
    let bytes = save.to_bytes(3).map_err(|error| error.to_string())?;
    std::fs::write(&auto, &bytes).map_err(|error| error.to_string())?;

    let mut app = start_headless_at(1000.0, 720.0);
    app.press("role:tab[Skills]")?;
    app.wait_for("id:unit-skill-0-0")?;
    let _ = app.settle();
    for row_id in ["unit-skill-0-0", "unit-skill-0-20"] {
        if row_id.ends_with("-20") {
            app.scroll(
                "id:unit-equipped-arts-scroll",
                nsh_core::geometry::Points(20.0 * fefw_ui::theme::layout::TABLE_ROW_HEIGHT),
            )?;
            app.wait_for(&format!("id:{row_id}"))?;
            let _ = app.settle();
        }
        let nodes = app.screen().layout_nodes();
        let viewport = nodes
            .iter()
            .find(|node| node.test_id.as_deref() == Some("unit-equipped-arts"))
            .ok_or_else(|| "missing oversized equipped viewport".to_owned())?;
        let row = nodes
            .iter()
            .find(|node| node.test_id.as_deref() == Some(row_id))
            .ok_or_else(|| format!("missing equipped row {row_id}"))?;
        assert!(
            viewport.bounds.size.height.0 <= 5.0 * fefw_ui::theme::layout::TABLE_ROW_HEIGHT + 0.5
        );
        assert!(row.bounds.size.height.0 > 0.0 && !row.hidden);
        support::assert_contained(
            row_id,
            &row.bounds,
            "equipped viewport",
            &viewport.bounds,
            "oversized equipped skills",
        );
        let mounted = nodes
            .iter()
            .filter(|node| {
                node.test_id
                    .as_deref()
                    .is_some_and(|id| id.starts_with("unit-skill-0-"))
            })
            .count();
        assert!(
            mounted < 24,
            "1000 equipped entries must mount only bounded rows: {mounted}"
        );
    }
    assert!(app.screen().matches("id:unit-skill-0-20")?);
    assert!(!app.screen().matches("text:/0xD0000014/")?);
    assert_eq!(
        std::fs::read(&auto).map_err(|error| error.to_string())?,
        bytes,
        "inspecting an oversized equipped list must preserve its save bytes"
    );
    Ok(())
}

#[test]
fn roster_marks_only_records_with_pending_edits_or_unsettled_drafts() -> Result<(), String> {
    let _fixture = IsolatedApp::new("en-US", "dark", WorkspaceMode::AutoLoad);
    let mut app = support::start_headless_desktop();
    assert!(!app.screen().matches("id:roster-dirty-0")?);
    app.clear("label:Level")?;
    app.type_text("label:Level", "17")?;
    app.wait_for("id:roster-dirty-0")?;
    app.wait_for("role:image[Unsaved changes]")?;
    app.wait_for("id:roster-row-0 >> role:button[/Unsaved changes/]")?;
    assert!(!app.screen().matches("id:roster-dirty-1")?);
    app.submit("label:Level")?;
    app.wait_for("text:/The change was applied/")?;
    app.wait_for("id:roster-dirty-0")?;
    app.press("id:roster-row-1 >> role:button")?;
    app.clear("label:Level")?;
    app.type_text("label:Level", "invalid")?;
    app.wait_for("id:roster-dirty-1")?;
    app.press_key("escape")?;
    app.wait_for_gone("id:roster-dirty-1", Duration::from_secs(3))?;
    app.wait_for("id:roster-dirty-0")?;
    app.press("role:button[Save All]")?;
    app.wait_for("text:/version #2/")?;
    app.wait_for_gone("id:roster-dirty-0", Duration::from_secs(3))?;
    Ok(())
}

#[test]
fn roster_resize_persists_only_after_release_and_restores_on_reopen() -> Result<(), String> {
    let fixture = IsolatedApp::new("en-US", "light", WorkspaceMode::AutoLoad);
    let mut app = support::start_headless_desktop();
    let config_path = fixture.app_dir().join("config.json");
    let read_width = || -> Result<Option<f32>, String> {
        let bytes = std::fs::read(&config_path).map_err(|error| error.to_string())?;
        let config: fefw_ui::config::AppConfig =
            serde_json::from_slice(&bytes).map_err(|error| error.to_string())?;
        Ok(config.roster_width)
    };
    assert_eq!(read_width()?, None);
    app.drag_and_hold(
        "role:adjustable",
        nsh_core::geometry::Point::new(
            nsh_core::geometry::Points(40.0),
            nsh_core::geometry::Points(0.0),
        ),
        nsh_testing::DragOptions::default(),
    )?;
    assert_eq!(
        read_width()?,
        None,
        "drag movement must not write preferences"
    );
    app.drop_held()?;
    let _ = app.settle();
    let saved = read_width()?.ok_or_else(|| "release did not save roster width".to_owned())?;
    assert!(
        (saved - (fefw_ui::config::DEFAULT_ROSTER_WIDTH + 40.0)).abs() < 1.0,
        "the divider must retain the user's resized width: {saved}"
    );
    drop(app);
    let mut reopened = support::start_headless_desktop();
    reopened.wait_for("id:unit-roster-scroll")?;
    let nodes = reopened.screen().layout_nodes();
    let roster = nodes
        .iter()
        .find(|node| node.test_id.as_deref() == Some("unit-roster-scroll"))
        .ok_or_else(|| "reopened roster has no layout".to_owned())?;
    assert!(
        (roster.bounds.size.width.0 + 16.0 - saved).abs() < 1.0,
        "reopened document must use the saved split width: {:?}, saved {saved}",
        roster.bounds
    );
    Ok(())
}

#[test]
fn roster_buttons_retain_identity_through_edits_filtering_and_translation() -> Result<(), String> {
    let _fixture = IsolatedApp::new("en-US", "dark", WorkspaceMode::AutoLoad);
    let mut app = support::start_headless_desktop();
    let first = app
        .screen()
        .press_target("id:roster-row-0 >> role:button")?;
    let second = app
        .screen()
        .press_target("id:roster-row-1 >> role:button")?;
    app.press("id:roster-row-1 >> role:button")?;
    app.clear("label:Search character name")?;
    for _ in 0..3 {
        app.press_key("tab")?;
    }
    app.press_key("space")?;
    support::wait_selected(
        &mut app,
        "id:roster-row-0",
        "keyboard focus selects the first record",
    )?;
    app.clear("label:Level")?;
    app.type_text("label:Level", "17")?;
    app.submit("label:Level")?;
    app.wait_for("text:/The change was applied/")?;
    assert_eq!(
        app.screen()
            .press_target("id:roster-row-0 >> role:button")?,
        first
    );
    assert_eq!(
        app.screen()
            .press_target("id:roster-row-1 >> role:button")?,
        second
    );
    app.type_text("label:Search character name", "0x11112222")?;
    support::wait_input_text(&mut app, "label:Search character name", "0x11112222")?;
    let _ = app.settle();
    assert_eq!(
        app.screen()
            .press_target("id:roster-row-0 >> role:button")?,
        first
    );
    assert_eq!(
        app.screen()
            .press_target("id:roster-row-1 >> role:button")?,
        second
    );
    app.press("id:open-settings >> role:button")?;
    app.wait_for("role:dialog[Settings]")?;
    support::select_setting(&mut app, "language", "简体中文")?;
    app.wait_for("role:dialog[设置]")?;
    app.press_key("escape")?;
    app.wait_for_gone("role:dialog[设置]", Duration::from_secs(3))?;
    app.wait_for("id:roster-row-0 >> role:button[/未保存的更改/]")?;
    assert_eq!(
        app.screen()
            .press_target("id:roster-row-0 >> role:button")?,
        first
    );
    assert_eq!(
        app.screen()
            .press_target("id:roster-row-1 >> role:button")?,
        second
    );
    Ok(())
}
