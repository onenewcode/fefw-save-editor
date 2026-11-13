//! Multi-Language Catalog Exporter.
//!
//! Supports configurable dual-pipeline export:
//! 1. Human-readable `.yml` files (`items.yml`, `jobs.yml`, `skills.yml`, `units.yml`, `flags.yml`, `supports.yml`)
//!    for git diff, manual inspection, and extractor troubleshooting.
//! 2. Production zero-copy `catalog.rkyv` binary archives for runtime consumption.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use clap::ValueEnum;
use fefw_assets::catalog::{
    FlagDisplayInfo, ItemDisplayInfo, JobDisplayInfo, LanguageCatalogArchive, SkillDisplayInfo,
    UnitDisplayInfo, classify_flag_category, classify_item_kind,
};
use fefw_core::Result;
use serde::{Deserialize, Serialize};

/// Configurable output format for the catalog extractor.
#[derive(ValueEnum, Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum ExportFormat {
    /// Export zero-copy catalog.rkyv binary archive only (production runtime default)
    #[default]
    Rkyv,
    /// Export human-readable *.yml files only (manual inspection/troubleshooting)
    Yaml,
    /// Export both zero-copy catalog.rkyv binary archives and *.yml inspection files
    All,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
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

fn write_yaml<T: Serialize>(path: impl AsRef<Path>, data: &T) -> Result<()> {
    let yaml = serde_yaml::to_string(data)
        .map_err(|e| fefw_core::SaveError::Corrupted(format!("YAML export error: {e}")))?;
    fs::write(path, yaml)?;
    Ok(())
}

/// Dual-pipeline catalog exporter for YAML inspection files and zero-copy binary archives.
pub struct DualCatalogExporter;

impl DualCatalogExporter {
    /// Export structured catalog bundle according to the chosen format.
    pub fn export_language_bundle(
        out_root: impl AsRef<Path>,
        lang: &str,
        bundle: &LanguageCatalogBundle<'_>,
        format: ExportFormat,
    ) -> Result<()> {
        let lang_dir = out_root.as_ref().join(lang);
        fs::create_dir_all(&lang_dir)?;

        // 1. Export human-readable YAML files (if format is All or Yaml)
        if matches!(format, ExportFormat::All | ExportFormat::Yaml) {
            write_yaml(lang_dir.join("items.yml"), bundle.items)?;
            write_yaml(lang_dir.join("jobs.yml"), bundle.jobs)?;
            write_yaml(lang_dir.join("skills.yml"), bundle.skills)?;
            write_yaml(lang_dir.join("units.yml"), bundle.units)?;
            write_yaml(lang_dir.join("flags.yml"), bundle.flags)?;

            if !bundle.support_chars.is_empty() {
                #[derive(Serialize)]
                struct LangSupports<'a> {
                    characters: &'a BTreeMap<String, String>,
                }
                write_yaml(
                    lang_dir.join("supports.yml"),
                    &LangSupports {
                        characters: bundle.support_chars,
                    },
                )?;
            }
        }

        // 2. Export zero-copy catalog.rkyv binary archive (if format is All or Rkyv)
        if matches!(format, ExportFormat::All | ExportFormat::Rkyv) {
            let mut units = Vec::with_capacity(bundle.units.len());
            for (hex, entity) in bundle.units {
                if let Ok(hash) = u32::from_str_radix(hex, 16) {
                    units.push(UnitDisplayInfo {
                        hash,
                        pid: entity.id_tag.clone().unwrap_or_default(),
                        name: entity.name.clone(),
                        kind: entity.kind.clone().unwrap_or_else(|| "char".to_string()),
                    });
                }
            }

            let mut jobs = Vec::with_capacity(bundle.jobs.len());
            for (hex, entity) in bundle.jobs {
                if let Ok(hash) = u32::from_str_radix(hex, 16) {
                    jobs.push(JobDisplayInfo {
                        hash,
                        jid: entity.id_tag.clone().unwrap_or_default(),
                        name: entity.name.clone(),
                        kind: entity.kind.clone().unwrap_or_else(|| "basic".to_string()),
                    });
                }
            }

            let mut items = Vec::with_capacity(bundle.items.len());
            for (hex, entity) in bundle.items {
                if let Ok(hash) = u32::from_str_radix(hex, 16) {
                    items.push(ItemDisplayInfo {
                        hash,
                        name: entity.name.clone(),
                        kind: classify_item_kind(&entity.name).to_string(),
                    });
                }
            }

            let mut skills = Vec::with_capacity(bundle.skills.len());
            for (hex, entity) in bundle.skills {
                if let Ok(hash) = u32::from_str_radix(hex, 16) {
                    skills.push(SkillDisplayInfo {
                        hash,
                        sid: entity.id_tag.clone().unwrap_or_default(),
                        name: entity.name.clone(),
                    });
                }
            }

            let mut flags = Vec::with_capacity(bundle.flags.len());
            for (hex, entity) in bundle.flags {
                if let Ok(hash) = u32::from_str_radix(hex, 16) {
                    let (name, label) = match &entity.id_tag {
                        Some(id) => (id.clone(), entity.name.clone()),
                        None => (entity.name.clone(), entity.name.clone()),
                    };
                    let category = classify_flag_category(&name).to_string();
                    flags.push(FlagDisplayInfo {
                        hash,
                        name,
                        label,
                        category,
                    });
                }
            }

            let mut support_chars = Vec::with_capacity(bundle.support_chars.len());
            for (k, v) in bundle.support_chars {
                support_chars.push((k.clone(), v.clone()));
            }

            let mut archive = LanguageCatalogArchive {
                lang: lang.to_string(),
                units,
                jobs,
                items,
                skills,
                flags,
                support_chars,
            };
            archive.sort_indices();

            let bytes = rkyv::to_bytes::<rkyv::rancor::Error>(&archive).map_err(|e| {
                fefw_core::SaveError::Corrupted(format!(
                    "rkyv serialization failed for {lang}: {e}"
                ))
            })?;

            let out_path = lang_dir.join("catalog.rkyv");
            fs::write(&out_path, bytes)?;
        }

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_export_language_bundle_dual() {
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

        // Test All format
        let res = DualCatalogExporter::export_language_bundle(
            &temp_dir,
            "en",
            &bundle,
            ExportFormat::All,
        );
        assert!(
            res.is_ok(),
            "Expected export_language_bundle to succeed: {:?}",
            res.err()
        );

        let en_dir = temp_dir.join("en");
        assert!(en_dir.join("items.yml").exists());
        assert!(en_dir.join("units.yml").exists());
        assert!(en_dir.join("catalog.rkyv").exists());

        // Clean up
        let _ = fs::remove_dir_all(&temp_dir);
    }
}
