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
use fefw_core::app::workspace::identity::WorkspaceId;
use fefw_core::error::SaveError;
use fefw_core::infra::history::HistoryRepository;
use fefw_core::infra::sniffer::{candidate_save_roots, find_save_directories, scan_save_slots};

use crate::catalog_topology;

const CATALOG_LANGUAGE: &str = "en";
const COMPRESSION_LEVEL: i32 = 19;
const MAX_INSPECTED_UNITS: usize = 15;

#[derive(Debug)]
pub enum CliError {
    Save(SaveError),
    Asset(AssetError),
    Io(io::Error),
    Json(serde_json::Error),
    Integrity,
    /// The repair was committed to disk but writing the success report failed.
    RepairReportAfterCommit {
        path: PathBuf,
        source: io::Error,
    },
}

impl Display for CliError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Save(error) => write!(f, "{error}"),
            Self::Asset(error) => write!(f, "{error}"),
            Self::Io(error) => write!(f, "{error}"),
            Self::Json(error) => write!(f, "could not encode command output: {error}"),
            Self::Integrity => write!(f, "integrity check failed"),
            Self::RepairReportAfterCommit { path, source } => write!(
                f,
                "save file {} was repaired and written, but reporting the result failed: {source}",
                path.display()
            ),
        }
    }
}

impl Error for CliError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Save(error) => Some(error),
            Self::Asset(error) => Some(error),
            Self::Io(error) => Some(error),
            Self::Json(error) => Some(error),
            Self::Integrity => None,
            Self::RepairReportAfterCommit { source, .. } => Some(source),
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

impl From<serde_json::Error> for CliError {
    fn from(error: serde_json::Error) -> Self {
        Self::Json(error)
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

    /// Verify container header FNV-1a32 and payload FNV-1 32 checksums.
    ///
    /// The block table and AST must parse first; this only attests the two outer
    /// container checksums, not that the whole save is semantically valid.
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

    /// List committed versions from a workspace's real `history.redb` as JSON.
    ///
    /// Uses the production `HistoryRepository` reader; no SQLite replica is involved.
    History {
        /// Workspace history directory containing `history.redb`
        #[arg(long, value_name = "DIR")]
        history_dir: PathBuf,
        /// Numeric workspace id (printed by `detect`/derived from the canonical folder path)
        #[arg(long, value_name = "ID")]
        workspace_id: u64,
    },
}

pub struct CommandContext<D> {
    pub data_dir: D,
}

/// Dispatch a parsed command against the given context and output streams.
///
/// # Errors
///
/// Returns the underlying [`SaveError`]/[`AssetError`]/[`io::Error`] when loading,
/// validating, or writing the save fails. [`CliError::Integrity`] reports a checksum
/// mismatch. [`CliError::RepairReportAfterCommit`] means the repair was already written
/// to disk but the success message could not be printed, so callers must not retry the
/// write blindly.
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
        Commands::History {
            history_dir,
            workspace_id,
        } => history_versions(&history_dir, WorkspaceId(workspace_id), stdout),
    }
}

/// Reads committed versions via the production repository and prints them as JSON.
///
/// A checker must never infer history from a SQLite replica: the application writes
/// `history.redb`, and only this reader knows the real table layout and semantics.
fn history_versions<W: Write>(
    history_dir: &Path,
    workspace_id: WorkspaceId,
    stdout: &mut W,
) -> Result<(), CliError> {
    let repository = HistoryRepository::open(history_dir, workspace_id)?;
    let versions = repository.list_versions()?;
    let rows: Vec<serde_json::Value> = versions
        .iter()
        .map(|version| {
            serde_json::json!({
                "version_id": version.version_id.to_string(),
                "display_number": version.display_number,
                "source_kind": version.source_kind.as_str(),
                "created_at": version.created_at,
                "tx_id": version.tx_id,
                "file_count": version.files.len(),
            })
        })
        .collect();
    serde_json::to_writer(
        &mut *stdout,
        &serde_json::json!({
            "workspace_id": workspace_id.0,
            "versions": rows,
        }),
    )?;
    writeln!(stdout)?;
    Ok(())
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

    match catalog_topology(&catalog, &save) {
        Ok(topology) => {
            let layout = topology.layout_state();
            writeln!(
                stdout,
                "\n--- Catalog Bridge Topology ---\nregular slots: {}\nfixed stack slots: {}\nobserved count: {:?}\nlayout: {:?}\nrule fingerprint: {}",
                topology.regular_slots(),
                topology.stack_slots(),
                topology.observed_slot_count(),
                layout,
                topology.rule_fingerprint(),
            )?;
        }
        Err(error) => {
            tracing::warn!(error = %error, "catalog topology projection unavailable");
            writeln!(
                stdout,
                "\n--- Catalog Bridge Topology ---\nunavailable: {error}"
            )?;
        }
    }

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
        writeln!(stdout, "✅ Container header and payload checksums match")?;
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
    if let Err(source) = writeln!(
        stdout,
        "✅ Convoy repaired and saved cleanly (salvaged {count} slots)!"
    ) {
        return Err(CliError::RepairReportAfterCommit {
            path: path.to_path_buf(),
            source,
        });
    }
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
