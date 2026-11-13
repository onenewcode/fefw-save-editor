//! Multi-Language Catalog Exporter.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use clap::ValueEnum;
use fefw_assets::catalog::{
    FlagCategory, FlagDisplayInfo, ItemDisplayInfo, ItemKind, JobDisplayInfo,
    LanguageCatalogArchive, SkillDisplayInfo, UnitDisplayInfo,
};
use fefw_core::Result;
use serde::{Deserialize, Serialize};
use tracing::{debug, info};

use crate::diagnostics::{ExtractionReport, preview};

const STAGE: &str = "export";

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

fn write_yaml<T: Serialize>(
    path: impl AsRef<Path>,
    data: &T,
    lang: &str,
    report: &mut ExtractionReport,
) -> Result<()> {
    let path = path.as_ref();
    let yaml = serde_yaml::to_string(data).map_err(|error| {
        report.fatal(
            STAGE,
            "yaml_serialization_failed",
            "aborting language export",
            format!("language={lang}, path={}, error={error}", path.display()),
        );
        fefw_core::SaveError::Corrupted(format!("YAML export error: {error}"))
    })?;
    fs::write(path, yaml).map_err(|error| {
        report.fatal(
            STAGE,
            "yaml_write_failed",
            "aborting language export",
            format!("language={lang}, path={}, error={error}", path.display()),
        );
        fefw_core::SaveError::Io(error)
    })?;
    debug!(
        language = lang,
        path = %path.display(),
        "wrote YAML inspection catalog"
    );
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
        report: &mut ExtractionReport,
    ) -> Result<()> {
        let lang_dir = out_root.as_ref().join(lang);
        fs::create_dir_all(&lang_dir).map_err(|error| {
            report.fatal(
                STAGE,
                "create_language_dir_failed",
                "aborting language export",
                format!(
                    "language={lang}, path={}, error={error}",
                    lang_dir.display()
                ),
            );
            fefw_core::SaveError::Io(error)
        })?;

        let writes_yaml = matches!(format, ExportFormat::All | ExportFormat::Yaml);
        let writes_rkyv = matches!(format, ExportFormat::All | ExportFormat::Rkyv);
        if !writes_yaml {
            report.ignored_verbose(
                STAGE,
                "yaml_output_disabled",
                "no inspection YAML files written",
                format!("language={lang}, format={format:?}"),
            );
        }
        if !writes_rkyv {
            report.ignored_verbose(
                STAGE,
                "rkyv_output_disabled",
                "no catalog.rkyv archive written",
                format!("language={lang}, format={format:?}"),
            );
        }

        if writes_yaml {
            write_yaml(lang_dir.join("items.yml"), bundle.items, lang, report)?;
            write_yaml(lang_dir.join("jobs.yml"), bundle.jobs, lang, report)?;
            write_yaml(lang_dir.join("skills.yml"), bundle.skills, lang, report)?;
            write_yaml(lang_dir.join("units.yml"), bundle.units, lang, report)?;
            write_yaml(lang_dir.join("flags.yml"), bundle.flags, lang, report)?;

            if bundle.support_chars.is_empty() {
                report.ignored(
                    STAGE,
                    "empty_support_chars",
                    "supports.yml not written",
                    format!("language={lang}"),
                );
            } else {
                #[derive(Serialize)]
                struct LangSupports<'a> {
                    characters: &'a BTreeMap<String, String>,
                }
                write_yaml(
                    lang_dir.join("supports.yml"),
                    &LangSupports {
                        characters: bundle.support_chars,
                    },
                    lang,
                    report,
                )?;
            }
        }

        if writes_rkyv {
            let mut units = Vec::with_capacity(bundle.units.len());
            for (hex, entity) in bundle.units {
                let Some(hash) = parse_hash(hex, "units", lang, report) else {
                    continue;
                };
                units.push(UnitDisplayInfo {
                    hash,
                    pid: required_id_tag(entity, hex, "units", lang, report),
                    name: entity.name.clone(),
                    kind: optional_kind(entity, hex, "units", "char", lang, report),
                });
            }

            let mut jobs = Vec::with_capacity(bundle.jobs.len());
            for (hex, entity) in bundle.jobs {
                let Some(hash) = parse_hash(hex, "jobs", lang, report) else {
                    continue;
                };
                jobs.push(JobDisplayInfo {
                    hash,
                    jid: required_id_tag(entity, hex, "jobs", lang, report),
                    name: entity.name.clone(),
                    kind: optional_kind(entity, hex, "jobs", "basic", lang, report),
                });
            }

            let mut items = Vec::with_capacity(bundle.items.len());
            for (hex, entity) in bundle.items {
                let Some(hash) = parse_hash(hex, "items", lang, report) else {
                    continue;
                };
                let kind = entity
                    .kind
                    .clone()
                    .unwrap_or_else(|| ItemKind::Other.as_str().to_string());
                items.push(ItemDisplayInfo {
                    hash,
                    name: entity.name.clone(),
                    kind,
                });
            }

            let mut skills = Vec::with_capacity(bundle.skills.len());
            for (hex, entity) in bundle.skills {
                let Some(hash) = parse_hash(hex, "skills", lang, report) else {
                    continue;
                };
                skills.push(SkillDisplayInfo {
                    hash,
                    sid: required_id_tag(entity, hex, "skills", lang, report),
                    name: entity.name.clone(),
                });
            }

            let mut flags = Vec::with_capacity(bundle.flags.len());
            for (hex, entity) in bundle.flags {
                let Some(hash) = parse_hash(hex, "flags", lang, report) else {
                    continue;
                };
                let (name, label) = match &entity.id_tag {
                    Some(id) => (id.clone(), entity.name.clone()),
                    None => {
                        report.fallback(
                            STAGE,
                            "missing_id_tag",
                            "using the display name as the flag identifier",
                            format!("language={lang}, table=flags, hash={hex}"),
                        );
                        (entity.name.clone(), entity.name.clone())
                    }
                };
                let category = FlagCategory::General.as_str().to_string();
                flags.push(FlagDisplayInfo {
                    hash,
                    name,
                    label,
                    category,
                });
            }

            let mut support_chars = Vec::with_capacity(bundle.support_chars.len());
            for (key, value) in bundle.support_chars {
                if key.is_empty() || value.is_empty() {
                    report.ignored(
                        STAGE,
                        "empty_support_char",
                        "skipping support character entry",
                        format!(
                            "language={lang}, id={}, name={}",
                            preview(key),
                            preview(value)
                        ),
                    );
                    continue;
                }
                support_chars.push((key.clone(), value.clone()));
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

            let bytes = rkyv::to_bytes::<rkyv::rancor::Error>(&archive).map_err(|error| {
                report.fatal(
                    STAGE,
                    "rkyv_serialization_failed",
                    "aborting language export",
                    format!("language={lang}, error={error}"),
                );
                fefw_core::SaveError::Corrupted(format!(
                    "rkyv serialization failed for {lang}: {error}"
                ))
            })?;

            let out_path = lang_dir.join("catalog.rkyv");
            fs::write(&out_path, bytes).map_err(|error| {
                report.fatal(
                    STAGE,
                    "rkyv_write_failed",
                    "aborting language export",
                    format!(
                        "language={lang}, path={}, error={error}",
                        out_path.display()
                    ),
                );
                fefw_core::SaveError::Io(error)
            })?;
            debug!(
                language = lang,
                path = %out_path.display(),
                "wrote rkyv catalog archive"
            );
        }

        info!(
            language = lang,
            format = ?format,
            units = bundle.units.len(),
            jobs = bundle.jobs.len(),
            items = bundle.items.len(),
            skills = bundle.skills.len(),
            flags = bundle.flags.len(),
            support_chars = bundle.support_chars.len(),
            "exported language catalog"
        );
        Ok(())
    }
}

