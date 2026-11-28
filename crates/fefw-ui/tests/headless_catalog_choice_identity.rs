use std::rc::Rc;
use std::time::Duration;

use fefw_ui::ui::catalog_picker::{CatalogChoice, CatalogChoicesProps, catalog_choices};
use fefw_ui::ui::{CandidateAvailability, CandidateUnknownReason};
use nsh_core::keymap::When;
use nsh_core::prelude::*;
use nsh_engine::{EngineConfig, Root};
use nsh_testing::Headless;

#[component]
fn ChoiceIdentityHarness() -> impl IntoElement {
    let translated = signal(false);
    let query = signal(String::new());
    let selected = signal(None::<u32>);
    let previewed = signal(None::<u32>);
    let choices = computed(move || {
        let translated = translated.get();
        let query = query.get().to_lowercase();
        let mut entries = vec![
            CatalogChoice {
                id: 1,
                label: if translated { "Zulu" } else { "Alpha" }.to_owned(),
                detail: String::new(),
                availability: CandidateAvailability::Available,
            },
            CatalogChoice {
                id: 2,
                label: if translated { "Alpha" } else { "Zulu" }.to_owned(),
                detail: String::new(),
                availability: CandidateAvailability::Unknown(
                    CandidateUnknownReason::MissingMetadata,
                ),
            },
        ];
        entries.retain(|choice| choice.label.to_lowercase().contains(&query));
        entries.sort_by(|left, right| left.label.cmp(&right.label));
        entries
    });
    on_key_with(
        "f6",
        KeyOptions {
            when: When::Always,
            over_focused: true,
            ..KeyOptions::default()
        },
        move |_| translated.update(|value| *value = !*value),
    );
    view()
        .flex_1()
        .flex_col()
        .child(catalog_choices(CatalogChoicesProps {
            query,
            choices,
            selected,
            search_label: "Search choices".into(),
            empty_label: "No choices".into(),
            test_prefix: "choice",
            on_preview: Some(Rc::new(move |id| previewed.set(Some(id)))),
        }))
        .child(text(move || {
            format!(
                "Selected {:?}, preview {:?}",
                selected.get(),
                previewed.get()
            )
        }))
}

#[test]
fn language_reordering_preserves_highlight_selection_and_search_focus() -> Result<(), String> {
    let mut app = Headless::start(EngineConfig::new(Root::of::<ChoiceIdentityHarness>()))
        .map_err(|error| error.to_string())?;
    app.wait_for("role:option[/Alpha/]")?;
    let input_before = app
        .screen()
        .layout_nodes()
        .into_iter()
        .find(|node| node.test_id.as_deref() == Some("catalog-search"))
        .expect("search input")
        .id;
    app.press_key("down")?;
    app.press_key("return")?;
    app.wait_for("Selected Some(1), preview Some(1)")?;
    app.press_key("f6")?;
    app.wait_until(
        "translated identity keeps both current and selected",
        Duration::from_secs(3),
        |screen| {
            screen
                .accessibility_state("role:option[/Zulu/]")
                .is_ok_and(|state| state.current.is_some() && state.selected)
        },
    )?;
    let input_after = app
        .screen()
        .layout_nodes()
        .into_iter()
        .find(|node| node.test_id.as_deref() == Some("catalog-search"))
        .expect("retained search input")
        .id;
    assert_eq!(
        input_before, input_after,
        "language does not remount the search field"
    );
    app.press_key("return")?;
    app.wait_for("Selected Some(1), preview Some(1)")?;
    app.press_key("down")?;
    app.press_key("return")?;
    app.wait_for("Selected Some(2), preview Some(2)")?;
    assert!(
        app.screen()
            .accessibility_state("role:option[/Alpha/]")?
            .selected,
        "unknown availability is inspectable"
    );
    app.type_text("label:Search choices", "no match")?;
    app.wait_for("No choices")?;
    app.wait_for("Selected None, preview Some(2)")?;
    Ok(())
}
