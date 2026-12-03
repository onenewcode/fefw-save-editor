mod support;

use std::time::Duration;

use support::{IsolatedApp, WorkspaceMode};

const DEFINITIONS_REQUIRED: &str =
    "The catalog has no entity definitions. Extract the game data again.";

#[test]
fn legacy_catalogs_explain_empty_item_skill_and_convoy_choices() -> Result<(), String> {
    let _app = IsolatedApp::new("en-US", "dark", WorkspaceMode::AutoLoad).with_legacy_catalog();
    let mut headless = support::start_headless();
    headless.press("role:tab[Inventory]")?;
    headless.press("id:unit-inventory-slot-0 >> role:button[Add]")?;
    headless.wait_for(DEFINITIONS_REQUIRED)?;
    headless.type_text("label:Search item name", "0xC001ECD5")?;
    headless.wait_for(DEFINITIONS_REQUIRED)?;
    assert!(!headless.screen().matches("id:item-option-0")?);
    headless.press("id:inspector-sheet-close >> role:button")?;
    headless.wait_for_gone("id:inspector-sheet", Duration::from_secs(3))?;
    headless.press("role:tab[Skills]")?;
    headless.press("id:unit-skills-arts >> role:button[Add]")?;
    headless.wait_for(DEFINITIONS_REQUIRED)?;
    headless.type_text("label:Search skill name", "0x06572A0C")?;
    headless.wait_for(DEFINITIONS_REQUIRED)?;
    assert!(!headless.screen().matches("id:skill-option-0")?);
    headless.press("id:inspector-sheet-close >> role:button")?;
    headless.wait_for_gone("id:inspector-sheet", Duration::from_secs(3))?;
    headless.press("role:button[Convoy]")?;
    headless.press("role:button[Add Item]")?;
    headless.wait_for(DEFINITIONS_REQUIRED)?;
    assert!(!headless.screen().matches("id:convoy-option-0")?);
    Ok(())
}

#[test]
fn descriptions_preserve_paragraphs_and_report_unresolved_effects() -> Result<(), String> {
    for (appearance, width, height) in [("light", 800.0, 600.0), ("dark", 1180.0, 740.0)] {
        let _app =
            IsolatedApp::new("en-US", appearance, WorkspaceMode::AutoLoad).with_verified_catalog();
        let mut headless = support::start_headless_at(width, height);
        headless.press("role:tab[Inventory]")?;
        headless.press("id:unit-inventory-slot-0 >> role:button[Add]")?;
        headless.type_text("label:Search item name", "Sword")?;
        headless.wait_for("id:item-option-0")?;
        headless.wait_for("id:item-option-1")?;
        assert!(headless.screen().matches("role:option[/0xCAC4F645/]")?);
        assert!(headless.screen().matches("role:option[/0x0333C954/]")?);
        headless.press("id:item-option-0")?;
        headless.wait_for("id:catalog-description")?;
        let screen = headless.screen();
        assert!(screen.texts().contains(&support::catalog::DESCRIPTION));
        assert!(
            screen
                .texts()
                .contains(&support::catalog::ENHANCED_DESCRIPTION)
        );
        assert!(!screen.texts().contains(&"enhanced_description"));
        let nodes = screen.layout_nodes();
        let description = nodes
            .iter()
            .find(|node| node.test_id.as_deref() == Some("catalog-description"))
            .expect("description region");
        assert!(
            description.bounds.size.height.0 > 0.0 && description.bounds.size.height.0 <= 160.5
        );
        assert!(description.bounds.size.width.0 <= width);
        headless.scroll("id:catalog-description", nsh_core::geometry::Points(1000.0))?;
        headless.wait_for("Some content is unresolved. This description may be incomplete.")?;
        headless.press("id:inspector-sheet-close >> role:button")?;
        headless.wait_for_gone("id:inspector-sheet", Duration::from_secs(3))?;
        headless.press("role:tab[Skills]")?;
        headless.press("id:unit-skills-arts >> role:button[Add]")?;
        headless.type_text("label:Search skill name", "0xCD7E6704")?;
        headless.wait_for("id:skill-option-0")?;
        headless.press("id:skill-option-0")?;
        headless.wait_for("id:catalog-description")?;
        assert!(
            headless
                .screen()
                .texts()
                .contains(&support::catalog::DESCRIPTION)
        );
    }
    Ok(())
}

