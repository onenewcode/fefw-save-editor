//! FEFW record-driven catalog extraction and release tooling.

mod data;
mod diagnostics;
mod export;
mod extraction;
mod extraction_report;
mod game_data;
mod msbt;
mod romfs;

use std::path::{Path, PathBuf};

use clap::{Parser, Subcommand};
use diagnostics::{ExtractionReport, is_safe_path_component};
use fefw_core::{Result, SaveError};
use tracing::{error, info};

#[derive(Parser, Debug)]
#[command(name = "fefw-extractor", about = "FEFW GameData catalog extractor")]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand, Debug)]
enum Commands {
    /// Extract native records and their referenced names and descriptions.
    Extract {
        #[arg(short, long)]
        rom: PathBuf,
        #[arg(short, long)]
        out: Option<PathBuf>,
        #[arg(short, long)]
        lang: Option<String>,
        /// JSON disk-layout profile pinned to the source tables' SHA-256.
        #[arg(long)]
        profile: Option<PathBuf>,
    },
    /// Pack, verify, fetch, or upload a catalog release archive.
    Data {
        #[command(subcommand)]
        command: DataCommands,
    },
}

#[derive(Subcommand, Debug)]
enum DataCommands {
    Pack {
        #[arg(long)]
        data: Option<PathBuf>,
        #[arg(long)]
        out: Option<PathBuf>,
    },
    Verify {
        #[arg(long)]
        archive: Option<PathBuf>,
        #[arg(long)]
        data: Option<PathBuf>,
    },
    Install {
        #[arg(long)]
        archive: PathBuf,
        #[arg(long)]
        data: Option<PathBuf>,
    },
    Fetch {
        #[arg(long)]
        tag: Option<String>,
        #[arg(long)]
        data: Option<PathBuf>,
        #[arg(long)]
        repo: Option<String>,
    },
    Upload {
        #[arg(long)]
        tag: String,
        #[arg(long)]
        archive: Option<PathBuf>,
        #[arg(long)]
        repo: Option<String>,
    },
    /// Remap `common/common.rkyv` support character PIDs to native Unit definitions.
    RebuildCommon {
        #[arg(long)]
        data: Option<PathBuf>,
        /// Reference language directory used to match canonical English unit names.
        #[arg(long, default_value = "en")]
        lang: String,
    },
}

fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .init();
    match Cli::parse().command {
        Commands::Extract {
            rom,
            out,
            lang,
            profile,
        } => {
            let mut report = ExtractionReport::default();
            let result = extract(&rom, out, lang, profile.as_deref(), &mut report);
            if let Err(error) = &result {
                if !report.has_fatal() {
                    report.fatal(
                        "catalog",
                        "extraction_aborted",
                        "no further catalogs were exported",
                        error.to_string(),
                    );
                }
                error!(%error, "RomFS extraction failed");
            }
            report.log_summary();
            result
        }
        Commands::Data { command } => run_data(command),
    }
}

fn run_data(command: DataCommands) -> Result<()> {
    match command {
        DataCommands::Pack { data, out } => {
            let data_dir = data.unwrap_or_else(data::default_data_dir);
            let out_dir = out.unwrap_or_else(|| {
                data_dir
                    .parent()
                    .map(PathBuf::from)
                    .unwrap_or_else(|| PathBuf::from("."))
            });
            let archive = data::pack(&data_dir, &out_dir)?;
            info!(path = %archive.display(), checksum = %data::checksum_path(&archive).display(), "packed catalog data archive");
            Ok(())
        }
        DataCommands::Verify { archive, data } => {
            match (archive, data) {
                (Some(archive), None) => {
                    let manifest = data::verify_archive(&archive)?;
                    info!(archive = %archive.display(), languages = manifest.languages.len(), files = manifest.files.len(), "catalog archive verified");
                }
                (None, data) => {
                    let data_dir = data.unwrap_or_else(data::default_data_dir);
                    let manifest = data::DataManifest::scan(&data_dir)?;
                    manifest.verify_dir(&data_dir)?;
                    data::validate_runtime_catalogs(&data_dir, &manifest)?;
                    info!(path = %data_dir.display(), languages = manifest.languages.len(), "installed catalog verified");
                }
                (Some(_), Some(_)) => {
                    return Err(SaveError::Corrupted(
                        "pass either --archive or --data, not both".to_owned(),
                    ));
                }
            }
            Ok(())
        }
        DataCommands::Install { archive, data } => {
            let data_dir = data.unwrap_or_else(data::default_data_dir);
            let manifest = data::install_archive(&archive, &data_dir)?;
            info!(
                archive = %archive.display(),
                path = %data_dir.display(),
                languages = manifest.languages.len(),
                files = manifest.files.len(),
                "catalog data installed"
            );
            Ok(())
        }
        DataCommands::Fetch { tag, data, repo } => {
            data::fetch(
                &repo.unwrap_or_else(|| data::DEFAULT_DATA_REPOSITORY.to_owned()),
                tag.as_deref(),
                &data.unwrap_or_else(data::default_data_dir),
            )?;
            Ok(())
        }
        DataCommands::Upload { tag, archive, repo } => {
            let data_dir = data::default_data_dir();
            let archive = archive.unwrap_or_else(|| {
                data_dir
                    .parent()
                    .map(PathBuf::from)
                    .unwrap_or_else(|| PathBuf::from("."))
                    .join(data::DATA_ARCHIVE_NAME)
            });
            data::upload(
                &repo.unwrap_or_else(|| data::DEFAULT_DATA_REPOSITORY.to_owned()),
                &tag,
                &archive,
            )
        }
        DataCommands::RebuildCommon { data, lang } => {
            let data_dir = data.unwrap_or_else(data::default_data_dir);
            let updated = data::rebuild_common(&data_dir, &lang)?;
            info!(path = %data_dir.display(), lang, updated, "rebuilt common support PIDs");
            Ok(())
        }
    }
}

