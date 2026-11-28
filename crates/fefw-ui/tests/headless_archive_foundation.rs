//! Native confirmation, transient feedback and bounded archive presentation contracts.

mod support;

use std::time::Duration;

use fefw_ui::ui::{
    ButtonSize, ButtonVariant, ConfirmDialogProps, DialogVariant, ui_alert_dialog, ui_button,
    ui_toast_stack,
};
use nsh_core::element::desktop::window as desktop_window;
use nsh_core::prelude::*;
use nsh_engine::{Clock, EngineConfig, Root};
use nsh_testing::{DialogAnswer, Headless};
use support::{IsolatedApp, WorkspaceMode, start_headless_at};

#[derive(Debug, Clone, PartialEq, Props)]
pub struct HistoryHarnessProps {
    pub directory: String,
}

#[component]
fn HistoryHarness(props: HistoryHarnessProps) -> impl IntoElement {
    let directory = std::path::PathBuf::from(props.directory);
    let mut app = fefw_ui::state::AppState::new_in(directory.join("app"));
    app.load_folder(directory.join("saves"))
        .expect("history fixture opens");
    let feedback = fefw_ui::state::FeedbackStore::new(None);
    view()
        .flex_1()
        .child(fefw_ui::views::history::history_list_pane(
            stored(app),
            feedback,
            signal(fefw_ui::state::HistorySubMode::List),
            signal(String::new()),
            signal(true),
        ))
}

#[component]
fn FeedbackHarness() -> impl IntoElement {
    desktop_window()
        .id("main")
        .default_size(window())
        .content(feedback_surface)
}

fn feedback_surface() -> impl IntoElement {
    let open = signal(false);
    let confirmed = signal(0_u32);
    let cancelled = signal(0_u32);
    let feedback = fefw_ui::state::FeedbackStore::new(None);
    view()
        .flex_1()
        .child(text(move || format!("Confirmed {}", confirmed.get())))
        .child(text(move || format!("Cancelled {}", cancelled.get())))
        .child(ui_button(
            "Confirm action",
            ButtonVariant::Secondary,
            ButtonSize::Md,
            move || open.set(true),
        ))
        .child(ui_button(
            "Notify",
            ButtonVariant::Secondary,
            ButtonSize::Md,
            move || feedback.success("Saved test workspace".to_owned()),
        ))
        .child(ui_button(
            "Fail action",
            ButtonVariant::Secondary,
            ButtonSize::Md,
            move || feedback.error("Test operation failed".to_owned()),
        ))
        .child(when(
            move || {
                feedback
                    .message
                    .with(|message| message.as_ref().is_some_and(|(_, error)| *error))
            },
            move || {
                view()
                    .child(text(move || {
                        feedback.message.with(|message| {
                            message
                                .as_ref()
                                .map(|(text, _)| text.clone())
                                .unwrap_or_default()
                        })
                    }))
                    .child(ui_button(
                        "Dismiss error",
                        ButtonVariant::Ghost,
                        ButtonSize::Sm,
                        move || feedback.message.set(None),
                    ))
            },
        ))
        .child(ui_alert_dialog(
            open,
            ConfirmDialogProps {
                title: "Discard test changes".to_owned(),
                message: "Only the selected test workspace changes are discarded.".to_owned(),
                variant: DialogVariant::Danger,
                confirm_text: "Discard".to_owned(),
                cancel_text: "Cancel".to_owned(),
            },
            move || confirmed.update(|count| *count += 1),
            move || cancelled.update(|count| *count += 1),
        ))
        .child(ui_toast_stack(feedback.toasts))
}

fn start_feedback_harness() -> Result<Headless, String> {
    let mut config = EngineConfig::new(Root::of::<FeedbackHarness>());
    config.clock = Clock::manual(std::time::SystemTime::UNIX_EPOCH);
    config.environment.reduce_motion = true;
    config.environment.os = nsh_core::platform::Os::MacOs;
    config.environment.idiom = nsh_core::platform::Idiom::Desktop;
    Headless::start(config).map_err(|error| error.to_string())
}

#[test]
fn native_confirmation_cancels_and_confirms_once_per_request() -> Result<(), String> {
    let mut app = start_feedback_harness()?;
    app.answer_dialogs_myself();
    app.wait_for("Confirmed 0")?;
    app.press("Confirm action")?;
    let dialog = app
        .pending_dialog()
        .expect("native confirmation is pending");
    assert_eq!(dialog.title.as_deref(), Some("Discard test changes"));
    assert!(dialog.buttons.iter().any(|button| button.text == "Discard"
        && button.style == nsh_core::element::DialogButtonStyle::Destructive));
    app.answer_dialog(DialogAnswer::Dismiss)?;
    app.wait_for("Cancelled 1")?;
    app.wait_for("Confirmed 0")?;
    app.press("Confirm action")?;
    app.answer_dialog(DialogAnswer::Press("Discard".to_owned()))?;
    app.wait_for("Confirmed 1")?;
    assert!(app.pending_dialog().is_none());
    app.run_for(Duration::from_millis(200))?;
    app.wait_for("Confirmed 1")?;
    Ok(())
}

