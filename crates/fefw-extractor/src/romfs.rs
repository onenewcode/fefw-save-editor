//! RomFS Message Extractor & FNV Hash Generator.

use std::collections::{HashMap, hash_map::Entry};
use std::fs;
use std::path::{Path, PathBuf};

use fefw_assets::ItemKind;
use tracing::{debug, info};

use crate::diagnostics::{ExtractionReport, preview, sample_debug};
use crate::item_table::ItemTableReader;
use crate::msbt::{MsbtFile, MsbtReport};

const STAGE: &str = "romfs";

/// Extractor orchestrator for Nintendo Switch RomFS folders.
pub struct RomFsExtractor {
    pub rom_root: PathBuf,
}

impl RomFsExtractor {
    pub fn new(rom_root: impl Into<PathBuf>, report: &mut ExtractionReport) -> Self {
        let root = rom_root.into();
        let supplied_root = root.clone();
        let msg_root = root.join("Msg");
        let resolved = if msg_root.is_dir() {
            root
        } else if root.join("romfs").join("Msg").is_dir() {
            root.join("romfs")
        } else {
            let mut candidate = root.clone();
            match fs::read_dir(&root) {
                Ok(entries) => {
                    for entry in entries {
                        let entry = match entry {
                            Ok(entry) => entry,
                            Err(error) => {
                                report.failed(
                                    STAGE,
                                    "unreadable_directory_entry",
                                    "continuing RomFS root scan",
                                    format!("path={}, error={error}", root.display()),
                                );
                                continue;
                            }
                        };
                        let path = entry.path();
                        if !path.is_dir() {
                            continue;
                        }
                        if path.join("Msg").is_dir() {
                            candidate = path;
                            break;
                        }
                        if path.join("romfs").join("Msg").is_dir() {
                            candidate = path.join("romfs");
                            break;
                        }
                    }
                    candidate
                }
                Err(error) => {
                    report.failed(
                        STAGE,
                        "unreadable_rom_root",
                        "continuing with the supplied path",
                        format!("path={}, error={error}", root.display()),
                    );
                    root
                }
            }
        };

        debug!(
            supplied_root = %supplied_root.display(),
            resolved_root = %resolved.display(),
            "resolved RomFS root"
        );
        Self { rom_root: resolved }
    }

    /// Discovers all available language message directories under `Msg/`.
    pub fn discover_languages(&mut self, report: &mut ExtractionReport) -> Vec<(String, PathBuf)> {
        let mut list = Vec::new();
        let mut ignored_entries = Vec::new();
        let mut read_errors = Vec::new();
        let msg_root = self.rom_root.join("Msg");

        match fs::read_dir(&msg_root) {
            Ok(entries) => {
                for entry in entries {
                    let entry = match entry {
                        Ok(entry) => entry,
                        Err(error) => {
                            read_errors.push(error.to_string());
                            continue;
                        }
                    };
                    let path = entry.path();
                    if !path.is_dir() {
                        ignored_entries.push(path.display().to_string());
                        continue;
                    }
                    let Some(dirname) = path.file_name().and_then(|name| name.to_str()) else {
                        report.failed(
                            STAGE,
                            "non_utf8_language_directory",
                            "skipping language directory",
                            format!("path={}", path.display()),
                        );
                        continue;
                    };
                    let code = normalize_language_code(dirname);
                    if code != dirname {
                        debug!(
                            stage = STAGE,
                            directory = dirname,
                            language = code,
                            "normalized language directory"
                        );
                    }
                    list.push((code.to_string(), path));
                }
            }
            Err(error) => {
                report.failed(
                    STAGE,
                    "unreadable_msg_root",
                    "continuing without language packs",
                    format!("path={}, error={error}", msg_root.display()),
                );
            }
        }

        if !ignored_entries.is_empty() {
            report.ignored(
                STAGE,
                "non_directory_msg_entries",
                "skipped during language discovery",
                format!(
                    "path={}, count={}, examples={}",
                    msg_root.display(),
                    ignored_entries.len(),
                    sample_debug(&ignored_entries)
                ),
            );
        }
        if !read_errors.is_empty() {
            report.failed(
                STAGE,
                "unreadable_directory_entries",
                "skipped during language discovery",
                format!(
                    "path={}, count={}, examples={}",
                    msg_root.display(),
                    read_errors.len(),
                    sample_debug(&read_errors)
                ),
            );
        }

        let before = list.len();
        list.sort_by(|left, right| left.0.cmp(&right.0));
        list.dedup_by(|left, right| {
            let duplicate = left.0 == right.0;
            if duplicate {
                report.ignored(
                    STAGE,
                    "duplicate_language_code",
                    "keeping first discovered directory",
                    format!(
                        "language={}, kept={}, ignored={}",
                        left.0,
                        left.1.display(),
                        right.1.display()
                    ),
                );
            }
            duplicate
        });
        info!(
            directories = before,
            languages = list.len(),
            "discovered language packs"
        );
        list
    }

