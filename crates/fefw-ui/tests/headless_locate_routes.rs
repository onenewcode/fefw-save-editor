use fefw_ui::application::workspace::{FieldId, FileId, OpaqueRecordId};
use fefw_ui::state::{AppState, DraftsStore, FeedbackStore, NavigationStore, WorkspaceStore};
use fefw_ui::ui::{ButtonSize, ButtonVariant, ui_button};
use fefw_ui::views::units::unit_growth::UnitSection;
use nsh_core::prelude::*;
use nsh_engine::{EngineConfig, Root};
use nsh_testing::Headless;

#[component]
fn LocateRoutes() -> impl IntoElement {
    let app_directory = tempfile::tempdir().expect("isolated app directory");
    let mut app_state = AppState::new_in(app_directory.path().to_path_buf());
    let file = FileId(7);
    app_state.current_file_id = Some(file);
    app_state.selected_unit_idx = 3;
    let state = stored(app_state);
    let navigation = NavigationStore::new();
    let drafts = DraftsStore::new(state);
    let feedback = FeedbackStore::new(None);
    let workspace = WorkspaceStore::new(state, navigation, drafts, feedback);
    let document = navigation.document(file);
    view()
        .child(ui_button(
            "Prepare filters",
            ButtonVariant::Secondary,
            ButtonSize::Sm,
            move || {
                document.unit_section.set(UnitSection::Inventory);
                document.roster_query.set("hidden unit".to_owned());
                document.convoy.query.set("hidden item".to_owned());
                document.convoy.category.set(4);
                document.convoy.page.set(3);
            },
        ))
        .children(
            [
                ("Locate level", "unit.level", Some(OpaqueRecordId(3))),
                ("Locate skills", "unit.skills", Some(OpaqueRecordId(3))),
                ("Locate items", "unit.items", Some(OpaqueRecordId(3))),
                ("Locate material", "convoy.slot.1001.qty", None),
            ]
            .into_iter()
            .map(move |(label, field, record)| {
                ui_button(label, ButtonVariant::Secondary, ButtonSize::Sm, move || {
                    state.with(|app| {
                        app.locate_field(Some(file), Some(&FieldId::new(field)), record)
                    });
                    workspace.revision.update(|revision| *revision += 1);
                })
            }),
        )
        .child(text(move || {
            format!(
                "Section {:?} record {} query {}",
                document.unit_section.get(),
                document.selected_unit.get(),
                document.roster_query.get()
            )
        }))
        .child(text(move || {
            format!(
                "Convoy {:?} slot {:?} category {} page {} query {}",
                document.convoy_partition.get(),
                document.convoy_selected.get(),
                document.convoy.category.get(),
                document.convoy.page.get(),
                document.convoy.query.get()
            )
        }))
        .child(text(move || {
            format!("Route {:?}", navigation.active_view.get())
        }))
}

#[test]
fn locating_fields_selects_their_sections_and_clears_filters_that_hide_them() -> Result<(), String>
{
    let mut app = Headless::start(EngineConfig::new(Root::of::<LocateRoutes>()))
        .map_err(|error| error.to_string())?;
    app.wait_for("Prepare filters")?;
    for (trigger, expected) in [
        ("Locate level", "Profile"),
        ("Locate skills", "Skills"),
        ("Locate items", "Inventory"),
    ] {
        app.press("Prepare filters")?;
        app.press(trigger)?;
        app.wait_for(&format!("text:Section {expected} record 3 query"))?;
        app.wait_for("text:Route Editor(Units)")?;
    }
    app.press("Prepare filters")?;
    app.press("Locate material")?;
    app.wait_for("text:Convoy Stacks slot Some(1001) category 0 page 0 query")?;
    app.wait_for("text:Route Editor(Convoy)")?;
    Ok(())
}
