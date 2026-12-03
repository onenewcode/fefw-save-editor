//! The settings dialog exposes system open actions without a filesystem path.

mod support;

use std::path::Path;

use fefw_ui::app::{FefwSaveEditorApp, FefwSaveEditorAppProps};
use nsh_core::file_dialog::FileRequest;
use nsh_core::prelude::SharedString;
use nsh_engine::{EngineConfig, Root};
use nsh_testing::{Headless, LayoutNode};
use support::{IsolatedApp, WorkspaceMode, start_headless_desktop};

fn node(app: &Headless, test_id: &str) -> LayoutNode {
    app.screen()
        .layout_nodes()
        .into_iter()
        .find(|node| node.test_id.as_deref() == Some(test_id) && !node.hidden)
        .unwrap_or_else(|| panic!("{test_id} must have visible geometry"))
}

fn start_with_log_error(app_dir: &Path, error: Option<&str>) -> Headless {
    let app_dir = SharedString::from(app_dir.to_string_lossy().into_owned());
    let log_error = error.map(|error| SharedString::from(error.to_owned()));
    let mut app = Headless::start(EngineConfig::new(Root::new::<FefwSaveEditorApp>(
        move || FefwSaveEditorAppProps {
            app_dir: Some(app_dir.clone()).into(),
            catalog_dir: None.into(),
            log_error: log_error.clone().into(),
        },
    )))
    .expect("headless editor starts");
    app.wait_for("id:app-root").expect("app root");
    app
}

#[test]
fn settings_opens_the_log_without_showing_its_path() -> Result<(), String> {
    let fixture = IsolatedApp::new("en-US", "light", WorkspaceMode::AutoLoad);
    let log_file = fixture.app_dir().join("logs/fefw-editor.log");
    std::fs::create_dir_all(log_file.parent().expect("log parent"))
        .map_err(|error| error.to_string())?;
    std::fs::write(&log_file, b"line\n").map_err(|error| error.to_string())?;

    let mut app = start_headless_desktop();
    app.wait_for("Character Roster")?;
    app.press("id:open-settings >> role:button")?;
    app.wait_for("id:settings-logging")?;
    assert!(
        !app.screen().matches("text:General")? && !app.screen().matches("text:Logs")?,
        "the compact prototype has one preference list without section headings"
    );
    assert!(
        !app.screen().matches("id:settings-log-path")?,
        "the settings surface does not expose a filesystem path"
    );

    app.on_pick_paths(Vec::new())?;
    app.press("id:settings-log-open")?;
    app.press("id:settings-log-reveal")?;
    let requests = app.screen().file_requests();
    assert!(
        requests.iter().any(|request| matches!(
            request,
            FileRequest::OpenPath(path) if path == &log_file
        )),
        "open log requests the current file: {requests:?}"
    );
    let directory = log_file.parent().expect("log parent");
    assert!(
        requests.iter().any(|request| matches!(
            request,
            FileRequest::RevealPath(path) if path == directory
        )),
        "show folder requests the log directory: {requests:?}"
    );
    Ok(())
}

#[test]
fn missing_and_unwritable_logs_stay_visible_and_actionable() -> Result<(), String> {
    let fixture = IsolatedApp::new("en-US", "light", WorkspaceMode::AutoLoad);
    let mut app = start_headless_desktop();
    app.wait_for("Character Roster")?;
    app.press("id:open-settings >> role:button")?;
    app.wait_for("id:settings-log-missing")?;
    assert!(
        app.screen().press_target("id:settings-log-open")?.is_none(),
        "open is disabled before the first log line"
    );

    let mut app = start_with_log_error(fixture.app_dir(), Some("Permission denied"));
    app.wait_for("Character Roster")?;
    app.press("id:open-settings >> role:button")?;
    app.wait_for("id:settings-log-error")?;
    app.wait_for("text:Permission denied")?;
    assert!(
        app.screen()
            .press_target("id:settings-log-reveal")?
            .is_some(),
        "the folder action remains available when the file fails"
    );
    Ok(())
}

