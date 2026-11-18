//! FEFW Save Editor CLI (`fefw-editor`).

use std::io::{self, Write};
use std::process::ExitCode;

use clap::Parser;
use fefw_cli::{Cli, CommandContext, asset_data_dir, run};

fn main() -> ExitCode {
    tracing_subscriber::fmt()
        .with_writer(io::stderr)
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("warn")),
        )
        .init();

    let cli = Cli::parse();
    let context = CommandContext {
        data_dir: asset_data_dir,
    };
    match run(cli.command, &context, &mut io::stdout(), &mut io::stderr()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            let _ = writeln!(io::stderr(), "error: {error}");
            ExitCode::FAILURE
        }
    }
}
