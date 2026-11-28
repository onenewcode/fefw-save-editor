//! Retained table identity, filtering and virtualization regression coverage.

mod support;

use fefw_ui::theme::{ThemeMode, apply_theme};
use fefw_ui::ui::{
    ButtonSize, ButtonVariant, DataTableLabels, DataTableProps, TableColumnDef, text_input,
    ui_button, ui_data_table,
};
use nsh_core::NodeId;
use nsh_core::prelude::*;
use nsh_engine::{EngineConfig, Root};
use nsh_testing::{Headless, LayoutNode};

#[component]
fn ConvoyHarness() -> impl IntoElement {
    use fefw_ui::state::{AppState, DocumentViewState, FeedbackStore, PreferencesStore};
    use fefw_ui::views::convoy::convoy_pane;

    let directory = tempfile::tempdir().expect("temporary convoy fixture");
    let catalog_dir = directory.path().join("catalog");
    std::fs::create_dir_all(catalog_dir.join("en")).expect("catalog directory");
    let catalog = support::catalog::archive("en");
    std::fs::write(
        catalog_dir.join("en/catalog.rkyv"),
        fefw_assets::catalog::encode_versioned_catalog(&catalog).expect("catalog archive"),
    )
    .expect("catalog fixture");
    let workspace = directory.path().join("saves");
    std::fs::create_dir_all(&workspace).expect("workspace directory");
    std::fs::write(workspace.join("Auto"), support::synthetic_save_bytes())
        .expect("workspace save");
    let mut state = AppState::new_in(directory.path().join("app"));
    state.set_app_language("en-US").expect("switch language");
    state
        .catalog
        .load_language(&catalog_dir, "en")
        .expect("fixture catalog loads");
    state.load_folder(workspace).expect("load workspace");
    let state = stored(state);
    let _directory = stored(directory);
    provide_context(PreferencesStore::new(state));
    apply_theme(ThemeMode::Dark);
    let dirty = signal(false);
    let feedback = FeedbackStore::new(None);
    view()
        .flex_1()
        .p_3()
        .child(text(move || {
            if dirty.get() {
                "Fixture changed"
            } else {
                "Fixture unchanged"
            }
        }))
        .child(convoy_pane(
            state,
            feedback,
            dirty,
            DocumentViewState::default(),
        ))
}

#[component]
fn TableHarness() -> impl IntoElement {
    apply_theme(ThemeMode::Light);
    let count = signal(10_000usize);
    let page = signal(0usize);
    let page_size = signal(200usize);
    let draft = signal(String::new());
    view()
        .flex_1()
        .gap_2()
        .p_3()
        .child(text_input("Retained filter", "Filter", draft).test_id("filter"))
        .child(ui_button(
            "Narrow results",
            ButtonVariant::Secondary,
            ButtonSize::Sm,
            move || count.set(3),
        ))
        .child(ui_data_table(DataTableProps {
            columns: computed(|| vec![TableColumnDef::flex("Name")]),
            items: computed(move || (0..count.get()).collect::<Vec<_>>()),
            current_page: page,
            page_size,
            labels: computed(|| DataTableLabels {
                empty_message: "No results".to_owned(),
                summary_template: "{start}-{end} of {total}".to_owned(),
                rows: "Rows".to_owned(),
                page_template: "{current} / {total}".to_owned(),
                first: "First".to_owned(),
                previous: "Previous".to_owned(),
                next: "Next".to_owned(),
                last: "Last".to_owned(),
            }),
            row_key: Box::new(|row| row.to_string()),
            render_row: Box::new(|row, _| {
                view().h(px(34.0)).child(
                    text(move || {
                        row.get()
                            .map(|row| format!("Row {row}"))
                            .unwrap_or_default()
                    })
                    .text_sm(),
                )
            }),
        }))
}

fn identity(app: &Headless, test_id: &str) -> NodeId {
    app.screen()
        .layout_nodes()
        .into_iter()
        .find(|node| node.test_id.as_deref() == Some(test_id))
        .unwrap_or_else(|| panic!("{test_id} must be mounted"))
        .id
}

fn assert_panel_text(app: &Headless, panel: &LayoutNode, context: &str) {
    let nodes = app.screen().layout_nodes();
    let mut inside = Vec::new();
    let mut pending = vec![panel.id];
    while let Some(parent) = pending.pop() {
        for child in nodes.iter().filter(|node| node.parent == parent) {
            inside.push(child.id);
            pending.push(child.id);
        }
    }
    support::assert_panel_text_is_contained_and_disjoint(&nodes, panel, &inside, context);
}

