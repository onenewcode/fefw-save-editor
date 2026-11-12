//! FEFW Game Data Extractor & Multi-Language YAML Generator CLI.
//!
//! Capabilities:
//! - Directly extract message strings and entity databases from Nintendo Switch RomFS dumps (`Msg/<lang>/*.msbt.zst`)
//! - Auto-discover all language packs bundled within the resource image (JPja, USen, EUen, CNzh, TWzh, FRfr, etc.)

mod export;
mod msbt;
mod romfs;

use std::collections::BTreeMap;
use std::path::PathBuf;

use clap::{Parser, Subcommand};
use export::{LanguageCatalogBundle, LocalizedEntity, YamlExporter};
use fefw_core::Result;

#[derive(Parser, Debug)]
#[command(
    name = "fefw-extractor",
    about = "FEFW Game Data Extractor & Multi-Language YAML Generator"
)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand, Debug)]
enum Commands {
    /// Extract strings and generate YAML datasets from a Nintendo Switch RomFS dump folder
    Extract {
        /// Path to dumped RomFS folder (containing `Msg/` and `GameData/`)
        #[arg(short, long)]
        rom: PathBuf,

        /// Destination output directory
        #[arg(short, long, default_value = "crates/fefw-core/data")]
        out: PathBuf,
    },
}

fn main() -> Result<()> {
    let cli = Cli::parse();

    match cli.command {
        Commands::Extract { rom, out } => {
            println!("🔍 Scanning RomFS dump at: {:?}", rom);
            let extractor = romfs::RomFsExtractor::new(&rom);

            let languages = extractor.discover_languages();
            if languages.is_empty() {
                println!(
                    "⚠️  No language message directories found in {:?}/Msg.",
                    rom
                );
                return Ok(());
            }

            println!("📦 Discovered {} language pack(s):", languages.len());
            for (code, dir) in &languages {
                println!("  - [{}] => {:?}", code, dir);
            }

            let gamedata_strings = extractor.extract_gamedata_strings();
            println!(
                "  Extracted {} identifiers from GameData/",
                gamedata_strings.len()
            );

            // Extract each discovered language natively from MSBT resource files
            for (lang_code, lang_dir) in &languages {
                println!("🚀 Processing language: [{}]...", lang_code);
                let messages = extractor.load_language_messages(lang_dir);
                println!(
                    "   Loaded {} localized text messages from MSBT files",
                    messages.len()
                );

                let mut items = BTreeMap::new();
                let mut jobs = BTreeMap::new();
                let mut skills = BTreeMap::new();
                let mut units = BTreeMap::new();
                let mut flags = BTreeMap::new();

                for s in &gamedata_strings {
                    let hash_32 = fefw_core::infra::hash::id_hash(s);
                    let hex_hash = format!("{:08x}", hash_32);
                    let localized_name = messages.get(s).cloned().unwrap_or_else(|| s.clone());

                    if s.starts_with("IID_") {
                        items.insert(
                            hex_hash,
                            LocalizedEntity {
                                name: localized_name,
                                id_tag: Some(s.clone()),
                                kind: None,
                            },
                        );
                    } else if s.starts_with("JID_") {
                        jobs.insert(
                            hex_hash,
                            LocalizedEntity {
                                name: localized_name,
                                id_tag: Some(s.clone()),
                                kind: None,
                            },
                        );
                    } else if s.starts_with("SID_") {
                        skills.insert(
                            hex_hash,
                            LocalizedEntity {
                                name: localized_name,
                                id_tag: Some(s.clone()),
                                kind: None,
                            },
                        );
                    } else if s.starts_with("PID_") {
                        units.insert(
                            hex_hash,
                            LocalizedEntity {
                                name: localized_name,
                                id_tag: Some(s.clone()),
                                kind: Some("char".to_string()),
                            },
                        );
                    } else {
                        flags.insert(
                            hex_hash,
                            LocalizedEntity {
                                name: localized_name,
                                id_tag: Some(s.clone()),
                                kind: None,
                            },
                        );
                    }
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
                YamlExporter::export_language_bundle(&out, lang_code, &bundle)?;
                println!("   ✅ Saved YAML bundle for [{}]", lang_code);
            }

            println!("✨ RomFS extraction completed successfully.");
        }
    }

    Ok(())
}
