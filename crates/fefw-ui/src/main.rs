//! FEFW Save Editor: Longbridge NSH Pure-Rust Native Desktop Application Entry Point
//! Fire Emblem: Fortune's Weave Save Studio (Cross-Platform: macOS, Windows, Linux)

use std::process::ExitCode;

#[cfg(target_os = "macos")]
use nsh_platform_macos::{AppOptions, AppSource, Root, run_app};

#[cfg(target_os = "windows")]
use nsh_platform_windows::{AppOptions, AppSource, Root, run_app};

#[cfg(target_os = "linux")]
use nsh_platform_linux::{AppOptions, AppSource, Root, run_app};

mod app;
mod components;
pub mod i18n;
mod state;
mod theme;
mod ui;
mod views;

use app::FefwSaveEditorApp;

fn main() -> ExitCode {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .init();

    tracing::info!("starting FEFW Save Editor Longbridge NSH desktop application");
    let root = Root::of::<FefwSaveEditorApp>().app_id("io.github.fefw-save-editor");

    let options = AppOptions {
        app_id: "io.github.fefw-save-editor".to_string(),
        title: "FEFW Save Editor".to_string(),
        size: (1280, 840),
        ..Default::default()
    };

    run_app(AppSource::Rust(root), options)
}
