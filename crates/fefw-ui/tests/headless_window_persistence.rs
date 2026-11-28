//! Native placement restoration, debounced persistence and owner cancellation.

use std::path::Path;
use std::time::{Duration, SystemTime};

use fefw_ui::config::AppConfig;
use fefw_ui::state::{AppState, DraftsStore, FeedbackStore, NavigationStore, WorkspaceStore};
use fefw_ui::ui::{ButtonSize, ButtonVariant, ui_button};
use nsh_core::desktop::{WindowMode, WindowPlacement};
use nsh_core::element::desktop::window as desktop_window;
use nsh_core::platform::{Environment, Idiom, Os};
use nsh_core::prelude::*;
use nsh_engine::{Clock, EngineConfig, Root};
use nsh_testing::Headless;

#[derive(Debug, Clone, PartialEq, Props)]
pub struct WindowPersistenceHarnessProps {
    pub directory: String,
}

#[component]
fn WindowPersistenceHarness(props: WindowPersistenceHarnessProps) -> impl IntoElement {
    desktop_window()
        .id("main")
        .default_size(window())
        .content(move || {
            let mounted = signal(true);
            let directory = props.directory.clone();
            view()
                .flex_1()
                .child(ui_button(
                    "Dispose controller",
                    ButtonVariant::Secondary,
                    ButtonSize::Sm,
                    move || mounted.set(false),
                ))
                .child(when(
                    move || mounted.get(),
                    move || {
                        let state = stored(AppState::new_in(directory.clone().into()));
                        let drafts = DraftsStore::new(state);
                        let navigation = NavigationStore::new();
                        let feedback = FeedbackStore::new(None);
                        let workspace = WorkspaceStore::new(state, navigation, drafts, feedback);
                        fefw_ui::state::window::install(workspace, drafts);
                        text("Window fixture")
                    },
                ))
        })
}

fn start() -> Result<(tempfile::TempDir, Headless, Vec<u8>), String> {
    let directory = tempfile::tempdir().map_err(|error| error.to_string())?;
    let placement = WindowPlacement::new(
        WindowMode::Normal,
        Bounds::new(
            Point::new(px(40.0), px(50.0)),
            Size::new(px(1024.0), px(680.0)),
        ),
    );
    let config = AppConfig {
        current_language: Some("en-US".to_owned()),
        theme_mode: Some("light".to_owned()),
        window_placement: Some(placement),
        ..AppConfig::default()
    };
    let original = serde_json::to_vec(&config).map_err(|error| error.to_string())?;
    std::fs::write(directory.path().join("config.json"), &original)
        .map_err(|error| error.to_string())?;
    let path = directory.path().display().to_string();
    let mut app = Headless::start(EngineConfig {
        viewport: Size::new(px(800.0), px(600.0)),
        environment: Environment {
            os: Os::MacOs,
            idiom: Idiom::Desktop,
            ..Environment::default()
        },
        clock: Clock::manual(SystemTime::UNIX_EPOCH),
        ..EngineConfig::new(Root::new::<WindowPersistenceHarness>(move || {
            WindowPersistenceHarnessProps {
                directory: path.clone(),
            }
        }))
    })
    .map_err(|error| error.to_string())?;
    app.wait_for("Window fixture")?;
    app.run_for(Duration::from_millis(200))?;
    assert_eq!(
        app.window_state("main")?.expect("main window").placement,
        placement
    );
    assert_eq!(
        read_config(directory.path())?,
        original,
        "restoring the saved placement must not publish startup bounds"
    );
    Ok((directory, app, original))
}

fn read_config(directory: &Path) -> Result<Vec<u8>, String> {
    std::fs::read(directory.join("config.json")).map_err(|error| error.to_string())
}

fn saved_placement(directory: &Path) -> Result<WindowPlacement, String> {
    let config: AppConfig =
        serde_json::from_slice(&read_config(directory)?).map_err(|error| error.to_string())?;
    config
        .window_placement
        .ok_or_else(|| "missing persisted window placement".to_owned())
}

#[test]
fn resize_bursts_save_only_the_final_placement_and_skip_identical_updates() -> Result<(), String> {
    let (directory, mut app, original) = start()?;
    for width in [1060.0, 1100.0, 1140.0] {
        app.set_viewport(Size::new(px(width), px(700.0)))?;
        app.run_for(Duration::from_millis(80))?;
        assert_eq!(
            read_config(directory.path())?,
            original,
            "a resize burst must not write intermediate placements"
        );
    }
    app.run_for(Duration::from_millis(200))?;
    assert_eq!(read_config(directory.path())?, original);
    app.run_for(Duration::from_millis(200))?;
    let expected = app.window_state("main")?.expect("main window").placement;
    assert_eq!(saved_placement(directory.path())?, expected);
    assert_eq!(expected.bounds.size, Size::new(px(1140.0), px(700.0)));
    let mut unchanged = read_config(directory.path())?;
    unchanged.push(b'\n');
    std::fs::write(directory.path().join("config.json"), &unchanged)
        .map_err(|error| error.to_string())?;
    app.set_viewport(expected.bounds.size)?;
    app.run_for(Duration::from_millis(500))?;
    assert_eq!(
        read_config(directory.path())?,
        unchanged,
        "an identical placement must not rewrite the configuration"
    );
    Ok(())
}

#[test]
fn returning_to_saved_bounds_cancels_pending_write_and_close_flushes_the_latest()
-> Result<(), String> {
    let (directory, mut app, original) = start()?;
    app.set_viewport(Size::new(px(1140.0), px(700.0)))?;
    app.run_for(Duration::from_millis(200))?;
    app.set_viewport(Size::new(px(1024.0), px(680.0)))?;
    app.run_for(Duration::from_millis(500))?;
    assert_eq!(
        read_config(directory.path())?,
        original,
        "returning to saved bounds cancels the pending write"
    );
    app.set_viewport(Size::new(px(1170.0), px(720.0)))?;
    app.run_for(Duration::from_millis(200))?;
    let latest = app.window_state("main")?.expect("main window").placement;
    assert_eq!(read_config(directory.path())?, original);
    app.press_window_close("main")?;
    assert_eq!(
        saved_placement(directory.path())?,
        latest,
        "closing flushes the latest placement before its timer fires"
    );
    Ok(())
}

#[test]
fn disposing_the_window_owner_cancels_the_scheduled_save() -> Result<(), String> {
    let (directory, mut app, original) = start()?;
    app.set_viewport(Size::new(px(1140.0), px(700.0)))?;
    app.run_for(Duration::from_millis(200))?;
    app.press("role:button[Dispose controller]")?;
    app.wait_for_gone("Window fixture", Duration::from_secs(1))?;
    app.run_for(Duration::from_millis(400))?;
    assert_eq!(
        read_config(directory.path())?,
        original,
        "disposed owners must not retain a configuration write task"
    );
    Ok(())
}