fn parse_hash(hex: &str, table: &str, lang: &str, report: &mut ExtractionReport) -> Option<u32> {
    match u32::from_str_radix(hex, 16) {
        Ok(hash) => Some(hash),
        Err(error) => {
            report.failed(
                STAGE,
                "invalid_hash",
                "skipping catalog entry",
                format!(
                    "language={lang}, table={table}, hash={}, error={error}",
                    preview(hex)
                ),
            );
            None
        }
    }
}

fn required_id_tag(
    entity: &LocalizedEntity,
    hash: &str,
    table: &str,
    lang: &str,
    report: &mut ExtractionReport,
) -> String {
    match &entity.id_tag {
        Some(id) => id.clone(),
        None => {
            report.fallback(
                STAGE,
                "missing_id_tag",
                "storing an empty identifier",
                format!(
                    "language={lang}, table={table}, hash={hash}, name={}",
                    preview(&entity.name)
                ),
            );
            String::new()
        }
    }
}

fn optional_kind(
    entity: &LocalizedEntity,
    hash: &str,
    table: &str,
    default_kind: &str,
    lang: &str,
    report: &mut ExtractionReport,
) -> String {
    match &entity.kind {
        Some(kind) => kind.clone(),
        None => {
            report.fallback(
                STAGE,
                "missing_kind",
                "using the default catalog kind",
                format!("language={lang}, table={table}, hash={hash}, default={default_kind}"),
            );
            default_kind.to_string()
        }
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

        let mut report = ExtractionReport::default();
        let result = DualCatalogExporter::export_language_bundle(
            &temp_dir,
            "en",
            &bundle,
            ExportFormat::All,
            &mut report,
        );
        assert!(
            result.is_ok(),
            "Expected export_language_bundle to succeed: {:?}",
            result.err()
        );

        let en_dir = temp_dir.join("en");
        assert!(en_dir.join("items.yml").exists());
        assert!(en_dir.join("units.yml").exists());
        assert!(en_dir.join("catalog.rkyv").exists());
        assert_eq!(report.count_for(STAGE, "empty_support_chars"), 0);

        let _ = fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn test_invalid_export_fields_are_diagnosed() {
        let temp_dir = std::env::temp_dir().join(format!(
            "fefw_export_invalid_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("system clock before UNIX epoch")
                .as_nanos()
        ));
        let mut items = BTreeMap::new();
        items.insert(
            "not-hex".to_string(),
            LocalizedEntity {
                name: "Broken".to_string(),
                id_tag: None,
                kind: None,
            },
        );
        let empty = BTreeMap::<String, LocalizedEntity>::new();
        let empty_support_chars = BTreeMap::new();
        let bundle = LanguageCatalogBundle {
            items: &items,
            jobs: &empty,
            skills: &empty,
            units: &empty,
            flags: &empty,
            support_chars: &empty_support_chars,
        };
        let mut report = ExtractionReport::default();
        DualCatalogExporter::export_language_bundle(
            &temp_dir,
            "en",
            &bundle,
            ExportFormat::Rkyv,
            &mut report,
        )
        .expect("invalid hash should be recoverable");
        assert_eq!(report.count_for(STAGE, "invalid_hash"), 1);
        assert_eq!(report.count_for(STAGE, "empty_support_chars"), 0);

        let _ = fs::remove_dir_all(&temp_dir);
    }
}
