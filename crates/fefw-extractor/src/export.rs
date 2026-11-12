//! Multi-Language YAML Serializer and Exporter with Dual-Pipeline rkyv binary generation.
//!
//! Organizes extracted game data into clean language directories:
//! - Human-readable debug/troubleshooting YAML files:
//!   `data/<lang>/*.yml` (items, jobs, skills, units, flags, supports)
//! - Production zero-copy binary archive:
//!   `data/<lang>/catalog.rkyv`

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use fefw_assets::CatalogResolver;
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

/// Convert and export catalogs into per-language YAML files and rkyv binary archives.
pub struct YamlExporter;

impl YamlExporter {
    /// Export structured data dictionaries into human-readable YAML files
    /// AND compile the binary `catalog.rkyv` archive for runtime zero-copy consumption.
    pub fn export_language_bundle(
        out_root: impl AsRef<Path>,
        lang: &str,
        bundle: &LanguageCatalogBundle<'_>,
    ) -> Result<()> {
        let lang_dir = out_root.as_ref().join(lang);
        fs::create_dir_all(&lang_dir)?;

        // 1. Write human-readable YAML files (for git diff, inspection, and extraction verification)
        let items_yaml = serde_yaml::to_string(bundle.items)
            .map_err(|e| fefw_core::SaveError::Corrupted(format!("YAML export error: {e}")))?;
        fs::write(lang_dir.join("items.yml"), items_yaml)?;

        let jobs_yaml = serde_yaml::to_string(bundle.jobs)
            .map_err(|e| fefw_core::SaveError::Corrupted(format!("YAML export error: {e}")))?;
        fs::write(lang_dir.join("jobs.yml"), jobs_yaml)?;

        let skills_yaml = serde_yaml::to_string(bundle.skills)
            .map_err(|e| fefw_core::SaveError::Corrupted(format!("YAML export error: {e}")))?;
        fs::write(lang_dir.join("skills.yml"), skills_yaml)?;

        let units_yaml = serde_yaml::to_string(bundle.units)
            .map_err(|e| fefw_core::SaveError::Corrupted(format!("YAML export error: {e}")))?;
        fs::write(lang_dir.join("units.yml"), units_yaml)?;

        let flags_yaml = serde_yaml::to_string(bundle.flags)
            .map_err(|e| fefw_core::SaveError::Corrupted(format!("YAML export error: {e}")))?;
        fs::write(lang_dir.join("flags.yml"), flags_yaml)?;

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

        // 2. Dual-Pipeline: compile newly written YAML files into catalog.rkyv binary archive
        CatalogResolver::compile_language_to_rkyv(out_root.as_ref(), lang)
            .map_err(|e| fefw_core::SaveError::Corrupted(format!("rkyv compilation error: {e}")))?;

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_export_language_bundle_dual_pipeline() {
        let temp_dir =
            std::env::temp_dir().join(format!("fefw_export_test_{}", std::process::id()));
        let mut items = BTreeMap::new();
        items.insert(
            "cac4f645".to_string(),
            LocalizedEntity {
                name: "Iron Sword".to_string(),
                id_tag: Some("IID_IRON_SWORD".to_string()),
                kind: None,
            },
        );

        let mut units = BTreeMap::new();
        units.insert(
            "95155a80".to_string(),
            LocalizedEntity {
                name: "Adebayor".to_string(),
                id_tag: Some("PID_ADEBAYOR".to_string()),
                kind: Some("char".to_string()),
            },
        );

        let jobs = BTreeMap::new();
        let skills = BTreeMap::new();
        let flags = BTreeMap::new();
        let mut support_chars = BTreeMap::new();
        support_chars.insert("Adebayor".to_string(), "Adebayor".to_string());

        let bundle = LanguageCatalogBundle {
            items: &items,
            jobs: &jobs,
            skills: &skills,
            units: &units,
            flags: &flags,
            support_chars: &support_chars,
        };

        let res = YamlExporter::export_language_bundle(&temp_dir, "en", &bundle);
        assert!(
            res.is_ok(),
            "Expected export_language_bundle to succeed: {:?}",
            res.err()
        );

        let en_dir = temp_dir.join("en");
        // Verify YAML files exist for troubleshooting
        assert!(en_dir.join("items.yml").exists());
        assert!(en_dir.join("units.yml").exists());
        assert!(en_dir.join("supports.yml").exists());

        // Verify rkyv binary archive exists for runtime zero-copy
        assert!(en_dir.join("catalog.rkyv").exists());

        // Clean up
        let _ = fs::remove_dir_all(&temp_dir);
    }
}
