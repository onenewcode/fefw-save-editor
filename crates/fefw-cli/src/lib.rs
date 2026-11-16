//! Headless command adapter for `fefw-editor`.

mod commands;

pub use commands::{Cli, CliError, CommandContext, Commands, asset_data_dir, run};
