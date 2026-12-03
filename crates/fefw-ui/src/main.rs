//! FEFW Save Editor: Longbridge NSH Pure-Rust Native Desktop Application Entry Point
//! Fire Emblem: Fortune's Weave Save Studio (Cross-Platform: macOS, Windows, Linux)

use std::path::PathBuf;

use tracing_subscriber::fmt::writer::MakeWriterExt;

#[cfg(target_os = "macos")]
use nsh_platform_macos::{AppOptions, AppSource, Root, run_app};

#[cfg(target_os = "windows")]
use nsh_platform_windows::{AppOptions, AppSource, Root, run_app};

#[cfg(target_os = "linux")]
use nsh_platform_linux::{AppOptions, AppSource, Root, run_app};

use fefw_ui::app::FefwSaveEditorApp;
use fefw_ui::config::AppConfig;
use fefw_ui::logging::init_file_logging;
use fefw_ui::paths::AppPaths;

fn main() -> impl std::process::Termination {
    // 1. Resolve paths for configuration and logging before starting the editor.
    let paths = AppPaths::discover();
    let config_file = paths.config_file();

    // 2. Initialize tracing with stderr and a bounded, rotating log file in the app folder.
    let file_logging = init_file_logging(&paths);
    if let Err(error) = &file_logging {
        eprintln!("Could not enable file logging: {error}");
    }
    let subscriber = tracing_subscriber::fmt().with_env_filter(
        tracing_subscriber::EnvFilter::try_from_default_env()
            .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
    );
    let _ = match &file_logging {
        Ok(guard) => subscriber
            .with_ansi(false)
            .with_writer(std::io::stderr.and(guard.writer()))
            .try_init(),
        Err(_) => subscriber.try_init(),
    };

    tracing::info!(
        app_dir = %paths.root().display(),
        log_file = %paths.log_file().display(),
        file_logging = file_logging.is_ok(),
        "starting FEFW Save Editor Longbridge NSH desktop application"
    );

    // 3. Inspect the optional workspace-folder command line argument.
    if let Some(arg) = std::env::args_os().nth(1) {
        let path = PathBuf::from(arg);
        if path.is_dir() {
            let mut cfg = AppConfig::load_from(&config_file);
            cfg.remember_game_folder(path.clone());
            if let Err(message) = cfg.save_to(&config_file) {
                tracing::error!(%message, "failed to persist the requested workspace folder");
            }
            tracing::info!(path = %path.display(), "configured workspace folder from CLI argument");
        }
    }

    let root_log_error = file_logging.as_ref().err().cloned();
    let root = Root::new::<FefwSaveEditorApp>(move || {
        let log_error = root_log_error
            .as_ref()
            .map(|error| nsh_core::prelude::SharedString::from(error.clone()));
        fefw_ui::app::FefwSaveEditorAppProps {
            app_dir: None.into(),
            catalog_dir: None.into(),
            log_error: log_error.into(),
        }
    })
    .app_id("io.github.fefw-save-editor");

    let options = AppOptions {
        app_id: "io.github.fefw-save-editor".to_string(),
        title: "FEFW Save Editor".to_string(),
        size: fefw_ui::state::window::DEFAULT_WINDOW_SIZE,
        ..Default::default()
    };

    run_app(AppSource::Rust(root), options)
}
