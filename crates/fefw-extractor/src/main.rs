//! FEFW Game Data Extractor & Dual-Pipeline Archive Generator CLI.
//!
//! Capabilities:
//! - Directly extract message strings and entity databases from Nintendo Switch RomFS dumps (`Msg/<lang>/*.msbt.zst` and `GameData/*.bin`)
//! - Auto-discover all language packs bundled within the resource image (JPja, USen, EUen, CNzh, TWzh, FRfr, etc.)
//! - Compile zero-copy `catalog.rkyv` binary archives AND/OR human-readable `.yml` files
//! - Support targeting specific language(s) (`--lang`), custom destination directories (`--out`), and configurable formats (`--format`)

mod export;
mod msbt;
mod romfs;

use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;

use clap::{Parser, Subcommand};
use export::{DualCatalogExporter, ExportFormat, LanguageCatalogBundle, LocalizedEntity};
use fefw_core::Result;
use tracing::{debug, info, warn};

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
}

fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .init();

    let cli = Cli::parse();
    debug!(command = ?cli.command, "executing extractor command");

    match cli.command {
        Commands::Extract {
            rom,
            out,
            lang,
            format,
        } => {
            let out =
                out.unwrap_or_else(|| PathBuf::from("crates").join("fefw-assets").join("data"));
            info!(rom = ?rom, out = ?out, ?format, "scanning RomFS dump");
            let extractor = romfs::RomFsExtractor::new(&rom);

            let mut languages = extractor.discover_languages();
            if languages.is_empty() {
                warn!(rom = ?rom, "no language message directories found in RomFS Msg folder");
                return Ok(());
            }

            if let Some(ref target_lang) = lang {
                languages.retain(|(code, _)| {
                    code == target_lang || code.eq_ignore_ascii_case(target_lang)
                });
                if languages.is_empty() {
                    warn!(
                        target = %target_lang,
                        "specified language not found in RomFS Msg directories"
                    );
                    return Ok(());
                }
            }

            info!(count = languages.len(), "target language pack(s)");
            for (code, dir) in &languages {
                info!(language = %code, path = ?dir, "registered language pack");
            }

            // Build reverse message lookup from Japanese baseline for mapping translated IDs
            let ja_dir = extractor.find_msg_dir("ja");
            let ja_reverse: HashMap<String, String> = if let Some(ref p) = ja_dir {
                extractor
                    .load_language_messages(p)
                    .into_iter()
                    .filter(|(k, _)| {
                        k.starts_with("MIID_")
                            || k.starts_with("MPID_")
                            || k.starts_with("MJID_")
                            || k.starts_with("MSID_")
                    })
                    .map(|(k, v)| (v, k))
                    .collect()
            } else {
                HashMap::new()
            };

            let mut gamedata_strings = extractor.extract_gamedata_strings();
            // Augment canonical ID variants: GameData MPID_xxx -> Save File PID_xxx
            let mut extra_canonical = Vec::new();
            for s in &gamedata_strings {
                if let Some(rest) = s.strip_prefix("MPID_") {
                    extra_canonical.push(format!("PID_{rest}"));
                } else if let Some(rest) = s.strip_prefix("MIID_") {
                    extra_canonical.push(format!("IID_{rest}"));
                } else if let Some(rest) = s.strip_prefix("MJID_") {
                    extra_canonical.push(format!("JID_{rest}"));
                } else if let Some(rest) = s.strip_prefix("MSID_") {
                    extra_canonical.push(format!("SID_{rest}"));
                }
            }
            gamedata_strings.extend(extra_canonical);

            info!(
                count = gamedata_strings.len(),
                "extracted identifiers and canonical aliases from GameData/"
            );

            // Extract each discovered language natively from MSBT resource files
            for (lang_code, lang_dir) in &languages {
                info!(language = %lang_code, "processing language pack");
                let messages = extractor.load_language_messages(lang_dir);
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

                for s in &gamedata_strings {
                    let hash_32 = fefw_core::infra::hash::id_hash(s);
                    let hex_hash = format!("{:08x}", hash_32);
                    let mut candidates = vec![s.clone()];

                    for (prefix, m_prefix) in [
                        ("IID_", "MIID_"),
                        ("SID_", "MSID_"),
                        ("PID_", "MPID_"),
                        ("JID_", "MJID_"),
                    ] {
                        if let Some(rest) = s.strip_prefix(prefix) {
                            candidates.push(format!("{m_prefix}{rest}"));
                            candidates.push(format!("M_{rest}"));
                            candidates.push(rest.to_string());
                            if let Some(m_key) = ja_reverse.get(rest) {
                                candidates.push(m_key.clone());
                            }
                            break;
                        }
                    }

                    if let Some(m_key) = ja_reverse.get(s.as_str()) {
                        candidates.push(m_key.clone());
                    }

                    let localized_name = candidates
                        .iter()
                        .find_map(|c| messages.get(c))
                        .cloned()
                        .unwrap_or_else(|| s.clone());

                    let (target_map, kind) = match () {
                        _ if s.starts_with("IID_") || s.starts_with("MIID_") => (&mut items, None),
                        _ if s.starts_with("JID_") || s.starts_with("MJID_") => (&mut jobs, None),
                        _ if s.starts_with("SID_") || s.starts_with("MSID_") => (&mut skills, None),
                        _ if s.starts_with("PID_") || s.starts_with("MPID_") => {
                            (&mut units, Some("char".to_string()))
                        }
                        _ => (&mut flags, None),
                    };

                    target_map.insert(
                        hex_hash,
                        LocalizedEntity {
                            name: localized_name,
                            id_tag: Some(s.clone()),
                            kind,
                        },
                    );
                }

                let empty_supports = BTreeMap::new();
                let bundle = LanguageCatalogBundle {
                    items: &items,
                    jobs: &jobs,
                    skills: &skills,
                    units: &units,
                    flags: &flags,
                    support_chars: &empty_supports,
                };
                DualCatalogExporter::export_language_bundle(&out, lang_code, &bundle, format)?;
                info!(
                    language = %lang_code,
                    ?format,
                    "exported language catalog"
                );
            }

            info!("RomFS extraction completed successfully");
        }
    }

    Ok(())
}
