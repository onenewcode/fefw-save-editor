//! FEFW Game Data Extractor & Dual-Pipeline Archive Generator CLI.

mod data;
mod diagnostics;
mod export;
mod item_table;
mod msbt;
mod romfs;

use std::collections::{BTreeMap, HashMap, btree_map::Entry};
use std::path::PathBuf;

use clap::{Parser, Subcommand};
use diagnostics::{ExtractionReport, is_safe_path_component, preview, sample_debug};
use export::{DualCatalogExporter, ExportFormat, LanguageCatalogBundle, LocalizedEntity};
use fefw_core::{Result, SaveError};
use tracing::{debug, error, info, warn};

const STAGE: &str = "catalog";

#[derive(Parser, Debug)]
#[command(
    name = "fefw-extractor",
    about = "FEFW Game Data Extractor & Multi-Language Catalog Generator"
)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand, Debug)]
enum Commands {
    /// Extract strings and generate catalog.rkyv binary archives & inspection YAML from a RomFS dump
    Extract {
        /// Path to dumped RomFS folder (containing `Msg/` and `GameData/`)
        #[arg(short, long)]
        rom: PathBuf,

        /// Destination output directory (defaults to crates/fefw-assets/data)
        #[arg(short, long)]
        out: Option<PathBuf>,

        /// Specific language to extract (e.g. "zh", "en", "ja"). Extracts all if omitted.
        #[arg(short, long)]
        lang: Option<String>,

        /// Output format: "rkyv" (binary only, default), "yaml" (YAML only), "all" (both catalog.rkyv and *.yml)
        #[arg(short, long, value_enum, default_value_t = ExportFormat::Rkyv)]
        format: ExportFormat,
    },

    /// Compile the tracked language-free support topology into `data/common/common.rkyv`
    Common {
        /// Directory holding `support_topology.yml` (defaults to crates/fefw-assets/data/common)
        #[arg(long)]
        source: Option<PathBuf>,

        /// Archive output directory (defaults to the same directory as `--source`)
        #[arg(long)]
        out: Option<PathBuf>,
    },

    /// Pack, verify, fetch, or upload the published game catalog data archive
    Data {
        #[command(subcommand)]
        command: DataCommands,
    },
}

#[derive(Subcommand, Debug)]
enum DataCommands {
    /// Pack the local catalog into fefw-assets-data.tar.zst and its .sha256 file
    Pack {
        /// Catalog directory to pack (defaults to crates/fefw-assets/data)
        #[arg(long)]
        data: Option<PathBuf>,

        /// Directory that receives the archive (defaults to the catalog directory's parent)
        #[arg(long)]
        out: Option<PathBuf>,
    },

    /// Verify an archive, or the installed catalog, against its manifest
    Verify {
        /// Archive to verify (defaults to the catalog directory's sibling archive)
        #[arg(long)]
        archive: Option<PathBuf>,

        /// Installed catalog directory to verify (defaults to crates/fefw-assets/data)
        #[arg(long)]
        data: Option<PathBuf>,
    },

    /// Download the catalog archive from GitHub Releases and install it locally
    Fetch {
        /// Release tag (defaults to FEFW_DATA_RELEASE_TAG or the newest release with the asset)
        #[arg(long)]
        tag: Option<String>,

        /// Catalog directory to replace (defaults to crates/fefw-assets/data)
        #[arg(long)]
        data: Option<PathBuf>,

        /// Repository in owner/name form (defaults to onenewcode/fefw-save-editor)
        #[arg(long)]
        repo: Option<String>,
    },

    /// Regenerate the tracked support topology source from data/common/common.rkyv
    ExportTopology {
        /// Catalog directory holding common/common.rkyv (defaults to crates/fefw-assets/data)
        #[arg(long)]
        data: Option<PathBuf>,

        /// Destination YAML path (defaults to crates/fefw-assets/catalog-source/support_topology.yml)
        #[arg(long)]
        out: Option<PathBuf>,
    },

