//! FEFW Save Editor CLI (`fefw-editor`).

use std::path::PathBuf;

use clap::{Parser, Subcommand};
use fefw_assets::{AssetLocator, CatalogResolver};
use fefw_core::SaveFile;
use fefw_core::infra::sniffer::{candidate_save_roots, find_save_directories, scan_save_slots};

#[derive(Parser, Debug)]
#[command(name = "fefw-editor")]
#[command(author = "FEFW Save Editor Team")]
#[command(version = "2.0.0")]
#[command(about = "Next-Generation Native Save Studio for Fire Emblem: Fortune's Weave", long_about = None)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand, Debug)]
enum Commands {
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

    /// List all discovered runtime i18n language bundles.
    Locales,
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("warn")),
        )
        .init();

    let cli = Cli::parse();
    tracing::debug!(command = ?cli.command, "executing CLI command");

    match cli.command {
        Commands::Detect => {
            tracing::info!("detecting emulator NAND save directories");
            println!("=== Candidate Emulator NAND Save Roots ===");
            let roots = candidate_save_roots();
            if roots.is_empty() {
                println!("No standard emulator save directories found on this system.");
            } else {
                for r in &roots {
                    println!("  📁 {}", r.display());
                }
            }

            println!("\n=== Detected Fortune's Weave Save Directories ===");
            let dirs = find_save_directories();
            if dirs.is_empty() {
                println!("No Fortune's Weave playthrough folders found.");
            } else {
                for d in &dirs {
                    println!("\n  📂 {}", d.display());
                    let slots = scan_save_slots(d);
                    for s in slots {
                        let bak_status = if s.has_backup { "[.bak guarded]" } else { "" };
                        println!("     - {:<18} {}", s.name, bak_status);
                    }
                }
            }
        }

        Commands::Inspect { path } => {
            tracing::info!(path = %path.display(), "inspecting save file");
            println!("Inspecting: {}", path.display());
            let save = SaveFile::from_file(&path)?;

            println!("\n--- Container & Checksum Status ---");
            println!(
                "Header FNV-1a32: {}",
                if save.container().header_ok() {
                    "OK"
                } else {
                    "MISMATCH"
                }
            );
            println!(
                "Payload FNV-1 32: {}",
                if save.container().payload_ok() {
                    "OK"
                } else {
                    "MISMATCH"
                }
            );

            if let Some(settings) = save.settings() {
                println!("\n--- Game Settings ---");
                println!("Playthrough : {}", settings.playthrough);
                println!("Difficulty  : {}", settings.difficulty_name());
                println!("Mode        : {}", settings.mode_name());
            }

            if let Some(eco) = save.economy()? {
                println!("\n--- Currencies ---");
                println!("Gold        : {}", eco.gold);
                println!("Renown EXP  : {}", eco.renown);
                println!("Karma Shards: {}", eco.karma_shards);
            }

            println!(
                "\n--- Block Table ({} Blocks) ---",
                save.block_table().blocks.len()
            );
            for b in &save.block_table().blocks {
                println!(
                    "  [{:<16}] 0x{:08X}..0x{:08X} ({} bytes)",
                    b.name,
                    b.start,
                    b.end,
                    b.end - b.start
                );
            }

            let units = save.units()?;
            let mut catalog = CatalogResolver::new();
            let _ = catalog.load_active_language("en");

            println!("\n--- Units ({} Total) ---", units.len());
            for (i, u) in units.iter().take(15).enumerate() {
                let unit_name = catalog.unit_name(u.person_id);
                let class_name = catalog.job_name(u.active_class);
                println!(
                    "  #{:<2} {:<16} (0x{:08X}) | Lvl: {:<2} EXP: {:<2} | Class: {:<14} (0x{:08X})",
                    i + 1,
                    unit_name,
                    u.person_id,
                    u.level,
                    u.exp,
                    class_name,
                    u.active_class
                );
            }
            if units.len() > 15 {
                println!("  ... and {} more units", units.len() - 15);
            }
        }

        Commands::Verify { path } => {
            tracing::info!(path = %path.display(), "verifying save file checksums");
            let save = SaveFile::from_file(&path)?;
            let issues = save.container().verify();
            if issues.is_empty() {
                tracing::info!(path = %path.display(), "save file integrity verified successfully");
                println!("✅ Save file integrity check passed: 100% Valid!");
            } else {
                tracing::error!(
                    path = %path.display(),
                    issue_count = issues.len(),
                    "save file integrity check failed"
                );
                for issue in &issues {
                    tracing::error!(issue = %issue, "integrity violation");
                }
                eprintln!("❌ Integrity check issues detected:");
                for issue in &issues {
                    eprintln!("  - {}", issue);
                }
                std::process::exit(1);
            }
        }

        Commands::RepairConvoy { path } => {
            tracing::info!(path = %path.display(), "repairing convoy warehouse");
            let mut save = SaveFile::from_file(&path)?;
            let count = save.repair_convoy()?;

            tracing::info!(salvaged_slots = count, "rebuilding transporter block");
            save.save_atomic(&path, 19)?;
            println!("✅ Convoy repaired and saved cleanly (salvaged {count} slots)!");
        }

        Commands::Locales => {
            tracing::info!("listing available game catalog languages");
            let data_dir = AssetLocator::resolve_data_dir()?;
            let mut languages = Vec::new();
            if let Ok(entries) = std::fs::read_dir(&data_dir) {
                for entry in entries.flatten() {
                    let path = entry.path();
                    if path.is_dir()
                        && path.join("catalog.rkyv").is_file()
                        && let Some(name) = path.file_name().and_then(|n| n.to_str())
                        && name != "common"
                    {
                        languages.push(name.to_string());
                    }
                }
            }
            languages.sort();
            if languages.is_empty() {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::NotFound,
                    "no game catalog languages found; ensure data/ directory is populated",
                )
                .into());
            }

            println!("=== Available Game Catalog Languages ===");
            for lang in languages {
                println!("  🌐 data/{lang}/catalog.rkyv");
            }
        }
    }

    Ok(())
}
