//! Parsed CLI commands and their thin adapters to `fefw-core` and `fefw-assets`.

use std::error::Error;
use std::fmt::{self, Display};
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use clap::{Parser, Subcommand};
use fefw_assets::error::AssetError;
use fefw_assets::{AssetLocator, CatalogResolver};
use fefw_core::SaveFile;
use fefw_core::error::SaveError;
use fefw_core::infra::sniffer::{candidate_save_roots, find_save_directories, scan_save_slots};

const CATALOG_LANGUAGE: &str = "en";
const COMPRESSION_LEVEL: i32 = 19;
const MAX_INSPECTED_UNITS: usize = 15;

#[derive(Debug)]
pub enum CliError {
    Save(SaveError),
    Asset(AssetError),
    Io(io::Error),
    Integrity,
}

impl Display for CliError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Save(error) => write!(f, "{error}"),
            Self::Asset(error) => write!(f, "{error}"),
            Self::Io(error) => write!(f, "{error}"),
            Self::Integrity => write!(f, "integrity check failed"),
        }
    }
}

impl Error for CliError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Save(error) => Some(error),
            Self::Asset(error) => Some(error),
            Self::Io(error) => Some(error),
            Self::Integrity => None,
        }
    }
}

impl From<SaveError> for CliError {
    fn from(error: SaveError) -> Self {
        Self::Save(error)
    }
}

impl From<AssetError> for CliError {
    fn from(error: AssetError) -> Self {
        Self::Asset(error)
    }
}

impl From<io::Error> for CliError {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

#[derive(Parser, Debug)]
#[command(name = "fefw-editor")]
#[command(author = "FEFW Save Editor Team")]
#[command(version, about = "Headless save-file inspection and repair tool", long_about = None)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Commands,
}

#[derive(Subcommand, Debug)]
pub enum Commands {
    /// Detect and list all Switch emulator save paths (Eden, Ryujinx, Yuzu).
    Detect,

    /// Inspect a save file slot (shows block table, settings, units count, currencies).
    Inspect {
        /// Path to the save slot file (e.g., Auto, Chapter_Ism_0_2)
        #[arg(value_name = "FILE")]
        path: PathBuf,
    },

    /// Verify container header FNV-1a32 and payload FNV-1 32 integrity checksums.
    Verify {
        /// Path to the save slot file
        #[arg(value_name = "FILE")]
        path: PathBuf,
    },

    /// Repair damaged or misaligned convoy warehouse slots.
    RepairConvoy {
        /// Path to the save slot file
        #[arg(value_name = "FILE")]
        path: PathBuf,
    },

    /// List discovered game catalog language archives.
    Locales,
}

pub struct CommandContext<D> {
    pub data_dir: D,
}

pub fn run<W, E, D>(
    command: Commands,
    context: &CommandContext<D>,
    stdout: &mut W,
    stderr: &mut E,
) -> Result<(), CliError>
where
    W: Write,
    E: Write,
    D: Fn() -> Result<PathBuf, CliError>,
{
    tracing::debug!(?command, "executing CLI command");
    match command {
        Commands::Detect => detect(stdout),
        Commands::Inspect { path } => inspect(&path, &context.data_dir, stdout),
        Commands::Verify { path } => verify(&path, stdout, stderr),
        Commands::RepairConvoy { path } => repair_convoy(&path, stdout),
        Commands::Locales => locales(&context.data_dir, stdout),
    }
}

pub fn asset_data_dir() -> Result<PathBuf, CliError> {
    Ok(AssetLocator::resolve_data_dir()?)
}

fn load_catalog<D>(data_dir: &D, language: &str) -> Result<CatalogResolver, CliError>
where
    D: Fn() -> Result<PathBuf, CliError>,
{
    let mut catalog = CatalogResolver::new();
    catalog.load_language(data_dir()?, language)?;
    Ok(catalog)
}

fn detect<W: Write>(stdout: &mut W) -> Result<(), CliError> {
    tracing::info!("detecting emulator NAND save directories");
    writeln!(stdout, "=== Candidate Emulator NAND Save Roots ===")?;
    let roots = candidate_save_roots();
    if roots.is_empty() {
        writeln!(
            stdout,
            "No standard emulator save directories found on this system."
        )?;
    } else {
        for root in &roots {
            writeln!(stdout, "  📁 {}", root.display())?;
        }
    }

    writeln!(
        stdout,
        "\n=== Detected Fortune's Weave Save Directories ==="
    )?;
    let dirs = find_save_directories();
    if dirs.is_empty() {
        writeln!(stdout, "No Fortune's Weave playthrough folders found.")?;
    } else {
        for dir in &dirs {
            writeln!(stdout, "\n  📂 {}", dir.display())?;
            for slot in scan_save_slots(dir) {
                let bak_status = if slot.has_backup {
                    "[.bak guarded]"
                } else {
                    ""
                };
                writeln!(stdout, "     - {:<18} {}", slot.name, bak_status)?;
            }
        }
    }

    Ok(())
}