fn extract(
    rom: &Path,
    out: Option<PathBuf>,
    lang: Option<String>,
    profile: Option<&Path>,
    report: &mut ExtractionReport,
) -> Result<()> {
    let extractor = romfs::RomFsExtractor::new(rom, report);
    let loaded_profile = profile.map(extraction::load_profile).transpose()?;
    let selected_languages = loaded_profile
        .as_ref()
        .map(|(profile, _)| profile.language_directories.clone())
        .unwrap_or_default();
    if let Some(requested) = &lang
        && !is_safe_path_component(requested)
    {
        report.fatal(
            "catalog",
            "unsafe_language_code",
            "no catalogs were exported",
            requested.clone(),
        );
        return Err(SaveError::Corrupted("unsafe_language_code".to_owned()));
    }
    let languages = extractor.discover_languages(report, &selected_languages, lang.as_deref())?;
    if let Some(requested) = &lang
        && languages.is_empty()
    {
        report.fatal(
            "catalog",
            "language_not_found",
            "no catalogs were exported",
            requested.clone(),
        );
        return Err(SaveError::Corrupted("language_not_found".to_owned()));
    }
    if languages.is_empty() {
        return Err(SaveError::Corrupted(
            "no language directories found".to_owned(),
        ));
    }
    let (profile, fingerprint) = loaded_profile.ok_or_else(extraction::profile_required)?;
    let definitions = extraction::load_definitions(&extractor.rom_root, &profile, report)?;
    let output = out.unwrap_or_else(extraction::default_output);
    let mut prepared = Vec::with_capacity(languages.len());
    let mut remaining_output = 512usize * 1024 * 1024;
    for (code, path) in languages {
        let localized = extraction::localize(
            &definitions,
            &code,
            &path,
            &extractor.rom_root,
            &fingerprint,
            report,
        )?;
        let bytes = fefw_assets::catalog::encode_versioned_catalog(&localized.archive)
            .map_err(|error| SaveError::Corrupted(error.to_string()))?;
        let coverage = extraction_report::LanguageExtractionReport::build(
            &localized.archive,
            &bytes,
            path.strip_prefix(&extractor.rom_root)
                .map_err(|_| {
                    SaveError::Corrupted("language directory escapes RomFS root".to_owned())
                })?
                .components()
                .map(|part| part.as_os_str().to_string_lossy())
                .collect::<Vec<_>>()
                .join("/"),
            localized.inputs,
            definitions.merges.clone(),
        );
        let coverage_bytes = serde_json::to_vec_pretty(&coverage).map_err(|error| {
            SaveError::Corrupted(format!("extraction report serialization failed: {error}"))
        })?;
        if coverage_bytes.len() > 64 * 1024 * 1024 {
            return Err(SaveError::Corrupted(
                "extraction report exceeds 64 MiB".to_owned(),
            ));
        }
        remaining_output = remaining_output.checked_sub(bytes.len()).ok_or_else(|| {
            SaveError::Corrupted("combined language output exceeds 512 MiB".to_owned())
        })?;
        remaining_output = remaining_output
            .checked_sub(coverage_bytes.len())
            .ok_or_else(|| {
                SaveError::Corrupted(
                    "combined language output and reports exceed 512 MiB".to_owned(),
                )
            })?;
        prepared.push((code, bytes, coverage.catalog_sha256, coverage_bytes));
    }
    for (code, bytes, catalog_sha256, coverage) in prepared {
        export::write_report(&output, &code, &catalog_sha256, &coverage, report)?;
        export::write_language(&output, &code, &bytes, report)?;
        info!(
            language = code,
            entities = definitions.entities.len(),
            "exported native entity catalog"
        );
    }
    Ok(())
}