#[test]
fn dense_domain_rows_keep_their_real_height_and_readable_cells() -> Result<(), String> {
    for (width, height) in [(800.0, 600.0), (1000.0, 720.0), (1180.0, 740.0)] {
        let _fixture =
            support::IsolatedApp::new("en-US", "light", support::WorkspaceMode::AutoLoad);
        let mut app = support::start_headless_at(width, height);
        for (destination, title) in [
            ("Convoy", "Storage Warehouse Operations"),
            ("Flags", "Flag Registry Explorer"),
        ] {
            app.press(&format!("role:button[{destination}]"))?;
            app.wait_for(title)?;
            let rows = app
                .screen()
                .layout_nodes()
                .into_iter()
                .filter(|node| {
                    node.test_id
                        .as_deref()
                        .is_some_and(|id| id.starts_with("data-table-row-"))
                })
                .collect::<Vec<_>>();
            assert!(!rows.is_empty(), "{destination} mounts real fixture rows");
            for row in &rows {
                assert!(
                    (row.bounds.size.height.0 - 34.0).abs() <= 0.5,
                    "{destination} at {width} has a 34pt row: {:?}",
                    row.bounds,
                );
                assert_panel_text(&app, row, &format!("{destination} at {width}"));
            }
        }
    }
    Ok(())
}

#[test]
fn economy_choices_wrap_inside_the_form_in_each_locale() -> Result<(), String> {
    for (locale, resources) in [("en-US", "Resources"), ("zh-CN", "资源"), ("ja-JP", "資源")] {
        for (width, height) in [(800.0, 600.0), (1180.0, 740.0)] {
            let _fixture =
                support::IsolatedApp::new(locale, "light", support::WorkspaceMode::AutoLoad);
            let mut app = support::start_headless_at(width, height);
            app.press(&format!("role:button[{resources}]"))?;
            app.wait_for("id:economy-form")?;
            let panel = app
                .screen()
                .layout_nodes()
                .into_iter()
                .find(|node| node.test_id.as_deref() == Some("economy-form"))
                .expect("resources form is mounted");
            assert!(panel.bounds.size.width.0 <= 680.5);
            assert_panel_text(&app, &panel, &format!("{locale} at {width}"));
        }
    }
    Ok(())
}

#[test]
fn table_pages_filter_in_place_and_bound_mounted_rows() -> Result<(), String> {
    let mut app = Headless::start(EngineConfig {
        viewport: Size::new(px(800.0), px(600.0)),
        ..EngineConfig::new(Root::of::<TableHarness>())
    })
    .map_err(|error| error.to_string())?;
    app.wait_for("Row 0")?;
    let before = [
        "data-table",
        "data-table-header",
        "data-table-pager",
        "filter",
    ]
    .map(|test_id| (test_id, identity(&app, test_id)));
    app.type_text("id:filter", "retained")?;
    app.press("role:button[Last]")?;
    app.wait_for("Row 9800")?;
    assert!(
        app.screen().layout_nodes().len() < 250,
        "a 200-row page must virtualize beyond the viewport"
    );
    app.press("role:button[Narrow results]")?;
    app.wait_for("1-3 of 3")?;
    app.wait_for("Row 0")?;
    for (test_id, before) in before {
        assert_eq!(
            identity(&app, test_id),
            before,
            "{test_id} survives paging and filtering"
        );
    }
    assert_eq!(app.screen().input_text("id:filter")?, Some("retained"));
    assert!(
        app.screen()
            .accessibility_state("role:button[Next]")?
            .disabled
    );
    assert!(
        app.screen()
            .accessibility_state("role:button[Previous]")?
            .disabled
    );
    Ok(())
}