    /// Upload the packed archive and checksum to a GitHub release
    Upload {
        /// Release tag to create or update
        #[arg(long)]
        tag: String,

        /// Archive to publish (defaults to the catalog directory's sibling archive)
        #[arg(long)]
        archive: Option<PathBuf>,

        /// Repository in owner/name form (defaults to onenewcode/fefw-save-editor)
        #[arg(long)]
        repo: Option<String>,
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
            format,
        } => run_extract(rom, out, lang, format),
        Commands::Common { source, out } => run_common(source, out),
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
            info!(
                path = %archive.display(),
                checksum = %data::checksum_path(&archive).display(),
                "packed catalog data archive"
            );
            Ok(())
        }
        DataCommands::Verify { archive, data } => {
            match (archive, data) {
                (Some(archive), None) => {
                    let manifest = data::verify_archive(&archive)?;
                    info!(
                        archive = %archive.display(),
                        languages = manifest.languages.len(),
                        files = manifest.files.len(),
                        "catalog data archive verified"
                    );
                }
                (None, data) => {
                    let data_dir = data.unwrap_or_else(data::default_data_dir);
                    let manifest = data::DataManifest::scan(&data_dir)?;
                    manifest.verify_dir(&data_dir)?;
                    info!(
                        path = %data_dir.display(),
                        languages = manifest.languages.len(),
                        files = manifest.files.len(),
                        "installed catalog data verified"
                    );
                }
                (Some(_), Some(_)) => {
                    return Err(SaveError::Corrupted(
                        "pass either --archive or --data, not both".to_owned(),
                    ));
                }
            }
            Ok(())
        }
        DataCommands::Fetch { tag, data, repo } => {
            let data_dir = data.unwrap_or_else(data::default_data_dir);
            let repo = repo.unwrap_or_else(|| data::DEFAULT_DATA_REPOSITORY.to_owned());
            data::fetch(&repo, tag.as_deref(), &data_dir)?;
            Ok(())
        }
        DataCommands::ExportTopology { data, out } => {
            let data_dir = data.unwrap_or_else(data::default_data_dir);
            let out = out.unwrap_or_else(data::default_topology_source);
            data::export_topology(&data_dir, &out)?;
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
            let repo = repo.unwrap_or_else(|| data::DEFAULT_DATA_REPOSITORY.to_owned());
            data::upload(&repo, &tag, &archive)?;
            Ok(())
        }
    }
}

fn run_common(source: Option<PathBuf>, out: Option<PathBuf>) -> Result<()> {
    let source_dir = source.unwrap_or_else(|| {
        PathBuf::from("crates")
            .join("fefw-assets")
            .join("catalog-source")
    });
    let out_dir = out.unwrap_or_else(|| {
        PathBuf::from("crates")
            .join("fefw-assets")
            .join("data")
            .join("common")
    });
    let mut report = ExtractionReport::default();
    let result = export::compile_common_catalog(&source_dir, &out_dir, &mut report);
    if let Err(error) = result.as_ref() {
        report.fatal(
            STAGE,
            "common_export_aborted",
            "no common catalog archive was written",
            format!(
                "source={}, out={}, error={error}",
                source_dir.display(),
                out_dir.display()
            ),
        );
        error!(error = %error, "common catalog export failed");
    }
    report.log_summary();
    result?;
    info!("common catalog archive completed successfully");
    Ok(())
}

fn run_extract(
    rom: PathBuf,
    out: Option<PathBuf>,
    lang: Option<String>,
    format: ExportFormat,
) -> Result<()> {
    let mut report = ExtractionReport::default();
    let result = extract(&rom, out, lang, format, &mut report);
    if let Err(error) = result.as_ref() {
        if !report.has_fatal() {
            report.fatal(
                STAGE,
                "extraction_aborted",
                "no further catalogs were exported",
                format!("rom={}, error={error}", rom.display()),
            );
        }
        error!(rom = %rom.display(), error = %error, "RomFS extraction failed");
    }
    report.log_summary();
    result?;
    info!("RomFS extraction completed successfully");
    Ok(())
}

