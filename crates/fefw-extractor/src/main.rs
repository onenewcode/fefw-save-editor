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
    /// Extract strings and generate YAML datasets and rkyv binary archives from a Nintendo Switch RomFS dump folder
    Extract {
        /// Path to dumped RomFS folder (containing `Msg/` and `GameData/`)
        #[arg(short, long)]
        rom: PathBuf,

        /// Destination output directory (defaults to crates/fefw-assets/data)
        #[arg(short, long)]
        out: Option<PathBuf>,
    },

    /// Compile existing loose YAML catalog files into high-performance catalog.rkyv binary archives
    Compile {
        /// Path to the assets data root directory
        #[arg(short, long, default_value = "crates/fefw-assets/data")]
        data: PathBuf,

        /// Specific language subfolder to compile (compiles all languages if omitted)
        #[arg(short, long)]
        lang: Option<String>,
    },
}

fn main() -> Result<()> {
    let cli = Cli::parse();

    match cli.command {
        Commands::Extract { rom, out } => {
            let out =
                out.unwrap_or_else(|| PathBuf::from("crates").join("fefw-assets").join("data"));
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
                    let mut candidates = vec![s.clone()];
                    if let Some(rest) = s.strip_prefix("IID_") {
                        candidates.push(format!("MIID_{rest}"));
                        candidates.push(format!("M_{rest}"));
                        candidates.push(rest.to_string());
                    } else if let Some(rest) = s.strip_prefix("SID_") {
                        candidates.push(format!("MSID_{rest}"));
                        candidates.push(format!("M_{rest}"));
                        candidates.push(rest.to_string());
                    } else if let Some(rest) = s.strip_prefix("PID_") {
                        candidates.push(format!("MPID_{rest}"));
                        candidates.push(format!("M_{rest}"));
                        candidates.push(rest.to_string());
                    } else if let Some(rest) = s.strip_prefix("JID_") {
                        candidates.push(format!("MJID_{rest}"));
                        candidates.push(format!("M_{rest}"));
                        candidates.push(rest.to_string());
                    }
                    let localized_name = candidates
                        .iter()
                        .find_map(|c| messages.get(c))
                        .cloned()
                        .unwrap_or_else(|| s.clone());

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
                println!(
                    "   ✅ Saved YAML bundle and compiled catalog.rkyv for [{}]",
                    lang_code
                );
            }

            println!("✨ RomFS extraction completed successfully.");
        }

        Commands::Compile { data, lang } => {
            println!(
                "⚙️  Compiling YAML dictionaries to rkyv binary archives in {:?}...",
                data
            );
            let targets: Vec<String> = if let Some(l) = lang {
                vec![l]
            } else {
                let mut found = Vec::new();
                if let Ok(entries) = std::fs::read_dir(&data) {
                    for entry in entries.flatten() {
                        if entry.path().is_dir() {
                            let name = entry.file_name().to_string_lossy().to_string();
                            if name != "common" && !name.starts_with('.') {
                                found.push(name);
                            }
                        }
                    }
                }
                found.sort();
                found
            };

            if targets.is_empty() {
                println!(
                    "⚠️  No language subdirectories found to compile in {:?}",
                    data
                );
                return Ok(());
            }

            for t in &targets {
                print!("  - Compiling [{}]... ", t);
                match fefw_assets::CatalogResolver::compile_language_to_rkyv(&data, t) {
                    Ok(path) => println!("✅ Done => {:?}", path),
                    Err(e) => println!("❌ Error: {}", e),
                }
            }
            println!("✨ Catalog compilation finished.");
        }
    }

    Ok(())
}
