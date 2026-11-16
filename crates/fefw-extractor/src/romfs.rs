//! Deterministic RomFS root and language discovery.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use fefw_core::{Result, SaveError};

use crate::diagnostics::{ExtractionReport, is_safe_path_component};

pub(crate) struct RomFsExtractor {
    pub rom_root: PathBuf,
}

impl RomFsExtractor {
    pub(crate) fn new(root: &Path, report: &mut ExtractionReport) -> Self {
        let resolved = if root.join("Msg").is_dir() {
            root.to_owned()
        } else if root.join("romfs/Msg").is_dir() {
            root.join("romfs")
        } else {
            report.failed(
                "romfs",
                "missing_msg_root",
                "requiring an explicit RomFS root",
                root.display().to_string(),
            );
            root.to_owned()
        };
        Self { rom_root: resolved }
    }

    pub(crate) fn discover_languages(
        &self,
        report: &mut ExtractionReport,
        selected: &BTreeMap<String, String>,
        requested: Option<&str>,
    ) -> Result<Vec<(String, PathBuf)>> {
        let mut languages = BTreeMap::new();
        let mut entries =
            fs::read_dir(self.rom_root.join("Msg"))?.collect::<std::io::Result<Vec<_>>>()?;
        entries.sort_by_key(fs::DirEntry::file_name);
        for entry in entries {
            if !entry.file_type()?.is_dir() {
                continue;
            }
            let name = entry.file_name();
            let name = name
                .to_str()
                .ok_or_else(|| SaveError::Corrupted("non-UTF-8 language directory".to_owned()))?;
            let language = normalize_language_code(name);
            if requested.is_some_and(|requested| !language.eq_ignore_ascii_case(requested)) {
                continue;
            }
            if !is_safe_path_component(language) {
                report.failed(
                    "romfs",
                    "unsafe_language_code",
                    "skipping language directory",
                    name.to_owned(),
                );
                continue;
            }
            if selected
                .get(language)
                .is_some_and(|requested| requested != name)
            {
                continue;
            }
            if let Some(previous) = languages.insert(language.to_owned(), entry.path()) {
                return Err(SaveError::Corrupted(format!(
                    "ambiguous language {language}: {} and {}; select one source in the profile's language_directories",
                    previous.display(),
                    entry.path().display()
                )));
            }
        }
        for language in selected.keys() {
            if requested.is_some_and(|requested| !language.eq_ignore_ascii_case(requested)) {
                continue;
            }
            if !languages.contains_key(language) {
                return Err(SaveError::Corrupted(format!(
                    "configured language directory for {language} was not found"
                )));
            }
        }
        Ok(languages.into_iter().collect())
    }
}

fn normalize_language_code(name: &str) -> &str {
    match name {
        "JPja" => "ja",
        "USen" | "EUen" => "en",
        "CNzh" | "zh-CN" => "zh",
        "TWzh" => "zh-TW",
        "FRfr" | "EUfr" | "USfr" => "fr",
        "GEde" | "EUde" => "de",
        "ITit" | "EUit" => "it",
        "SPes" | "EUes" | "USes" => "es",
        "KRko" => "ko",
        other => other,
    }
}
