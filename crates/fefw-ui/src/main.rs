//! FEFW Save Editor: Longbridge NSH Pure-Rust Native Desktop Application Entry Point
//! Fire Emblem: Fortune's Weave Save Studio (Cross-Platform: macOS, Windows, Linux)

use std::fs::OpenOptions;
use std::io::Write;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

#[cfg(target_os = "macos")]
use nsh_platform_macos::{AppOptions, AppSource, Root, run_app};

#[cfg(target_os = "windows")]
use nsh_platform_windows::{AppOptions, AppSource, Root, run_app};

#[cfg(target_os = "linux")]
use nsh_platform_linux::{AppOptions, AppSource, Root, run_app};

mod app;
mod components;
pub mod config;
pub mod i18n;
pub mod paths;
mod state;
mod theme;
mod ui;
mod views;

use app::FefwSaveEditorApp;
use config::AppConfig;
use paths::AppPaths;

#[derive(Clone)]
struct DualWriter {
    file: Arc<Mutex<std::fs::File>>,
}

impl Write for DualWriter {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        let _ = std::io::stderr().write(buf);
        if let Ok(mut f) = self.file.lock() {
            let _ = f.write(buf);
        }
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        let _ = std::io::stderr().flush();
        if let Ok(mut f) = self.file.lock() {
            let _ = f.flush();
        }
        Ok(())
    }
}

impl<'a> tracing_subscriber::fmt::MakeWriter<'a> for DualWriter {
    type Writer = DualWriter;

    fn make_writer(&'a self) -> Self::Writer {
        self.clone()
    }
}

fn main() -> impl std::process::Termination {
    // 1. Ensure our dedicated app directory, logs, and backups folders exist
    let app_dir = AppPaths::app_dir();
    let backups_dir = AppPaths::backups_dir();
    let log_file_path = AppPaths::log_file();

    // Set FEFW_BACKUP_DIR so all fefw-core operations store backups in our own folder.
    // SAFETY: Called sequentially on main thread at process entry point before spawning threads.
    if std::env::var_os("FEFW_BACKUP_DIR").is_none() {
        unsafe {
            std::env::set_var("FEFW_BACKUP_DIR", &backups_dir);
        }
    }

    // 2. Initialize tracing with dual output (console stdout + log file in our app folder)
    if let Ok(file) = OpenOptions::new()
        .create(true)
        .append(true)
        .open(&log_file_path)
    {
        let dual_writer = DualWriter {
            file: Arc::new(Mutex::new(file)),
        };
        let _ = tracing_subscriber::fmt()
            .with_env_filter(
                tracing_subscriber::EnvFilter::try_from_default_env()
                    .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
            )
            .with_ansi(false)
            .with_writer(dual_writer)
            .try_init();
    } else {
        let _ = tracing_subscriber::fmt()
            .with_env_filter(
                tracing_subscriber::EnvFilter::try_from_default_env()
                    .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
            )
            .try_init();
    }

    tracing::info!(
        app_dir = %app_dir.display(),
        backups_dir = %backups_dir.display(),
        log_file = %log_file_path.display(),
        "starting FEFW Save Editor Longbridge NSH desktop application"
    );

    // 3. Inspect command line arguments for save folder or file
    if let Some(arg) = std::env::args().nth(1) {
        let path = PathBuf::from(arg);
        if path.exists() {
            let mut cfg = AppConfig::load();
            if path.is_dir() {
                cfg.set_last_game_folder(&path);
                tracing::info!(path = %path.display(), "configured last game folder from CLI argument");
            } else {
                cfg.set_last_save_file(&path);
                tracing::info!(path = %path.display(), "configured last save file from CLI argument");
            }
        }
    }

    let root = Root::of::<FefwSaveEditorApp>().app_id("io.github.fefw-save-editor");

    let options = AppOptions {
        app_id: "io.github.fefw-save-editor".to_string(),
        title: "FEFW Save Editor".to_string(),
        size: (1280, 840),
        ..Default::default()
    };

    run_app(AppSource::Rust(root), options)
}