fn extract(
    rom: &PathBuf,
    out: Option<PathBuf>,
    lang: Option<String>,
    format: ExportFormat,
    report: &mut ExtractionReport,
) -> Result<()> {
    let out = match out {
        Some(out) => out,
        None => {
            let default = PathBuf::from("crates").join("fefw-assets").join("data");
            info!(
                path = %default.display(),
                "using the default output directory"
            );
            default
        }
    };
    info!(rom = %rom.display(), out = %out.display(), ?format, "scanning RomFS dump");
    let mut extractor = romfs::RomFsExtractor::new(rom, report);

    let mut languages = extractor.discover_languages(report);
    languages.retain(|(code, path)| {
        if is_safe_path_component(code) {
            true
        } else {
            report.failed(
                STAGE,
                "unsafe_language_code",
                "skipping language pack",
                format!("language={code}, path={}", path.display()),
            );
            false
        }
    });
    if languages.is_empty() {
        report.fatal(
            STAGE,
            "no_language_directories",
            "no catalogs were exported",
            format!(
                "rom={}, msg={}",
                rom.display(),
                extractor.rom_root.join("Msg").display()
            ),
        );
        warn!(rom = %rom.display(), "no language message directories found in RomFS Msg folder");
        return Err(SaveError::Corrupted(format!(
            "{STAGE}: no_language_directories"
        )));
    }

    if let Some(target_lang) = &lang {
        let before = languages.len();
        languages.retain(|(code, path)| {
            let keep = code == target_lang || code.eq_ignore_ascii_case(target_lang);
            if !keep {
                report.ignored(
                    STAGE,
                    "language_filtered",
                    "skipping language pack",
                    format!(
                        "language={code}, path={}, requested={target_lang}",
                        path.display()
                    ),
                );
            }
            keep
        });
        if languages.is_empty() {
            report.fatal(
                STAGE,
                "language_not_found",
                "no catalogs were exported",
                format!(
                    "rom={}, requested={target_lang}, available={before}",
                    rom.display()
                ),
            );
            warn!(
                target = %target_lang,
                "specified language not found in RomFS Msg directories"
            );
            return Err(SaveError::Corrupted(format!("{STAGE}: language_not_found")));
        }
        info!(
            requested = %target_lang,
            remaining = languages.len(),
            skipped = before - languages.len(),
            "applied language filter"
        );
    }

    info!(count = languages.len(), "target language pack(s)");
    for (code, dir) in &languages {
        info!(language = %code, path = %dir.display(), "registered language pack");
    }

    let ja_reverse = build_ja_reverse(&extractor, report);
    let mut gamedata_strings = extractor.extract_gamedata_strings(report);
    let mut extra_canonical = Vec::new();
    let mut unclassified = Vec::new();
    for value in &gamedata_strings {
        let canonical = value
            .strip_prefix("MPID_")
            .map(|rest| format!("PID_{rest}"))
            .or_else(|| {
                value
                    .strip_prefix("MIID_")
                    .map(|rest| format!("IID_{rest}"))
            })
            .or_else(|| {
                value
                    .strip_prefix("MJID_")
                    .map(|rest| format!("JID_{rest}"))
            })
            .or_else(|| {
                value
                    .strip_prefix("MSID_")
                    .map(|rest| format!("SID_{rest}"))
            });
        match canonical {
            Some(canonical) => extra_canonical.push(canonical),
            None if !is_known_entity_id(value) => unclassified.push(value.clone()),
            None => {}
        }
    }
    if !unclassified.is_empty() {
        report.ignored(
            STAGE,
            "unclassified_identifier",
            "exporting the identifier as a flag",
            format!(
                "count={}, examples={}",
                unclassified.len(),
                sample_debug(&unclassified)
            ),
        );
    }
    let canonical_count = extra_canonical.len();
    gamedata_strings.extend(extra_canonical);
    info!(
        identifiers = gamedata_strings.len(),
        canonical_aliases = canonical_count,
        "extracted identifiers and canonical aliases from GameData/"
    );

    let item_table = extractor.load_item_table(report);
    if item_table.is_empty() {
        report.fallback(
            STAGE,
            "native_item_table_unavailable",
            "item categories default to Item",
            format!("path={}", extractor.rom_root.join("GameData").display()),
        );
    }
    info!(
        count = item_table.len(),
        "decoded native binary item definitions"
    );

    for (lang_code, lang_dir) in &languages {
        info!(language = %lang_code, "processing language pack");
        let messages = extractor.load_language_messages(lang_dir, report);
        info!(
            language = %lang_code,
            count = messages.len(),
            "loaded localized text messages from MSBT files"
        );

        let mut items = BTreeMap::new();
        let mut jobs = BTreeMap::new();
        let mut skills = BTreeMap::new();
        let mut units = BTreeMap::new();
        let mut flags = BTreeMap::new();
        let mut hash_collisions = Vec::new();
        let mut table_counts: HashMap<&'static str, usize> = HashMap::new();

        for identifier in &gamedata_strings {
            let hash = fefw_core::infra::hash::id_hash(identifier);
            let hex_hash = format!("{hash:08x}");
            let mut candidates: Vec<String> = Vec::with_capacity(6);
            candidates.push(identifier.clone());
            for (prefix, message_prefix) in [
                ("IID_", "MIID_"),
                ("SID_", "MSID_"),
                ("PID_", "MPID_"),
                ("JID_", "MJID_"),
            ] {
                if let Some(rest) = identifier.strip_prefix(prefix) {
                    candidates.push(format!("{message_prefix}{rest}"));
                    candidates.push(format!("M_{rest}"));
                    candidates.push(rest.to_string());
                    if let Some(message_key) = ja_reverse.get(rest) {
                        candidates.push(message_key.clone());
                    }
                    break;
                }
            }
            if let Some(message_key) = ja_reverse.get(identifier.as_str()) {
                candidates.push(message_key.clone());
            }
            let matched = candidates
                .iter()
                .find_map(|candidate| messages.get(candidate));
            let localized_name = match matched {
                Some(name) => name.clone(),
                None => {
                    report.fallback(
                        STAGE,
                        "missing_localized_name",
                        "using the raw identifier as the display name",
                        format!(
                            "language={lang_code}, id={}, hash={hex_hash}, candidates={}",
                            preview(identifier),
                            sample_debug(&candidates)
                        ),
                    );
                    identifier.clone()
                }
            };

            let (table, kind) = if identifier.starts_with("IID_") || identifier.starts_with("MIID_")
            {
                let kind = item_table
                    .get(identifier)
                    .map(|kind| kind.as_str().to_string());
                ("items", kind)
            } else if identifier.starts_with("JID_") || identifier.starts_with("MJID_") {
                ("jobs", None)
            } else if identifier.starts_with("SID_") || identifier.starts_with("MSID_") {
                ("skills", None)
            } else if identifier.starts_with("PID_") || identifier.starts_with("MPID_") {
                ("units", Some("char".to_string()))
            } else {
                ("flags", None)
            };
            *table_counts.entry(table).or_default() += 1;

            let (target_map, table): (&mut BTreeMap<String, LocalizedEntity>, &'static str) =
                match table {
                    "items" => (&mut items, "items"),
                    "jobs" => (&mut jobs, "jobs"),
                    "skills" => (&mut skills, "skills"),
                    "units" => (&mut units, "units"),
                    _ => (&mut flags, "flags"),
                };
            let diagnostic_hash = hex_hash.clone();
            match target_map.entry(hex_hash) {
                Entry::Vacant(entry) => {
                    entry.insert(LocalizedEntity {
                        name: localized_name,
                        id_tag: Some(identifier.clone()),
                        kind,
                    });
                }
                Entry::Occupied(entry) => {
                    report.ignored(
                        STAGE,
                        "hash_collision",
                        "keeping the first catalog entry",
                        format!(
                            "language={lang_code}, table={table}, hash={diagnostic_hash}, kept={}, ignored={}",
                            preview(entry.get().id_tag.as_deref().unwrap_or("")),
                            preview(identifier)
                        ),
                    );
                    hash_collisions.push(identifier.clone());
                }
            }
        }

        if !hash_collisions.is_empty() {
            report.ignored(
                STAGE,
                "hash_collisions",
                "duplicate catalog keys were skipped",
                format!(
                    "language={lang_code}, count={}, examples={}",
                    hash_collisions.len(),
                    sample_debug(&hash_collisions)
                ),
            );
        }

        let support_chars = BTreeMap::new();
        let bundle = LanguageCatalogBundle {
            items: &items,
            jobs: &jobs,
            skills: &skills,
            units: &units,
            flags: &flags,
            support_chars: &support_chars,
        };
        DualCatalogExporter::export_language_bundle(&out, lang_code, &bundle, format, report)?;
        info!(
            language = %lang_code,
            ?format,
            items = items.len(),
            jobs = jobs.len(),
            skills = skills.len(),
            units = units.len(),
            flags = flags.len(),
            "exported language catalog"
        );
        debug!(
            language = %lang_code,
            table_counts = ?table_counts,
            "classified GameData identifiers"
        );
    }

    Ok(())
}

fn build_ja_reverse(
    extractor: &romfs::RomFsExtractor,
    report: &mut ExtractionReport,
) -> HashMap<String, String> {
    let Some(path) = extractor.find_msg_dir("ja", report) else {
        report.fallback(
            STAGE,
            "missing_ja_baseline",
            "continuing without Japanese identifier aliases",
            format!("msg={}", extractor.rom_root.join("Msg").display()),
        );
        return HashMap::new();
    };
    let messages = extractor.load_language_messages(&path, report);
    let mut pairs: Vec<(String, String)> = messages
        .into_iter()
        .filter(|(key, _)| {
            key.starts_with("MIID_")
                || key.starts_with("MPID_")
                || key.starts_with("MJID_")
                || key.starts_with("MSID_")
        })
        .collect();
    pairs.sort_by(|left, right| left.0.cmp(&right.0));
    let mut reverse = HashMap::with_capacity(pairs.len());
    let mut duplicates = Vec::new();
    for (key, value) in pairs {
        if reverse.insert(value.clone(), key.clone()).is_some() {
            report.ignored(
                STAGE,
                "duplicate_ja_message_value",
                "keeping the first Japanese identifier alias",
                format!("label={}, value={}", preview(&key), preview(&value)),
            );
            duplicates.push(key);
        }
    }
    if !duplicates.is_empty() {
        info!(
            count = duplicates.len(),
            examples = %sample_debug(&duplicates),
            "deduplicated Japanese identifier aliases"
        );
    }
    reverse
}

fn is_known_entity_id(value: &str) -> bool {
    [
        "IID_", "MIID_", "JID_", "MJID_", "SID_", "MSID_", "PID_", "MPID_",
    ]
    .iter()
    .any(|prefix| value.starts_with(prefix))
}
