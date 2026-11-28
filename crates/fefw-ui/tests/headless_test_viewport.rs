//! Desktop test resizing follows the app's initial native placement restoration.

mod support;

use fefw_ui::config::AppConfig;
use nsh_core::desktop::{WindowMode, WindowPlacement};
use nsh_core::prelude::*;

#[test]
fn desktop_fixture_resizes_the_real_window_after_default_or_saved_placement() -> Result<(), String>
{
    for saved in [
        None,
        Some(WindowPlacement::new(
            WindowMode::Normal,
            Bounds::new(
                Point::new(px(60.0), px(80.0)),
                Size::new(px(1000.0), px(720.0)),
            ),
        )),
    ] {
        let fixture = support::IsolatedApp::new("en-US", "light", support::WorkspaceMode::AutoLoad);
        let path = fixture.app_dir().join("config.json");
        let mut config: AppConfig =
            serde_json::from_slice(&std::fs::read(&path).map_err(|error| error.to_string())?)
                .map_err(|error| error.to_string())?;
        config.window_placement = saved;
        std::fs::write(
            &path,
            serde_json::to_vec(&config).map_err(|error| error.to_string())?,
        )
        .map_err(|error| error.to_string())?;

        let mut app = support::start_headless_desktop();
        app.first_render()?;
        assert_eq!(app.window_ids()?, ["main"]);
        let main = app
            .window_state("main")?
            .expect("the app's actual main window exists");
        let requested = Size::new(px(1280.0), px(840.0));
        assert_eq!(main.content_bounds.size, requested);
        assert_eq!(main.placement.bounds.size, requested);
        let root = app
            .screen()
            .layout_nodes()
            .into_iter()
            .find(|node| node.test_id.as_deref() == Some("app-root"))
            .expect("app-root has a native layout");
        assert_eq!(root.bounds.size, requested);
        if let Some(saved) = saved {
            assert_eq!(main.placement.bounds.origin, saved.bounds.origin);
        }
    }
    Ok(())
}