#[test]
fn notifications_pause_under_pointer_and_expire_after_leaving() -> Result<(), String> {
    let mut app = start_feedback_harness()?;
    app.wait_for("Notify")?;
    app.press("Notify")?;
    app.wait_for("Saved test workspace")?;
    app.hover("Saved test workspace")?;
    app.run_for(Duration::from_secs(4))?;
    assert!(app.screen().matches("Saved test workspace")?);
    app.hover("Confirmed 0")?;
    app.run_for(Duration::from_secs(4))?;
    assert!(!app.screen().matches("Saved test workspace")?);
    Ok(())
}

#[test]
fn repeated_identical_feedback_is_visible_after_dismissal_or_expiry() -> Result<(), String> {
    let mut app = start_feedback_harness()?;
    app.wait_for("Fail action")?;
    for _ in 0..2 {
        app.press("Fail action")?;
        app.wait_for("Test operation failed")?;
        app.press("Dismiss error")?;
        app.wait_for_gone("Test operation failed", Duration::from_secs(1))?;
    }
    for _ in 0..2 {
        app.press("Notify")?;
        app.wait_for("Saved test workspace")?;
        app.hover("Confirmed 0")?;
        app.run_for(Duration::from_secs(4))?;
        assert!(!app.screen().matches("Saved test workspace")?);
    }
    Ok(())
}

#[test]
fn economy_content_stays_bounded_and_classic_uses_radio_semantics() -> Result<(), String> {
    let _isolated = IsolatedApp::new("en-US", "dark", WorkspaceMode::AutoLoad);
    let mut app = start_headless_at(1180.0, 740.0);
    app.press("role:button[Resources]")?;
    app.wait_for("Treasury & Game Currencies")?;
    app.wait_for("role:radio[/Classic/]")?;
    assert!(app.screen().matches("role:radio[/Casual/]")?);
    let nodes = app.screen().layout_nodes();
    let title = nodes
        .iter()
        .find(|node| {
            node.text
                .as_ref()
                .is_some_and(|text| text.text.visible_text() == "Treasury & Game Currencies")
        })
        .expect("economy title exists");
    let width = nodes
        .iter()
        .find(|node| node.id == title.parent)
        .expect("economy heading container exists")
        .bounds
        .size
        .width
        .0;
    assert!(
        width <= 680.5,
        "economy forms cap the reading width, found {width}"
    );
    Ok(())
}

#[test]
fn history_virtualizes_large_catalogs_and_recycles_the_last_row() -> Result<(), String> {
    let directory = tempfile::tempdir().map_err(|error| error.to_string())?;
    std::fs::create_dir_all(directory.path().join("saves")).map_err(|error| error.to_string())?;
    std::fs::write(
        directory.path().join("saves/Auto"),
        support::synthetic_save_bytes(),
    )
    .map_err(|error| error.to_string())?;
    let mut fixture = fefw_ui::state::AppState::new_in(directory.path().join("app"));
    fixture
        .load_folder(directory.path().join("saves"))
        .expect("load fixture workspace");
    let mut repository = fefw_ui::application::storage::history::HistoryRepository::open(
        fixture
            .history_repo
            .as_ref()
            .expect("fixture history")
            .history_dir(),
        fixture
            .workspace()
            .expect("fixture workspace")
            .workspace_id(),
    )
    .map_err(|error| error.to_string())?;
    for _ in 1..200 {
        repository
            .publish_version(
                fefw_ui::application::history::VersionSourceKind::Save,
                &[],
                None,
                None,
            )
            .map_err(|error| error.to_string())?;
    }
    drop(repository);
    drop(fixture);
    let path = directory.path().to_string_lossy().into_owned();
    let mut config = EngineConfig::new(Root::new::<HistoryHarness>(move || HistoryHarnessProps {
        directory: path.clone(),
    }));
    config.viewport = Size::new(px(800.0), px(600.0));
    let mut app = Headless::start(config).map_err(|error| error.to_string())?;
    app.wait_for("role:button[/Version #200 · /]")?;
    assert!(
        app.screen().layout_nodes().len() < 350,
        "a 200-version catalog mounts only its viewport"
    );
    app.scroll("id:history-versions", px(50_000.0))?;
    app.wait_for("role:button[/Version #1 · /]")?;
    app.press("role:button[/Version #1 · /]")?;
    assert!(
        !app.screen().enabled("role:button[Delete…]")?,
        "the recycled baseline row preserves delete protection"
    );
    assert!(app.screen().layout_nodes().len() < 350);
    Ok(())
}
