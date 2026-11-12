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

/// Returns standard platform candidate roots where Switch emulators store NAND user saves.
pub fn candidate_save_roots() -> Vec<PathBuf> {
    let mut roots = Vec::new();

    // Home directory resolution
    if let Ok(home) = std::env::var("HOME") {
        let home_p = Path::new(&home);

        // macOS Application Support
        let app_support = home_p.join("Library").join("Application Support");
        roots.push(
            app_support
                .join("eden")
                .join("nand")
                .join("user")
                .join("save"),
        );
        roots.push(
            app_support
                .join("Ryujinx")
                .join("bis")
                .join("user")
                .join("save"),
        );
        roots.push(
            app_support
                .join("yuzu")
                .join("nand")
                .join("user")
                .join("save"),
        );

        // Linux .local / .config
        let local_share = home_p.join(".local").join("share");
        roots.push(
            local_share
                .join("eden")
                .join("nand")
                .join("user")
                .join("save"),
        );
        roots.push(
            local_share
                .join("yuzu")
                .join("nand")
                .join("user")
                .join("save"),
        );

        let config_dir = home_p.join(".config");
        roots.push(
            config_dir
                .join("Ryujinx")
                .join("bis")
                .join("user")
                .join("save"),
        );
    }

    // Windows APPDATA resolution
    if let Ok(appdata) = std::env::var("APPDATA") {
        let appdata_p = Path::new(&appdata);
        roots.push(
            appdata_p
                .join("eden")
                .join("nand")
                .join("user")
                .join("save"),
        );
        roots.push(
            appdata_p
                .join("Eden")
                .join("nand")
                .join("user")
                .join("save"),
        );
        roots.push(
            appdata_p
                .join("Ryujinx")
                .join("bis")
                .join("user")
                .join("save"),
        );
        roots.push(
            appdata_p
                .join("yuzu")
                .join("nand")
                .join("user")
                .join("save"),
        );
    }

    roots.retain(|p| p.is_dir());
    roots
}

/// Recursively scans candidate roots for Fortune's Weave Title ID (`04007EF01F8AE000`)
/// and returns all valid save folders sorted by latest modification time.
pub fn find_save_directories() -> Vec<PathBuf> {
    let mut found: Vec<(u64, PathBuf)> = Vec::new();

    for root in candidate_save_roots() {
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
    found.into_iter().map(|(_, p)| p).collect()
}

fn scan_directory_for_title(dir: &Path, found: &mut Vec<(u64, PathBuf)>) {
    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
                if name.eq_ignore_ascii_case(TITLE_ID) {
                    // Look for save slots inside
                    if let Ok(sub_entries) = fs::read_dir(&path) {
                        for sub in sub_entries.flatten() {
                            let sub_p = sub.path();
                            let auto_p = sub_p.join("Auto");
                            if auto_p.is_file() {
                                let mtime = auto_p
                                    .metadata()
                                    .and_then(|m| m.modified())
                                    .and_then(|t| {
                                        t.duration_since(UNIX_EPOCH)
                                            .map_err(|_| std::io::Error::other("time"))
                                    })
                                    .map(|d| d.as_secs())
                                    .unwrap_or(0);
                                found.push((mtime, sub_p));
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

                if name.ends_with(".bak") || name.ends_with(".tmp") || name.starts_with('.') {
                    continue;
                }

                // Check for slot naming patterns
                let is_slot = name == "Auto"
                    || name.starts_with("Chapter_")
                    || name.starts_with("Route_")
                    || name.starts_with("save");

                if is_slot {
                    let is_auto = name == "Auto";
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

    // Sort Auto first, then alphabetically by name
    slots.sort_by(|a, b| {
        if a.is_auto && !b.is_auto {
            std::cmp::Ordering::Less
        } else if !a.is_auto && b.is_auto {
            std::cmp::Ordering::Greater
        } else {
            a.name.cmp(&b.name)
        }
    });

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
}