#[test]
fn unavailable_skill_has_a_read_only_description_preview() -> Result<(), String> {
    let fixture =
        IsolatedApp::new("en-US", "dark", WorkspaceMode::AutoLoad).with_verified_catalog();
    let auto = fixture.workspace().expect("fixture workspace").join("Auto");
    let before = std::fs::read(&auto).map_err(|error| error.to_string())?;
    let mut app = support::start_headless_desktop();
    app.press("role:tab[Skills]")?;
    app.press("id:unit-skills-arts >> role:button[Add]")?;
    app.type_text("label:Search skill name", "0x00199DFE")?;
    app.wait_for("id:skill-option-0")?;
    assert!(
        !app.screen().matches("role:option[/0x00199DFE/]")?,
        "a unique displayed name does not need an internal ID suffix"
    );
    app.press_key("down")?;
    app.press_key("return")?;
    app.wait_for("id:catalog-description")?;
    assert!(
        app.screen()
            .texts()
            .contains(&support::catalog::DESCRIPTION)
    );
    assert!(!app.screen().enabled("role:button[/^Apply/]")?);
    app.press_key("return")?;
    assert!(!app.screen().enabled("role:button[/^Apply/]")?);
    app.press("id:inspector-sheet-close >> role:button")?;
    app.wait_for_gone("id:inspector-sheet", Duration::from_secs(3))?;
    assert!(!app.screen().matches("id:commit-dock")?);
    assert_eq!(
        std::fs::read(auto).map_err(|error| error.to_string())?,
        before
    );
    Ok(())
}

#[test]
fn description_missing_states_and_opaque_controls_remain_distinct_in_each_locale() {
    use fefw_assets::catalog::{
        CatalogMessageReference, CatalogTextContent, encode_versioned_catalog,
    };
    use fefw_ui::state::AppState;
    let directory = tempfile::tempdir().expect("fixture directory");
    for (locale, language) in [("en-US", "en"), ("zh-CN", "zh"), ("ja-JP", "ja")] {
        for (content, expected_key) in [
            (CatalogTextContent::NoReference, "catalog.no_description"),
            (
                CatalogTextContent::MissingResource(CatalogMessageReference {
                    source_path: format!("Msg/{language}/absent.msbt"),
                    label: "DESCRIPTION".to_owned(),
                }),
                "catalog.description_resource_missing",
            ),
            (
                CatalogTextContent::MissingLabel(CatalogMessageReference {
                    source_path: format!("Msg/{language}/fixture.msbt"),
                    label: "ABSENT_DESCRIPTION".to_owned(),
                }),
                "catalog.description_label_missing",
            ),
        ] {
            let mut catalog = support::catalog::archive(language);
            let entity = catalog
                .entities
                .iter_mut()
                .find(|entity| entity.hash == 0xCAC4_F645)
                .expect("sword entity");
            entity
                .texts
                .iter_mut()
                .find(|text| text.role == "description")
                .expect("description")
                .content = content;
            let root = directory.path().join(language);
            std::fs::create_dir_all(root.join(language)).expect("language directory");
            std::fs::write(
                root.join(language).join("catalog.rkyv"),
                encode_versioned_catalog(&catalog).expect("missing-state fixture"),
            )
            .expect("catalog fixture");
            let mut state = AppState::new_in_with_catalog(directory.path().join("app"), Some(root));
            state.set_app_language(locale).expect("switch language");
            let descriptions = state.item_descriptions(0xCAC4_F645);
            assert_eq!(descriptions[0].text, state.t(expected_key));
            assert_eq!(
                descriptions[1].text,
                format!(
                    "Strength {} for one turn.",
                    state.t("catalog.unresolved_content")
                )
            );
            assert!(descriptions[1].unresolved_controls);
        }
    }
}
