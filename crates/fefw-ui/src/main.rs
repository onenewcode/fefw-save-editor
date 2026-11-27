//! FEFW Save Editor: Longbridge NSH Pure-Rust Native Desktop Application Entry Point
//! Fire Emblem: Fortune's Weave Save Studio (Cross-Platform: macOS, Windows, Linux)

use std::fs::OpenOptions;
use std::path::PathBuf;
use std::sync::Mutex;

use tracing_subscriber::fmt::writer::MakeWriterExt;

#[cfg(target_os = "macos")]
use nsh_platform_macos::{AppOptions, AppSource, Root, run_app};

#[cfg(target_os = "windows")]
use nsh_platform_windows::{AppOptions, AppSource, Root, run_app};

#[cfg(target_os = "linux")]
use nsh_platform_linux::{AppOptions, AppSource, Root, run_app};

use fefw_ui::app::FefwSaveEditorApp;
use fefw_ui::config::AppConfig;
use fefw_ui::paths::AppPaths;

fn main() -> impl std::process::Termination {
    // 1. Resolve paths for configuration and logging before starting the editor.
    let paths = AppPaths::discover();
    let log_file_path = paths.log_file();
    let config_file = paths.config_file();

    // 2. Initialize tracing with stderr and a log file in the app folder.
    let log_file = log_file_path
        .parent()
        .ok_or_else(|| std::io::Error::other("the log file has no parent directory"))
        .and_then(std::fs::create_dir_all)
        .and_then(|()| {
            OpenOptions::new()
                .create(true)
                .append(true)
                .open(&log_file_path)
        })
        .inspect_err(|error| {
            eprintln!(
                "Could not open log file {}: {error}",
                log_file_path.display()
            );
        });
    let subscriber = tracing_subscriber::fmt().with_env_filter(
        tracing_subscriber::EnvFilter::try_from_default_env()
            .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
    );
    if let Ok(file) = log_file {
        let _ = subscriber
            .with_ansi(false)
            .with_writer(Mutex::new(file).and(std::io::stderr))
            .try_init();
    } else {
        let _ = subscriber.try_init();
    }

    tracing::info!(
        app_dir = %paths.root().display(),
        log_file = %log_file_path.display(),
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

    let root = Root::of::<FefwSaveEditorApp>().app_id("io.github.fefw-save-editor");

    let options = AppOptions {
        app_id: "io.github.fefw-save-editor".to_string(),
        title: "FEFW Save Editor".to_string(),
        size: fefw_ui::state::window::DEFAULT_WINDOW_SIZE,
        ..Default::default()
    };

    run_app(AppSource::Rust(root), options)
}