#[test]
fn convoy_changes_inspector_mode_without_replacing_the_table() -> Result<(), String> {
    let _app = support::IsolatedApp::new("en-US", "dark", support::WorkspaceMode::AutoLoad);
    let mut app = support::start_headless_at(1180.0, 740.0);
    app.press("role:button[Convoy]")?;
    app.wait_for("Storage Warehouse Operations")?;
    app.wait_for("text:#001")?;
    let table = identity(&app, "data-table");
    app.press("role:button[/^#1 /]")?;
    app.wait_for("id:convoy-docked-inspector")?;
    let table_bounds = app
        .screen()
        .layout_nodes()
        .into_iter()
        .find(|node| node.id == table)
        .expect("convoy table remains mounted")
        .bounds;
    assert!(
        table_bounds.size.width.0 >= 600.0,
        "docked inspector leaves 600pt for table: {table_bounds:?}"
    );
    app.set_viewport(Size::new(px(1000.0), px(720.0)))?;
    app.wait_for("id:inspector-sheet")?;
    assert_eq!(
        identity(&app, "data-table"),
        table,
        "the table survives the inspector breakpoint"
    );
    app.press_key("escape")?;
    app.wait_for_gone("id:inspector-sheet", std::time::Duration::from_secs(2))?;
    app.press("role:button[Flags]")?;
    app.wait_for("Flag Registry Explorer")?;
    app.press("role:button[Details] >> nth=0")?;
    app.wait_for("Flag Technical Details")?;
    app.press("role:button[Copy Details]")?;
    let details = app.screen().clipboard().expect("flag details are copied");
    assert!(details.starts_with("Unknown flag: "));
    assert!(!details.contains("0x"));
    assert!(!details.contains("flag:map="));
    assert!(
        !app.screen().matches("id:inspector-sheet")?,
        "flag metadata uses an anchored popover"
    );
    Ok(())
}

#[test]
fn convoy_add_quantity_keeps_its_input_mounted_when_preview_changes() -> Result<(), String> {
    let mut app = Headless::start(EngineConfig {
        viewport: Size::new(px(1180.0), px(740.0)),
        ..EngineConfig::new(Root::of::<ConvoyHarness>())
    })
    .map_err(|error| error.to_string())?;
    app.wait_for("Storage Warehouse Operations")?;
    app.press("role:button[Add Item…]")?;
    app.wait_for("id:convoy-option-0")?;
    app.press("role:option >> nth=0")?;
    app.wait_for("label:Copies to add")?;
    let inputs = |app: &Headless| {
        app.screen()
            .layout_nodes()
            .into_iter()
            .filter(|node| node.kind == nsh_core::ViewKind::Input && !node.hidden)
            .map(|node| node.id)
            .collect::<Vec<_>>()
    };
    let before = inputs(&app);
    app.clear("label:Copies to add")?;
    app.type_text("label:Copies to add", "2")?;
    app.submit("label:Copies to add")?;
    app.wait_for("text:/Ready for.*#61.*#62/")?;
    assert_eq!(
        inputs(&app),
        before,
        "preview changes retain both search and quantity inputs"
    );
    assert_eq!(app.screen().input_text("label:Copies to add")?, Some("2"));
    app.press("id:inspector-sheet-close >> role:button")?;
    app.wait_for_gone("id:inspector-sheet", std::time::Duration::from_secs(2))?;
    app.wait_for("Fixture unchanged")?;
    Ok(())
}

#[test]
fn convoy_inspector_retains_raw_draft_across_locale_and_native_modes() -> Result<(), String> {
    let _fixture = support::IsolatedApp::new("en-US", "light", support::WorkspaceMode::AutoLoad);
    let mut app = support::start_headless_desktop();
    app.set_viewport(Size::new(px(1180.0), px(740.0)))?;
    app.press("role:button[Convoy]")?;
    app.press("role:button[/^#1 /]")?;
    app.wait_for("label:Copies to add")?;
    app.press("role:button[Preview]")?;
    app.wait_for("text:/The complete request was rejected/")?;
    app.clear("label:Copies to add")?;
    app.type_text("label:Copies to add", "123")?;
    let inputs = |app: &Headless| {
        app.screen()
            .layout_nodes()
            .into_iter()
            .filter(|node| node.kind == nsh_core::ViewKind::Input && !node.hidden)
            .map(|node| node.id)
            .collect::<Vec<_>>()
    };
    let before = inputs(&app);
    app.press("id:open-settings >> role:button")?;
    support::select_setting(&mut app, "language", "简体中文")?;
    app.wait_for("role:dialog[设置]")?;
    assert!(
        !app.screen()
            .texts()
            .iter()
            .any(|text| text.contains("This item has no stackability rule")),
        "an existing typed rejection must translate with its inspector",
    );
    assert_eq!(
        inputs(&app),
        before,
        "locale changes retain the inspector input"
    );
    app.press_key("escape")?;
    app.wait_for_gone("role:dialog[设置]", std::time::Duration::from_secs(2))?;
    assert_eq!(app.screen().input_text("label:添加份数")?, Some("123"));
    app.type_text("label:添加份数", "")?;
    app.set_viewport(Size::new(px(1000.0), px(720.0)))?;
    app.wait_for("id:inspector-sheet")?;
    assert_eq!(app.screen().input_text("label:添加份数")?, Some("123"));
    app.press_key("end")?;
    app.press_key("4")?;
    support::wait_input_text(&mut app, "label:添加份数", "1234")?;
    app.set_viewport(Size::new(px(1180.0), px(740.0)))?;
    app.wait_for("id:convoy-docked-inspector")?;
    assert_eq!(app.screen().input_text("label:添加份数")?, Some("1234"));
    app.press_key("end")?;
    app.press_key("5")?;
    support::wait_input_text(&mut app, "label:添加份数", "12345")?;
    Ok(())
}