#[test]
fn logging_startup_failure_tracks_language_changes() -> Result<(), String> {
    let fixture = IsolatedApp::new("en-US", "light", WorkspaceMode::AutoLoad);
    let mut app = start_with_log_error(fixture.app_dir(), Some("Permission denied"));
    app.wait_for("Character Roster")?;
    app.press("id:open-settings >> role:button")?;
    app.wait_for("The log file cannot be written; the editor remains usable.")?;

    support::select_setting(&mut app, "language", "简体中文")?;
    app.wait_for("日志文件无法写入，应用仍可使用。")?;
    assert!(
        !app.screen()
            .texts()
            .contains(&"The log file cannot be written; the editor remains usable."),
        "the startup failure description follows the selected interface language"
    );
    app.wait_for("text:Permission denied")?;
    Ok(())
}

#[test]
fn log_action_failures_track_language_changes() -> Result<(), String> {
    for (action, english, chinese) in [
        (
            "settings-log-open",
            "The log could not be opened",
            "无法打开日志",
        ),
        (
            "settings-log-reveal",
            "The log folder could not be shown",
            "无法显示日志文件夹",
        ),
    ] {
        let fixture = IsolatedApp::new("en-US", "light", WorkspaceMode::AutoLoad);
        let log_file = fixture.app_dir().join("logs/fefw-editor.log");
        std::fs::create_dir_all(log_file.parent().expect("log parent"))
            .map_err(|error| error.to_string())?;
        std::fs::write(log_file, b"line\n").map_err(|error| error.to_string())?;
        let mut app = start_headless_desktop();
        app.wait_for("Character Roster")?;
        app.press("id:open-settings >> role:button")?;
        // File-manager requests fail in the default headless environment.
        app.press(&format!("id:{action}"))?;
        app.wait_for(english)?;

        support::select_setting(&mut app, "language", "简体中文")?;
        app.wait_for(chinese)?;
        assert!(
            !app.screen().texts().contains(&english),
            "{action} failure follows the selected interface language"
        );
    }
    Ok(())
}

#[test]
fn settings_rows_share_one_control_lane_and_section_rhythm() -> Result<(), String> {
    let _fixture = IsolatedApp::new("en-US", "light", WorkspaceMode::AutoLoad);
    let mut app = start_headless_desktop();
    app.wait_for("Character Roster")?;
    app.press("id:open-settings >> role:button")?;
    app.wait_for("id:settings-panel")?;

    let panel = node(&app, "settings-panel");
    let content = node(&app, "settings-content");
    let general = node(&app, "settings-general");
    let logging = node(&app, "settings-logging");
    let appearance = node(&app, "settings-appearance");
    let language = node(&app, "settings-language");
    let log_actions = node(&app, "settings-log-actions");
    let log_row = node(&app, "settings-logging");
    let footer = node(&app, "settings-footer");

    assert!(
        content.bounds.origin.x.0 > panel.bounds.origin.x.0
            && content.bounds.right().0 < panel.bounds.right().0,
        "settings content sits inside the panel's inline padding"
    );
    assert!(
        (general.bounds.origin.x.0 - logging.bounds.origin.x.0).abs() <= 0.5,
        "preferences and logs share one list leading edge"
    );
    for (name, lane) in [("appearance", &appearance), ("language", &language)] {
        assert!(
            (lane.bounds.origin.x.0 - log_actions.bounds.origin.x.0).abs() <= 0.5
                && (lane.bounds.right().0 - log_actions.bounds.right().0).abs() <= 0.5,
            "{name} and the log actions share one control lane"
        );
    }
    assert!(
        general.bounds.bottom().0 <= log_row.bounds.origin.y.0,
        "the log row follows the preference rows without overlap"
    );
    assert!(
        logging.bounds.bottom().0 <= footer.bounds.origin.y.0,
        "the footer follows the Logs section without overlap"
    );
    Ok(())
}
