//! Cross-platform Emulator Save Directory Sniffer and Slot Scanner.
//!
//! Automatically discovers Fortune's Weave save directories across:
//! - Eden Emulator (Windows `%APPDATA%/eden`, macOS `~/Library/Application Support/eden`, Linux `~/.local/share/eden`)
//! - Ryujinx Emulator (Windows `%APPDATA%/Ryujinx`, macOS `~/Library/Application Support/Ryujinx`, Linux `~/.config/Ryujinx`)
//! - Yuzu / Suyu Emulators

use std::fs;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use serde::{Deserialize, Serialize};
use tracing::{debug, trace};

pub const TITLE_ID: &str = "04007EF01F8AE000";

/// Information about a detected save slot in a save folder.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SlotInfo {
    pub path: PathBuf,
    pub name: String,
    pub is_auto: bool,
    pub has_backup: bool,
    pub mtime: u64,
}

fn get_home_dir() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
}

/// Returns standard platform candidate roots where Switch emulators store NAND user saves.
///
/// Discovers directories in a cross-platform manner across:
/// - Environment variables (`FEFW_SAVE_DIR`, `FEFW_SAVE_ROOT`)
/// - macOS (`~/Library/Application Support/{eden, Ryujinx, yuzu, suyu, sudachi}`)
/// - Linux XDG (`$XDG_DATA_HOME`, `$XDG_CONFIG_HOME`, Flatpak applications)
/// - Windows (`%APPDATA%` Roaming, `%LOCALAPPDATA%` Local, `%USERPROFILE%`)
pub fn candidate_save_roots() -> Vec<PathBuf> {
    let mut roots = Vec::new();

    // 1. Explicit user override via environment variables
    if let Ok(dir) = std::env::var("FEFW_SAVE_DIR") {
        roots.push(PathBuf::from(dir));
    }
    if let Ok(root) = std::env::var("FEFW_SAVE_ROOT") {
        roots.push(PathBuf::from(root));
    }

    // 2. Home directory resolution (macOS, Linux / SteamOS, Windows fallback)
    if let Some(home_p) = get_home_dir() {
        // macOS Application Support
        let app_support = home_p.join("Library").join("Application Support");
        for emu in &[
            "eden", "Eden", "Ryujinx", "ryujinx", "yuzu", "suyu", "sudachi",
        ] {
            let sub = if emu.eq_ignore_ascii_case("ryujinx") {
                Path::new("bis").join("user").join("save")
            } else {
                Path::new("nand").join("user").join("save")
            };
            roots.push(app_support.join(emu).join(&sub));
        }

        // Linux XDG_DATA_HOME (default ~/.local/share)
        let data_home = std::env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| home_p.join(".local").join("share"));
        for emu in &["eden", "Eden", "yuzu", "suyu", "sudachi"] {
            roots.push(data_home.join(emu).join("nand").join("user").join("save"));
        }

        // Linux XDG_CONFIG_HOME (default ~/.config)
        let config_home = std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| home_p.join(".config"));
        roots.push(
            config_home
                .join("Ryujinx")
                .join("bis")
                .join("user")
                .join("save"),
        );
        roots.push(
            config_home
                .join("ryujinx")
                .join("bis")
                .join("user")
                .join("save"),
        );

        // Linux Flatpak packages (standard on Steam Deck / SteamOS / desktop Linux)
        let var_app = home_p.join(".var").join("app");
        roots.push(
            var_app
                .join("org.ryujinx.Ryujinx")
                .join("config")
                .join("Ryujinx")
                .join("bis")
                .join("user")
                .join("save"),
        );
        roots.push(
            var_app
                .join("org.yuzu_emu.yuzu")
                .join("data")
                .join("yuzu")
                .join("nand")
                .join("user")
                .join("save"),
        );
        roots.push(
            var_app
                .join("org.suyu_emu.suyu")
                .join("data")
                .join("suyu")
                .join("nand")
                .join("user")
                .join("save"),
        );
        roots.push(
            var_app
                .join("org.sudachi_emu.sudachi")
                .join("data")
                .join("sudachi")
                .join("nand")
                .join("user")
                .join("save"),
        );
        roots.push(
            var_app
                .join("io.github.eden_emu.eden")
                .join("data")
                .join("eden")
                .join("nand")
                .join("user")
                .join("save"),
        );
    }

    // 3. Windows APPDATA (Roaming) and LOCALAPPDATA (Local)
    for env_var in &["APPDATA", "LOCALAPPDATA"] {
        if let Ok(appdata) = std::env::var(env_var) {
            let appdata_p = PathBuf::from(appdata);
            for emu in &["eden", "Eden", "yuzu", "suyu", "sudachi"] {
                roots.push(appdata_p.join(emu).join("nand").join("user").join("save"));
            }
            roots.push(
                appdata_p
                    .join("Ryujinx")
                    .join("bis")
                    .join("user")
                    .join("save"),
            );
            roots.push(
                appdata_p
                    .join("ryujinx")
                    .join("bis")
                    .join("user")
                    .join("save"),
            );
        }
    }

    // Deduplicate and retain only directories that actually exist
    let mut seen = std::collections::HashSet::new();
    roots.retain(|p| p.is_dir() && seen.insert(p.clone()));
    roots
}