    /// Locate message directory for a specific language code.
    pub fn find_msg_dir(&self, lang: &str, report: &mut ExtractionReport) -> Option<PathBuf> {
        let candidate = self.rom_root.join("Msg").join(lang);
        if candidate.is_dir() {
            return Some(candidate);
        }
        let msg_root = self.rom_root.join("Msg");
        let entries = match fs::read_dir(&msg_root) {
            Ok(entries) => entries,
            Err(error) => {
                report.failed(
                    STAGE,
                    "unreadable_msg_root",
                    "continuing without Japanese identifier aliases",
                    format!("path={}, error={error}", msg_root.display()),
                );
                return None;
            }
        };
        for entry in entries {
            let entry = match entry {
                Ok(entry) => entry,
                Err(error) => {
                    report.failed(
                        STAGE,
                        "unreadable_directory_entry",
                        "continuing Japanese language lookup",
                        format!("path={}, error={error}", msg_root.display()),
                    );
                    continue;
                }
            };
            if entry.path().is_dir()
                && entry
                    .file_name()
                    .to_str()
                    .is_some_and(|name| normalize_language_code(name) == lang)
            {
                return Some(entry.path());
            }
        }
        None
    }

    /// Read all MSBT files in a language folder into a label -> text dictionary.
    pub fn load_language_messages(
        &self,
        lang_dir: &Path,
        report: &mut ExtractionReport,
    ) -> HashMap<String, String> {
        let mut map = HashMap::new();
        let mut paths = Vec::new();
        let mut ignored_entries = Vec::new();
        let mut read_errors = Vec::new();

        match fs::read_dir(lang_dir) {
            Ok(entries) => {
                for entry in entries {
                    let entry = match entry {
                        Ok(entry) => entry,
                        Err(error) => {
                            read_errors.push(error.to_string());
                            continue;
                        }
                    };
                    let path = entry.path();
                    let Some(file_name) = path.file_name().and_then(|name| name.to_str()) else {
                        report.failed(
                            STAGE,
                            "non_utf8_message_filename",
                            "skipping message file",
                            format!("path={}", path.display()),
                        );
                        continue;
                    };
                    let is_msbt = ["msbt", "zst"].contains(
                        &path
                            .extension()
                            .and_then(|extension| extension.to_str())
                            .unwrap_or_default(),
                    ) && file_name.contains(".msbt");
                    if !is_msbt {
                        ignored_entries.push(file_name.to_string());
                        continue;
                    }
                    paths.push(path);
                }
            }
            Err(error) => {
                report.failed(
                    STAGE,
                    "unreadable_language_directory",
                    "continuing without MSBT messages",
                    format!("path={}, error={error}", lang_dir.display()),
                );
            }
        }

        if !ignored_entries.is_empty() {
            report.ignored(
                STAGE,
                "non_msbt_files",
                "skipped during message loading",
                format!(
                    "path={}, count={}, examples={}",
                    lang_dir.display(),
                    ignored_entries.len(),
                    sample_debug(&ignored_entries)
                ),
            );
        }
        if !read_errors.is_empty() {
            report.failed(
                STAGE,
                "unreadable_directory_entries",
                "skipped during message loading",
                format!(
                    "path={}, count={}, examples={}",
                    lang_dir.display(),
                    read_errors.len(),
                    sample_debug(&read_errors)
                ),
            );
        }

        paths.sort();
        info!(path = %lang_dir.display(), files = paths.len(), "loading MSBT message files");

        for path in paths {
            let mut msbt_report = MsbtReport::default();
            match MsbtFile::open(&path, &mut msbt_report) {
                Ok(msbt) => {
                    msbt_report.copy_to(report);
                    for (label, text) in msbt.messages {
                        if text.is_empty() {
                            report.ignored(
                                STAGE,
                                "empty_message_text",
                                "inserting empty value",
                                format!("path={}, label={}", path.display(), preview(&label)),
                            );
                        }
                        match map.entry(label) {
                            Entry::Vacant(entry) => {
                                entry.insert(text);
                            }
                            Entry::Occupied(entry) => {
                                report.ignored(
                                    STAGE,
                                    "duplicate_message_label",
                                    "keeping first localized text",
                                    format!(
                                        "path={}, label={}, ignored_text={}",
                                        path.display(),
                                        preview(entry.key()),
                                        preview(&text)
                                    ),
                                );
                            }
                        }
                    }
                }
                Err(error) => {
                    msbt_report.copy_to(report);
                    report.failed(
                        STAGE,
                        "open_failed",
                        "skipping MSBT message file",
                        format!("path={}, error={error}", path.display()),
                    );
                }
            }
        }

        if map.is_empty() {
            report.fallback(
                STAGE,
                "empty_message_catalog",
                "falling back to raw identifiers",
                format!("path={}", lang_dir.display()),
            );
        }
        map
    }

