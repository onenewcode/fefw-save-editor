//! Multi-Language YAML Serializer and Exporter.
//!
//! Organizes extracted game data into clean language directories:
//! - `data/<lang>/*.yml` (e.g. `data/en/*.yml`, `data/ja/*.yml`, `data/zh-CN/*.yml`, etc.)
//! - `data/<lang>/supports.yml` (localized character names when present)

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use fefw_core::Result;
use serde::{Deserialize, Serialize};

#[derive(Debug, Serialize, Deserialize)]
pub struct LocalizedEntity {
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id_tag: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
}

/// Catalog data bundle container for a single language export.
#[derive(Debug)]
pub struct LanguageCatalogBundle<'a> {
    pub items: &'a BTreeMap<String, LocalizedEntity>,
    pub jobs: &'a BTreeMap<String, LocalizedEntity>,
    pub skills: &'a BTreeMap<String, LocalizedEntity>,
    pub units: &'a BTreeMap<String, LocalizedEntity>,
    pub flags: &'a BTreeMap<String, LocalizedEntity>,
    pub support_chars: &'a BTreeMap<String, String>,
}

/// Convert and export catalogs into per-language YAML files.
pub struct YamlExporter;

impl YamlExporter {
    /// Export structured data dictionaries into language subdirectories.
    pub fn export_language_bundle(
        out_root: impl AsRef<Path>,
        lang: &str,
        bundle: &LanguageCatalogBundle<'_>,
    ) -> Result<()> {
        let lang_dir = out_root.as_ref().join(lang);
        fs::create_dir_all(&lang_dir)?;

        // Write items.yml
        let items_yaml = serde_yaml::to_string(bundle.items)
            .map_err(|e| fefw_core::SaveError::Corrupted(format!("YAML export error: {e}")))?;
        fs::write(lang_dir.join("items.yml"), items_yaml)?;

        // Write jobs.yml
        let jobs_yaml = serde_yaml::to_string(bundle.jobs)
            .map_err(|e| fefw_core::SaveError::Corrupted(format!("YAML export error: {e}")))?;
        fs::write(lang_dir.join("jobs.yml"), jobs_yaml)?;

        // Write skills.yml
        let skills_yaml = serde_yaml::to_string(bundle.skills)
            .map_err(|e| fefw_core::SaveError::Corrupted(format!("YAML export error: {e}")))?;
        fs::write(lang_dir.join("skills.yml"), skills_yaml)?;

        // Write units.yml
        let units_yaml = serde_yaml::to_string(bundle.units)
            .map_err(|e| fefw_core::SaveError::Corrupted(format!("YAML export error: {e}")))?;
        fs::write(lang_dir.join("units.yml"), units_yaml)?;

        // Write flags.yml
        let flags_yaml = serde_yaml::to_string(bundle.flags)
            .map_err(|e| fefw_core::SaveError::Corrupted(format!("YAML export error: {e}")))?;
        fs::write(lang_dir.join("flags.yml"), flags_yaml)?;

        // Write supports.yml (localized character names for support relationships)
        if !bundle.support_chars.is_empty() {
            #[derive(Serialize)]
            struct LangSupports<'a> {
                characters: &'a BTreeMap<String, String>,
            }
            let supports_yaml = serde_yaml::to_string(&LangSupports {
                characters: bundle.support_chars,
            })
            .map_err(|e| fefw_core::SaveError::Corrupted(format!("YAML export error: {e}")))?;
            fs::write(lang_dir.join("supports.yml"), supports_yaml)?;
        }

        Ok(())
    }
}