fn inspect<W, D>(path: &Path, data_dir: &D, stdout: &mut W) -> Result<(), CliError>
where
    W: Write,
    D: Fn() -> Result<PathBuf, CliError>,
{
    tracing::info!(path = %path.display(), "inspecting save file");
    writeln!(stdout, "Inspecting: {}", path.display())?;
    let save = SaveFile::from_file(path)?;
    let container = save.container();

    writeln!(stdout, "\n--- Container & Checksum Status ---")?;
    writeln!(
        stdout,
        "Header FNV-1a32: {}",
        if container.header_ok() {
            "OK"
        } else {
            "MISMATCH"
        }
    )?;
    writeln!(
        stdout,
        "Payload FNV-1 32: {}",
        if container.payload_ok() {
            "OK"
        } else {
            "MISMATCH"
        }
    )?;

    if let Some(settings) = save.settings() {
        writeln!(stdout, "\n--- Game Settings ---")?;
        writeln!(stdout, "Playthrough : {}", settings.playthrough)?;
        writeln!(stdout, "Difficulty  : {}", settings.difficulty_name())?;
        writeln!(stdout, "Mode        : {}", settings.mode_name())?;
    }

    if let Some(eco) = save.economy()? {
        writeln!(stdout, "\n--- Currencies ---")?;
        writeln!(stdout, "Gold        : {}", eco.gold)?;
        writeln!(stdout, "Renown EXP  : {}", eco.renown)?;
        writeln!(stdout, "Karma Shards: {}", eco.karma_shards)?;
    }

    let block_table = save.block_table();
    writeln!(
        stdout,
        "\n--- Block Table ({} Blocks) ---",
        block_table.blocks.len()
    )?;
    for block in &block_table.blocks {
        writeln!(
            stdout,
            "  [{:<16}] 0x{:08X}..0x{:08X} ({} bytes)",
            block.name,
            block.start,
            block.end,
            block.end.saturating_sub(block.start)
        )?;
    }

    let units = save.units()?;
    let catalog = load_catalog(data_dir, CATALOG_LANGUAGE)?;

    writeln!(stdout, "\n--- Units ({} Total) ---", units.len())?;
    for (index, unit) in units.iter().take(MAX_INSPECTED_UNITS).enumerate() {
        let unit_name = catalog.unit_name(unit.person_id);
        let class_name = catalog.job_name(unit.active_class);
        writeln!(
            stdout,
            "  #{:<2} {:<16} (0x{:08X}) | Lvl: {:<2} EXP: {:<2} | Class: {:<14} (0x{:08X})",
            index + 1,
            unit_name,
            unit.person_id,
            unit.level,
            unit.exp,
            class_name,
            unit.active_class
        )?;
    }
    if let Some(hidden_units) = units.len().checked_sub(MAX_INSPECTED_UNITS)
        && hidden_units > 0
    {
        writeln!(stdout, "  ... and {} more units", hidden_units)?;
    }

    Ok(())
}

fn verify<W: Write, E: Write>(path: &Path, stdout: &mut W, stderr: &mut E) -> Result<(), CliError> {
    tracing::info!(path = %path.display(), "verifying save file checksums");
    let save = SaveFile::from_file(path)?;
    let issues = save.container().verify();
    if issues.is_empty() {
        tracing::info!(path = %path.display(), "save file integrity verified successfully");
        writeln!(stdout, "✅ Save file integrity check passed: 100% Valid!")?;
        return Ok(());
    }

    tracing::debug!(
        path = %path.display(),
        issue_count = issues.len(),
        "save file integrity check failed"
    );
    for issue in &issues {
        tracing::debug!(issue = %issue, "integrity violation");
    }
    writeln!(stderr, "❌ Integrity check issues detected:")?;
    for issue in &issues {
        writeln!(stderr, "  - {issue}")?;
    }
    Err(CliError::Integrity)
}

fn repair_convoy<W: Write>(path: &Path, stdout: &mut W) -> Result<(), CliError> {
    tracing::info!(path = %path.display(), "repairing convoy warehouse");
    let mut save = SaveFile::from_file(path)?;
    let count = save.repair_convoy()?;

    tracing::info!(salvaged_slots = count, "rebuilding transporter block");
    save.save_atomic(path, COMPRESSION_LEVEL)?;
    writeln!(
        stdout,
        "✅ Convoy repaired and saved cleanly (salvaged {count} slots)!"
    )?;
    Ok(())
}

fn locales<W, D>(data_dir: &D, stdout: &mut W) -> Result<(), CliError>
where
    W: Write,
    D: Fn() -> Result<PathBuf, CliError>,
{
    tracing::info!("listing available game catalog languages");
    let mut languages = Vec::new();
    for entry in fs::read_dir(data_dir()?)? {
        let path = entry?.path();
        if path.is_dir()
            && path.join("catalog.rkyv").is_file()
            && let Some(name) = path.file_name().and_then(|name| name.to_str())
            && name != "common"
        {
            languages.push(name.to_string());
        }
    }
    languages.sort();
    if languages.is_empty() {
        return Err(io::Error::new(
            io::ErrorKind::NotFound,
            "no game catalog languages found; ensure data/ directory is populated",
        )
        .into());
    }

    writeln!(stdout, "=== Available Game Catalog Languages ===")?;
    for lang in languages {
        writeln!(stdout, "  🌐 data/{lang}/catalog.rkyv")?;
    }
    Ok(())
}
