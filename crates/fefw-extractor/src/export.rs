//! Multi-Language Catalog Exporter.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use fefw_assets::catalog::{
    FlagCategory, FlagDisplayInfo, ItemDisplayInfo, ItemKind, JobDisplayInfo,
    LanguageCatalogArchive, SkillDisplayInfo, UnitDisplayInfo,
};
use fefw_core::{Result, SaveError};
use tracing::{debug, info};

use crate::diagnostics::{ExtractionReport, is_safe_path_component, preview};

const STAGE: &str = "export";

#[derive(Debug, Clone)]
pub struct LocalizedEntity {
    pub name: String,
    pub id_tag: Option<String>,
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

/// Zero-copy binary catalog archive exporter.
pub struct CatalogExporter;

impl CatalogExporter {
    /// Export one language bundle as a zero-copy `catalog.rkyv` archive.
    pub fn export_language_bundle(
        out_root: impl AsRef<Path>,
        lang: &str,
        bundle: &LanguageCatalogBundle<'_>,
        report: &mut ExtractionReport,
    ) -> Result<()> {
        if !is_safe_path_component(lang) {
            report.fatal(
                STAGE,
                "unsafe_language_code",
                "aborting language export",
                format!("language={lang}"),
            );
            return Err(SaveError::Corrupted("unsafe language code".to_string()));
        }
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

        // The lexical language check is not enough: an existing linked directory or target
        // file must be rejected instead of being followed during export.
        let lang_meta = fs::symlink_metadata(&lang_dir).map_err(|error| {
            report.fatal(
                STAGE,
                "language_target_invalid",
                "aborting language export",
                format!(
                    "language={lang}, path={}, error={error}",
                    lang_dir.display()
                ),
            );
            fefw_core::SaveError::Io(error)
        })?;
        if !lang_meta.is_dir() {
            report.fatal(
                STAGE,
                "language_target_invalid",
                "aborting language export",
                format!(
                    "language={lang}, path={} is not a plain directory",
                    lang_dir.display()
                ),
            );
            return Err(fefw_core::SaveError::Corrupted(format!(
                "language target {lang} is not a plain directory"
            )));
        }
        let out_path = lang_dir.join("catalog.rkyv");
        if let Ok(meta) = fs::symlink_metadata(&out_path)
            && (meta.file_type().is_symlink() || !meta.is_file())
        {
            report.fatal(
                STAGE,
                "language_archive_target_invalid",
                "aborting language export",
                format!("language={lang}, path={}", out_path.display()),
            );
            return Err(fefw_core::SaveError::Corrupted(format!(
                "language archive target {lang} is not a plain file"
            )));
        }
        let tmp_path = lang_dir.join(format!(".catalog.rkyv.{}.tmp", std::process::id()));
        let write_result = (|| -> fefw_core::Result<()> {
            let mut file = fs::File::create(&tmp_path)?;
            use std::io::Write;
            file.write_all(&bytes)?;
            file.sync_all()?;
            drop(file);
            if fs::read(&tmp_path)?.as_slice() != bytes.as_slice() {
                return Err(fefw_core::SaveError::Corrupted(
                    "catalog archive read-back mismatch".to_string(),
                ));
            }
            fs::rename(&tmp_path, &out_path)?;
            Ok(())
        })();
        if let Err(error) = write_result {
            let _ = fs::remove_file(&tmp_path);
            report.fatal(
                STAGE,
                "rkyv_write_failed",
                "aborting language export",
                format!(
                    "language={lang}, path={}, error={error}",
                    out_path.display()
                ),
            );
            return Err(error);
        }
        debug!(
            language = lang,
            path = %out_path.display(),
            "wrote rkyv catalog archive"
        );

        info!(
            language = lang,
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

    fn unique_temp_dir(prefix: &str) -> std::path::PathBuf {
        std::env::temp_dir().join(format!(
            "{prefix}_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("system clock before UNIX epoch")
                .as_nanos()
        ))
    }

    #[test]
    fn test_export_language_bundle_writes_rkyv_archive() {
        let temp_dir = unique_temp_dir("fefw_export_test");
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
        let result = CatalogExporter::export_language_bundle(&temp_dir, "en", &bundle, &mut report);
        assert!(
            result.is_ok(),
            "Expected export_language_bundle to succeed: {:?}",
            result.err()
        );

        let en_dir = temp_dir.join("en");
        assert!(en_dir.join("catalog.rkyv").exists());
        assert!(!en_dir.join("items.yml").exists());
        assert!(!en_dir.join("units.yml").exists());

        let bytes = fs::read(en_dir.join("catalog.rkyv")).expect("read catalog.rkyv");
        let archived = rkyv::access::<
            fefw_assets::catalog::ArchivedLanguageCatalogArchive,
            rkyv::rancor::Error,
        >(&bytes)
        .expect("catalog.rkyv must be a valid language archive");
        assert_eq!(archived.units.len(), 1);
        assert_eq!(archived.items.len(), 1);

        let _ = fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn test_invalid_export_fields_are_diagnosed() {
        let temp_dir = unique_temp_dir("fefw_export_invalid");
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
        CatalogExporter::export_language_bundle(&temp_dir, "en", &bundle, &mut report)
            .expect("invalid hash should be recoverable");
        assert_eq!(report.count_for(STAGE, "invalid_hash"), 1);

        let _ = fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn test_unsafe_language_code_does_not_escape_output_root() {
        let temp_dir = unique_temp_dir("fefw_export_unsafe");
        let out_root = temp_dir.join("out");
        let empty = BTreeMap::<String, LocalizedEntity>::new();
        let empty_support_chars = BTreeMap::new();
        let bundle = LanguageCatalogBundle {
            items: &empty,
            jobs: &empty,
            skills: &empty,
            units: &empty,
            flags: &empty,
            support_chars: &empty_support_chars,
        };
        let mut report = ExtractionReport::default();
        let result =
            CatalogExporter::export_language_bundle(&out_root, "../escaped", &bundle, &mut report);
        assert!(result.is_err());
        assert_eq!(report.count_for(STAGE, "unsafe_language_code"), 1);
        assert!(!temp_dir.join("escaped").exists());
        assert!(!out_root.exists());

        let mut report = ExtractionReport::default();
        let result =
            CatalogExporter::export_language_bundle(&out_root, "common", &bundle, &mut report);
        assert!(result.is_err());
        assert_eq!(report.count_for(STAGE, "unsafe_language_code"), 1);
        assert!(!out_root.exists());

        let _ = fs::remove_dir_all(&temp_dir);
    }
}