#[test]
fn convoy_plan_commit_retains_editors_and_builds_against_current_revision() -> Result<(), String> {
    let mut app = Headless::start(EngineConfig {
        viewport: Size::new(px(1180.0), px(740.0)),
        ..EngineConfig::new(Root::of::<ConvoyHarness>())
    })
    .map_err(|error| error.to_string())?;
    app.wait_for("Storage Warehouse Operations")?;
    app.press("role:button[Add Item…]")?;
    app.wait_for("id:convoy-option-0")?;
    app.press("role:option >> nth=0")?;
    app.wait_for("text:/Ready for.*#61/")?;
    app.press("role:button[Apply]")?;
    app.wait_for_gone("id:inspector-sheet", std::time::Duration::from_secs(2))?;
    app.press("role:button[Next]")?;
    app.wait_for("text:#061")?;
    app.press("role:button[/^#61 /]")?;
    app.wait_for("label:Copies to add")?;
    app.press("role:button[Preview]")?;
    app.wait_for("text:/Ready for/")?;
    let before = app.screen().press_target("role:button[Apply]")?;
    let input_ids = |app: &Headless| {
        app.screen()
            .layout_nodes()
            .into_iter()
            .filter(|node| node.kind == nsh_core::ViewKind::Input && !node.hidden)
            .map(|node| node.id)
            .collect::<Vec<_>>()
    };
    let inputs = input_ids(&app);
    for total in [62, 63] {
        app.press("role:button[Preview]")?;
        app.wait_for("text:/Ready for/")?;
        assert_eq!(app.screen().press_target("role:button[Apply]")?, before);
        app.press("role:button[Apply]")?;
        app.wait_for(&format!("text:/of {total} entries/"))?;
        assert_eq!(
            input_ids(&app),
            inputs,
            "plan commits retain numeric editors"
        );
    }
    Ok(())
}

#[test]
fn support_point_commits_and_locale_keep_the_existing_editors() -> Result<(), String> {
    let _app = support::IsolatedApp::new("en-US", "dark", support::WorkspaceMode::AutoLoad);
    let mut app = support::start_headless_desktop();
    app.press("role:button[Supports]")?;
    app.wait_for("Relationship Matrix Operations")?;
    let points = "label:/^Points / >> nth=0";
    let increment = "role:button[/^Increase value Points /] >> nth=0";
    app.wait_for(points)?;
    let inputs = |app: &Headless| {
        app.screen()
            .layout_nodes()
            .into_iter()
            .filter(|node| node.kind == nsh_core::ViewKind::Input && !node.hidden)
            .map(|node| node.id)
            .collect::<Vec<_>>()
    };
    let before = inputs(&app);
    let stepper = app.screen().press_target(increment)?;
    app.type_text(points, "")?;
    app.press_key("tab")?;
    app.press_key("return")?;
    support::wait_input_text(&mut app, points, "100")?;
    assert_eq!(inputs(&app), before, "point edits retain mounted inputs");
    assert_eq!(app.screen().press_target(increment)?, stepper);
    app.press_key("space")?;
    support::wait_input_text(&mut app, points, "200")?;
    app.clear(points)?;
    app.type_text(points, "1234")?;
    app.press("id:open-settings >> role:button")?;
    app.wait_for("role:dialog[Settings]")?;
    support::select_setting(&mut app, "language", "简体中文")?;
    app.wait_for("role:dialog[设置]")?;
    assert_eq!(inputs(&app), before, "locale changes retain pair editors");
    assert!(
        app.screen()
            .layout_nodes()
            .iter()
            .any(|node| Some(node.id) == stepper)
    );
    app.press_key("escape")?;
    app.wait_for_gone("role:dialog", std::time::Duration::from_secs(2))?;
    assert_eq!(
        app.screen().input_text("label:/^点数 / >> nth=0")?,
        Some("1234")
    );
    Ok(())
}
