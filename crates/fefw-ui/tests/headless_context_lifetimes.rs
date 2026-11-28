//! Workspace disposal and live overlay copy contracts for the context architecture.

use fefw_ui::application::workspace::FileId;
use fefw_ui::state::NavigationStore;
use fefw_ui::ui::{ButtonSize, ButtonVariant, DirectoryDialogProps, directory_dialog, ui_button};
use nsh_core::prelude::*;
use nsh_engine::{EngineConfig, Root};
use nsh_testing::Headless;

#[component]
fn WorkspaceLifetimeFixture() -> impl IntoElement {
    let navigation = NavigationStore::new();
    let generation = signal(0u64);
    let previous = stored(None::<Signal<usize>>);
    view()
        .child(ui_button(
            "Replace workspace",
            ButtonVariant::Secondary,
            ButtonSize::Sm,
            move || {
                previous.replace(Some(navigation.document(FileId(1)).selected_unit));
                navigation.reset();
                generation.update(|value| *value += 1);
            },
        ))
        .child(dynamic(move || {
            let generation = generation.get();
            untracked(|| {
                navigation.attach_workspace();
                navigation
                    .document(FileId(1))
                    .selected_unit
                    .set(generation as usize);
                view().child(text(move || {
                    format!(
                        "Current record {}",
                        navigation.document(FileId(1)).selected_unit.get()
                    )
                }))
            })
        }))
        .child(ui_button(
            "Check disposal",
            ButtonVariant::Secondary,
            ButtonSize::Sm,
            move || {
                assert!(
                    previous
                        .with(|previous| previous.is_some_and(|signal| signal.try_get().is_none())),
                    "the departing workspace's file signals were disposed"
                );
                assert!(
                    navigation
                        .document(FileId(1))
                        .selected_unit
                        .try_get()
                        .is_some(),
                    "the replacement file signals remain alive"
                );
            },
        ))
}

#[component]
fn DirectoryCopyFixture() -> impl IntoElement {
    let open = signal(true);
    let path = signal("retained path".to_owned());
    let error = signal(Some("First failure".to_owned()));
    let translated = signal(false);
    view().child(directory_dialog(
        open,
        path,
        error,
        move || DirectoryDialogProps {
            title: if translated.get() {
                "Translated folder"
            } else {
                "Folder"
            }
            .to_owned(),
            description: "Description".to_owned(),
            path_label: "Folder path".to_owned(),
            placeholder: "Path".to_owned(),
            confirm_text: "Update failure".to_owned(),
            cancel_text: "Cancel".to_owned(),
        },
        move || {
            error.set(Some("Second failure".to_owned()));
            translated.set(true);
        },
        move || open.set(false),
    ))
}

#[test]
fn replacing_workspace_disposes_its_file_signals_and_keeps_new_state() -> Result<(), String> {
    let mut app = Headless::start(EngineConfig::new(Root::of::<WorkspaceLifetimeFixture>()))
        .map_err(|error| error.to_string())?;
    app.wait_for("Current record 0")?;
    for record in 1..=3 {
        app.press("Replace workspace")?;
        app.wait_for(&format!("Current record {record}"))?;
        app.press("Check disposal")?;
    }
    Ok(())
}

#[test]
fn directory_copy_and_errors_update_without_replacing_the_input() -> Result<(), String> {
    let mut app = Headless::start(EngineConfig::new(Root::of::<DirectoryCopyFixture>()))
        .map_err(|error| error.to_string())?;
    app.wait_for("First failure")?;
    let input = app
        .screen()
        .layout_nodes()
        .into_iter()
        .find(|node| node.kind == nsh_core::ViewKind::Input)
        .expect("path input")
        .id;
    app.press("Update failure")?;
    app.wait_for("Second failure")?;
    app.wait_for("role:dialog[Translated folder]")?;
    assert_eq!(
        app.screen().input_text("label:Folder path")?,
        Some("retained path")
    );
    assert_eq!(
        app.screen()
            .layout_nodes()
            .into_iter()
            .find(|node| node.kind == nsh_core::ViewKind::Input)
            .expect("path input")
            .id,
        input
    );
    Ok(())
}