    /// Decode native item kind metadata from `GameData/Item.bin`.
    pub fn load_item_table(&self, report: &mut ExtractionReport) -> HashMap<String, ItemKind> {
        let path = self.rom_root.join("GameData").join("Item.bin");
        let raw = match fs::read(&path) {
            Ok(raw) => raw,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                report.failed(
                    STAGE,
                    "missing_item_table",
                    "continuing without native item categories",
                    format!("path={}", path.display()),
                );
                return HashMap::new();
            }
            Err(error) => {
                report.failed(
                    STAGE,
                    "unreadable_item_table",
                    "continuing without native item categories",
                    format!("path={}, error={error}", path.display()),
                );
                return HashMap::new();
            }
        };
        let item_table = ItemTableReader::parse_bytes(&raw, report);
        if item_table.is_empty() {
            report.failed(
                STAGE,
                "empty_item_table",
                "continuing without native item categories",
                format!("path={}, bytes={}", path.display(), raw.len()),
            );
        }
        item_table
    }

    /// Extract strings from game binary data files (`GameData/*.bin`).
    pub fn extract_gamedata_strings(&self, report: &mut ExtractionReport) -> Vec<String> {
        let mut strings = Vec::new();
        let mut ignored_files = Vec::new();
        let mut read_errors = Vec::new();
        let mut skipped_chunks = 0u64;
        let mut invalid_utf8_chunks = 0u64;
        let mut rejected_characters = 0u64;
        let gamedata_dir = self.rom_root.join("GameData");

        match fs::read_dir(&gamedata_dir) {
            Ok(entries) => {
                for entry in entries {
                    let entry = match entry {
                        Ok(entry) => entry,
                        Err(error) => {
                            read_errors.push(error.to_string());
                            continue;
                        }
                    };
                    let path = entry.path();
                    if path.extension().and_then(|extension| extension.to_str()) != Some("bin") {
                        ignored_files.push(path.display().to_string());
                        continue;
                    }
                    let raw = match fs::read(&path) {
                        Ok(raw) => raw,
                        Err(error) => {
                            report.failed(
                                STAGE,
                                "read_failed",
                                "skipping GameData binary",
                                format!("path={}, error={error}", path.display()),
                            );
                            continue;
                        }
                    };
                    for chunk in raw.split(|byte| *byte == 0) {
                        if !(3..=80).contains(&chunk.len()) {
                            skipped_chunks += 1;
                            continue;
                        }
                        let Ok(value) = std::str::from_utf8(chunk) else {
                            invalid_utf8_chunks += 1;
                            continue;
                        };
                        if is_identifier_candidate(value) {
                            strings.push(value.to_string());
                        } else {
                            rejected_characters += 1;
                            report.ignored_verbose(
                                STAGE,
                                "invalid_identifier_characters",
                                "skipped string with unsupported characters",
                                format!("path={}, value={}", path.display(), preview(value)),
                            );
                        }
                    }
                }
            }
            Err(error) => {
                report.failed(
                    STAGE,
                    "unreadable_gamedata_directory",
                    "continuing without GameData identifiers",
                    format!("path={}, error={error}", gamedata_dir.display()),
                );
            }
        }

        if !ignored_files.is_empty() {
            report.ignored(
                STAGE,
                "non_bin_gamedata_files",
                "skipped during identifier scan",
                format!(
                    "path={}, count={}, examples={}",
                    gamedata_dir.display(),
                    ignored_files.len(),
                    sample_debug(&ignored_files)
                ),
            );
        }
        if !read_errors.is_empty() {
            report.failed(
                STAGE,
                "unreadable_directory_entries",
                "skipped during identifier scan",
                format!(
                    "path={}, count={}, examples={}",
                    gamedata_dir.display(),
                    read_errors.len(),
                    sample_debug(&read_errors)
                ),
            );
        }
        if skipped_chunks > 0 {
            report.ignored_many(
                STAGE,
                "out_of_range_chunks",
                "skipped chunks outside 3..=80 bytes",
                skipped_chunks,
                format!("path={}", gamedata_dir.display()),
            );
        }
        if invalid_utf8_chunks > 0 {
            report.failed_many(
                STAGE,
                "invalid_utf8_chunks",
                "skipped non-UTF-8 identifier candidates",
                invalid_utf8_chunks,
                format!(
                    "path={}, count={invalid_utf8_chunks}",
                    gamedata_dir.display()
                ),
            );
        }
        if rejected_characters > 0 {
            // Display-only aggregate: every rejection is already counted once by the
            // per-item `ignored_verbose` call above, so re-reporting through the report
            // would double the `invalid_identifier_characters` count.
            info!(
                path = %gamedata_dir.display(),
                count = rejected_characters,
                "skipped strings with unsupported characters"
            );
        }

        let before = strings.len();
        strings.sort();
        strings.dedup();
        if before > strings.len() {
            report.ignored_many(
                STAGE,
                "duplicate_identifiers",
                "deduplicated GameData identifier candidates",
                (before - strings.len()) as u64,
                format!("path={}", gamedata_dir.display()),
            );
        }
        if strings.is_empty() {
            report.failed(
                STAGE,
                "no_gamedata_identifiers",
                "exporting empty catalogs",
                format!("path={}", gamedata_dir.display()),
            );
        }
        strings
    }
}

fn normalize_language_code(dirname: &str) -> &str {
    match dirname {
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
    }
}

fn is_identifier_candidate(value: &str) -> bool {
    value.chars().all(|character| {
        character.is_alphanumeric()
            || matches!(
                character,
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
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn test_rejected_identifier_is_counted_once() {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("system clock before UNIX epoch")
            .as_nanos();
        let root =
            std::env::temp_dir().join(format!("fefw_romfs_diag_{}_{}", std::process::id(), nonce));
        let gamedata = root.join("GameData");
        fs::create_dir_all(&gamedata).expect("create GameData");
        // Length-valid, UTF-8, but containing a character outside the identifier set.
        fs::write(gamedata.join("tables.bin"), b"ABC!DEF\0").expect("write table");

        let extractor = RomFsExtractor {
            rom_root: root.clone(),
        };
        let mut report = ExtractionReport::default();
        let strings = extractor.extract_gamedata_strings(&mut report);
        assert!(strings.is_empty());
        // One rejection must be counted exactly once, not once per item plus a summary.
        assert_eq!(report.count_for(STAGE, "invalid_identifier_characters"), 1);

        fs::remove_dir_all(root).expect("clean up");
    }
}
