#![allow(dead_code)]

//! RomFS Message Extractor & FNV Hash Generator.
//!
//! Directly discovers and extracts multi-language message bundles from dumped Nintendo Switch
//! game RomFS structures (`Msg/<lang>/*.msbt.zst` and `GameData/*.bin`).

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use crate::msbt::MsbtFile;

/// Extractor orchestrator for Nintendo Switch RomFS folders.
pub struct RomFsExtractor {
    pub rom_root: PathBuf,
}

impl RomFsExtractor {
    pub fn new(rom_root: impl Into<PathBuf>) -> Self {
        let root = rom_root.into();
        let resolved = if root.join("Msg").is_dir() {
            root
        } else if root.join("romfs").join("Msg").is_dir() {
            root.join("romfs")
        } else if let Ok(entries) = std::fs::read_dir(&root) {
            let mut candidate = root.clone();
            for entry in entries.flatten() {
                let p = entry.path();
                if p.is_dir() {
                    if p.join("Msg").is_dir() {
                        candidate = p;
                        break;
                    } else if p.join("romfs").join("Msg").is_dir() {
                        candidate = p.join("romfs");
                        break;
                    }
                }
            }
            candidate
        } else {
            root
        };
        Self { rom_root: resolved }
    }

    /// Discovers all available language message directories under `Msg/`.
    /// Returns a list of `(normalized_lang_code, dir_path)`.
    ///
    /// Recognizes standard Nintendo Switch region codes:
    /// - `JPja` / `ja` -> "ja" (Japanese)
    /// - `USen` / `EUen` / `en` -> "en" (English)
    /// - `CNzh` / `zh-CN` / `zh` -> "zh" (Simplified Chinese)
    /// - `TWzh` / `zh-TW` -> "zh-TW" (Traditional Chinese)
    /// - `FRfr` / `EUfr` / `USfr` / `fr` -> "fr" (French)
    /// - `GEde` / `EUde` / `de` -> "de" (German)
    /// - `ITit` / `EUit` / `it` -> "it" (Italian)
    /// - `SPes` / `EUes` / `USes` / `es` -> "es" (Spanish)
    /// - `KRko` / `ko` -> "ko" (Korean)
    pub fn discover_languages(&self) -> Vec<(String, PathBuf)> {
        let mut list = Vec::new();
        let msg_root = self.rom_root.join("Msg");
        if let Ok(entries) = std::fs::read_dir(msg_root) {
            for entry in entries.flatten() {
                let path = entry.path();
                if !path.is_dir() {
                    continue;
                }
                let dirname = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
                let code = match dirname {
                    "JPja" | "ja" => "ja",
                    "USen" | "EUen" | "en" => "en",
                    "CNzh" | "zh-CN" | "zh" => "zh",
                    "TWzh" | "zh-TW" => "zh-TW",
                    "FRfr" | "EUfr" | "USfr" | "fr" => "fr",
                    "GEde" | "EUde" | "de" => "de",
                    "ITit" | "EUit" | "it" => "it",
                    "SPes" | "EUes" | "USes" | "es" => "es",
                    "KRko" | "ko" => "ko",
                    other => other,
                };
                list.push((code.to_string(), path));
            }
        }
        list.sort_by(|a, b| a.0.cmp(&b.0));
        list.dedup_by(|a, b| a.0 == b.0);
        list
    }

    /// Locate message directory for a specific language code.
    pub fn find_msg_dir(&self, lang: &str) -> Option<PathBuf> {
        let candidate = self.rom_root.join("Msg").join(lang);
        if candidate.is_dir() {
            return Some(candidate);
        }
        // Also check if discovered normalized codes match
        self.discover_languages()
            .into_iter()
            .find(|(code, _)| code == lang)
            .map(|(_, path)| path)
    }

    /// Read all MSBT files in a language folder into a label -> text dictionary.
    pub fn load_language_messages(&self, lang_dir: &Path) -> HashMap<String, String> {
        let mut map = HashMap::new();
        if let Ok(entries) = std::fs::read_dir(lang_dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                let file_name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
                if !file_name.contains(".msbt") {
                    continue;
                }
                let Ok(msbt) = MsbtFile::open(&path) else {
                    continue;
                };
                for (lbl, txt) in msbt.messages {
                    map.entry(lbl).or_insert(txt);
                }
            }
        }
        map
    }

    /// Extract strings from game binary data files (`GameData/*.bin`).
    pub fn extract_gamedata_strings(&self) -> Vec<String> {
        let mut strings = Vec::new();
        let gamedata_dir = self.rom_root.join("GameData");
        if let Ok(entries) = std::fs::read_dir(gamedata_dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.extension().and_then(|e| e.to_str()) != Some("bin") {
                    continue;
                }
                let Ok(raw) = std::fs::read(path) else {
                    continue;
                };
                for chunk in raw.split(|&b| b == 0) {
                    if !(3..=80).contains(&chunk.len()) {
                        continue;
                    }
                    let Ok(s) = std::str::from_utf8(chunk) else {
                        continue;
                    };
                    if s.chars().all(|c| {
                        c.is_alphanumeric()
                            || matches!(
                                c,
                                '_' | '+'
                                    | '＋'
                                    | '|'
                                    | '['
                                    | ']'
                                    | '-'
                                    | '.'
                                    | '・'
                                    | ' '
                                    | '/'
                                    | '('
                                    | ')'
                                    | '（'
                                    | '）'
                            )
                    }) {
                        strings.push(s.to_string());
                    }
                }
            }
        }
        strings.sort();
        strings.dedup();
        strings
    }
}