/// Recursively scans candidate roots for Fortune's Weave Title ID (`04007EF01F8AE000`)
/// and returns all valid save folders sorted by latest modification time.
pub fn find_save_directories() -> Vec<PathBuf> {
    let mut found: Vec<(u64, PathBuf)> = Vec::new();
    let roots = candidate_save_roots();
    trace!(
        candidates = roots.len(),
        "scanning emulator save candidate roots"
    );

    for root in roots {
        if let Ok(entries) = fs::read_dir(root) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.is_dir() {
                    scan_directory_for_title(&path, &mut found);
                }
            }
        }
    }

    found.sort_by_key(|a| std::cmp::Reverse(a.0));
    let dirs: Vec<PathBuf> = found.into_iter().map(|(_, p)| p).collect();
    debug!(
        discovered = dirs.len(),
        "discovered Fortune's Weave title save directories"
    );
    dirs
}

fn scan_directory_for_title(dir: &Path, found: &mut Vec<(u64, PathBuf)>) {
    let dir_name = dir.file_name().and_then(|n| n.to_str()).unwrap_or("");
    if dir_name.eq_ignore_ascii_case(TITLE_ID) {
        let direct_slots = scan_save_slots(dir);
        if let Some(newest) = direct_slots.iter().max_by_key(|s| s.mtime) {
            found.push((newest.mtime, dir.to_path_buf()));
        }
    }

    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
                if name.eq_ignore_ascii_case(TITLE_ID) {
                    // Check if TITLE_ID directly contains save slots
                    let direct_slots = scan_save_slots(&path);
                    if let Some(newest) = direct_slots.iter().max_by_key(|s| s.mtime) {
                        found.push((newest.mtime, path.clone()));
                    }
                    // Look for save slots inside subdirectories
                    if let Ok(sub_entries) = fs::read_dir(&path) {
                        for sub in sub_entries.flatten() {
                            let sub_p = sub.path();
                            if sub_p.is_dir() {
                                let sub_slots = scan_save_slots(&sub_p);
                                if let Some(newest) = sub_slots.iter().max_by_key(|s| s.mtime) {
                                    found.push((newest.mtime, sub_p));
                                }
                            }
                        }
                    }
                } else {
                    scan_directory_for_title(&path, found);
                }
            }
        }
    }
}

/// Scan a specific save directory and identify all slot files (Auto, Chapter_*, Route_*).
pub fn scan_save_slots(dir: impl AsRef<Path>) -> Vec<SlotInfo> {
    let mut slots = Vec::new();
    let dir_p = dir.as_ref();

    if let Ok(entries) = fs::read_dir(dir_p) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_file() {
                let name = path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("")
                    .to_string();

                let name_lower = name.to_ascii_lowercase();
                if name_lower.ends_with(".bak")
                    || name_lower.ends_with(".tmp")
                    || name_lower.starts_with('.')
                {
                    continue;
                }

                // Check for slot naming patterns (case-insensitive across platforms)
                let is_slot = name_lower == "auto"
                    || name_lower.starts_with("chapter_")
                    || name_lower.starts_with("route_")
                    || name_lower.starts_with("save");

                if is_slot {
                    let is_auto = name_lower == "auto";
                    let mut bak_os = path.clone().into_os_string();
                    bak_os.push(".bak");
                    let has_backup = PathBuf::from(bak_os).exists();

                    let mtime = path
                        .metadata()
                        .and_then(|m| m.modified())
                        .and_then(|t| {
                            t.duration_since(UNIX_EPOCH)
                                .map_err(|_| std::io::Error::other("time"))
                        })
                        .map(|d| d.as_secs())
                        .unwrap_or(0);

                    slots.push(SlotInfo {
                        path,
                        name,
                        is_auto,
                        has_backup,
                        mtime,
                    });
                }
            }
        }
    }

    // Auto (the live save) first, then the rest newest first (mtime descending)
    slots.sort_by(|a, b| {
        if a.is_auto != b.is_auto {
            if a.is_auto {
                std::cmp::Ordering::Less
            } else {
                std::cmp::Ordering::Greater
            }
        } else {
            b.mtime.cmp(&a.mtime).then_with(|| a.name.cmp(&b.name))
        }
    });

    trace!(
        dir = %dir_p.display(),
        slots_found = slots.len(),
        "scanned save directory for valid slots"
    );

    slots
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_scan_save_slots_in_tempdir() {
        let temp = std::env::temp_dir().join("test_fefw_sniffer");
        let _ = fs::remove_dir_all(&temp);
        fs::create_dir_all(&temp).expect("create dir");

        let auto_file = temp.join("Auto");
        let ch_file = temp.join("Chapter_Ism_0_2");
        let bak_file = temp.join("Chapter_Ism_0_2.bak");
        let junk_file = temp.join("random.txt");

        fs::write(&auto_file, b"test").expect("write");
        fs::write(&ch_file, b"test").expect("write");
        fs::write(&bak_file, b"test").expect("write");
        fs::write(&junk_file, b"test").expect("write");

        let slots = scan_save_slots(&temp);
        assert_eq!(slots.len(), 2);
        assert_eq!(slots[0].name, "Auto");
        assert!(slots[0].is_auto);
        assert!(!slots[0].has_backup);

        assert_eq!(slots[1].name, "Chapter_Ism_0_2");
        assert!(!slots[1].is_auto);
        assert!(slots[1].has_backup);

        let _ = fs::remove_dir_all(&temp);
    }

    #[test]
    fn test_scan_directory_for_title_direct() {
        let parent = std::env::temp_dir().join(format!("test_title_dir_{}", std::process::id()));
        let temp = parent.join(TITLE_ID);
        let _ = fs::remove_dir_all(&parent);
        fs::create_dir_all(&temp).expect("create dir");
        let auto_file = temp.join("Auto");
        fs::write(&auto_file, b"test").expect("write");

        let mut found = Vec::new();
        scan_directory_for_title(&temp, &mut found);
        assert!(
            !found.is_empty(),
            "direct title directory should be discovered"
        );

        let _ = fs::remove_dir_all(&parent);
    }
}
