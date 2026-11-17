//! Multi-Language Catalog Exporter.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use clap::ValueEnum;
use fefw_assets::catalog::{
    COMMON_CATALOG_FORMAT_VERSION, CommonCatalogArchive, FlagCategory, FlagDisplayInfo,
    ItemDisplayInfo, ItemKind, JobDisplayInfo, LanguageCatalogArchive, SkillDisplayInfo,
    SupportPairArchiveEntry, UnitDisplayInfo,
};
use fefw_core::{Result, SaveError};
use serde::{Deserialize, Serialize};
use tracing::{debug, info};

use crate::diagnostics::{ExtractionReport, is_safe_path_component, preview};

const STAGE: &str = "export";

/// Tracked source file name for the language-free support topology.
const COMMON_TOPOLOGY_FILE: &str = "support_topology.yml";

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

/// Compiles the tracked language-free support topology into `common.rkyv`.
///
/// The source file (`support_topology.yml`) holds canonical identifiers only: support pairs with
/// their rank flag hashes, the 32-bit support point hashes, and the canonical support id to unit
/// PID hash mapping. Storing the mapping here, rather than in each language catalog, keeps the
/// archive language-free while letting the active language catalog name every bond participant.
pub fn compile_common_catalog(
    source_dir: impl AsRef<Path>,
    out_dir: impl AsRef<Path>,
    report: &mut ExtractionReport,
) -> Result<()> {
    let source_path = source_dir.as_ref().join(COMMON_TOPOLOGY_FILE);
    let text = fs::read_to_string(&source_path).map_err(|error| {
        report.fatal(
            STAGE,
            "common_source_unreadable",
            "aborting common catalog export",
            format!("path={}, error={error}", source_path.display()),
        );
        fefw_core::SaveError::Io(error)
    })?;
    let source: CommonTopologySource = serde_yaml::from_str(&text).map_err(|error| {
        report.fatal(
            STAGE,
            "common_source_invalid",
            "aborting common catalog export",
            format!("path={}, error={error}", source_path.display()),
        );
        fefw_core::SaveError::Corrupted(format!("invalid support topology source: {error}"))
    })?;

    let mut support_pairs = Vec::with_capacity(source.support_pairs.len());
    for entry in source.support_pairs {
        if entry.a.trim().is_empty() || entry.b.trim().is_empty() {
            report.failed(
                STAGE,
                "empty_support_pair",
                "skipping support pair",
                format!("a={}, b={}", preview(&entry.a), preview(&entry.b)),
            );
            continue;
        }
        let mut flags: Vec<(String, u32)> = entry.flags.into_iter().collect();
        flags.sort_by(|left, right| left.0.cmp(&right.0));
        support_pairs.push(SupportPairArchiveEntry {
            a: entry.a,
            b: entry.b,
            max: entry.max,
            flags,
        });
    }
    support_pairs.sort_by(|left, right| left.a.cmp(&right.a).then_with(|| left.b.cmp(&right.b)));

    let mut support_point_characters = Vec::with_capacity(source.support_point_characters.len());
    for entry in source.support_point_characters {
        support_point_characters.push((entry.hash, entry.a, entry.b));
    }

    let mut support_char_pids = Vec::with_capacity(source.support_characters.len());
    let mut unmapped_ids: BTreeMap<String, ()> = BTreeMap::new();
    for entry in source.support_characters {
        if entry.id.trim().is_empty() || entry.pid_hash == 0 {
            report.ignored(
                STAGE,
                "empty_support_character",
                "skipping support character mapping",
                format!("id={}", preview(&entry.id)),
            );
            continue;
        }
        // The archive stores only the hash. When the source also records the PID it was
        // derived from, verify it: a changed digit would otherwise name a different unit
        // with no diagnostic.
        if let Some(pid) = entry.pid.as_deref().filter(|pid| !pid.trim().is_empty()) {
            let derived = fefw_core::infra::hash::fnv1_64(pid.as_bytes()) as u32;
            if derived != entry.pid_hash {
                report.failed(
                    STAGE,
                    "pid_hash_mismatch",
                    "skipping support character mapping",
                    format!(
                        "id={}, pid={}, declared={:08X}, derived={:08X}",
                        preview(&entry.id),
                        preview(pid),
                        entry.pid_hash,
                        derived
                    ),
                );
                unmapped_ids.insert(entry.id, ());
                continue;
            }
        }
        if let Some((_, previous)) = support_char_pids
            .iter()
            .find(|(id, _): &&(String, u32)| *id == entry.id)
        {
            report.failed(
                STAGE,
                "duplicate_support_character",
                "keeping the first mapping",
                format!(
                    "id={}, first={previous:08X}, duplicate={:08X}",
                    preview(&entry.id),
                    entry.pid_hash
                ),
            );
            continue;
        }
        support_char_pids.push((entry.id, entry.pid_hash));
    }

    // Every bond participant must be nameable; a dropped mapping silently regresses that bond
    // to the canonical English identifier, which is the defect this mapping exists to prevent.
    for (id, _) in unmapped_ids {
        report.failed(
            STAGE,
            "unmapped_support_character",
            "bond participants of this id stay canonical",
            format!("id={}", preview(&id)),
        );
    }
    let mut participant_ids: BTreeMap<&str, ()> = BTreeMap::new();
    for pair in &support_pairs {
        participant_ids.insert(pair.a.as_str(), ());
        participant_ids.insert(pair.b.as_str(), ());
    }
    for (_, left, right) in &support_point_characters {
        participant_ids.insert(left.as_str(), ());
        participant_ids.insert(right.as_str(), ());
    }
    for id in participant_ids.keys() {
        if !support_char_pids.iter().any(|(mapped, _)| mapped == id) {
            report.failed(
                STAGE,
                "unmapped_support_character",
                "bond participants of this id stay canonical",
                format!("id={}", preview(id)),
            );
        }
    }

    let mapped = support_char_pids.len();
    let mut archive = CommonCatalogArchive {
        format_version: COMMON_CATALOG_FORMAT_VERSION,
        support_pairs,
        support_point_characters,
        support_char_pids,
    };
    archive.sort_indices();

    // An empty archive would replace the tracked topology with nothing and silently turn every
    // localized bond back into canonical ids, so it is refused rather than written.
    if archive.support_pairs.is_empty()
        || archive.support_point_characters.is_empty()
        || archive.support_char_pids.is_empty()
    {
        report.fatal(
            STAGE,
            "common_source_empty",
            "refusing to write an empty common catalog",
            format!(
                "path={}, pairs={}, points={}, mapped={}",
                source_path.display(),
                archive.support_pairs.len(),
                archive.support_point_characters.len(),
                mapped
            ),
        );
        return Err(fefw_core::SaveError::Corrupted(
            "support topology source produced an empty common catalog".to_string(),
        ));
    }

    let bytes = rkyv::to_bytes::<rkyv::rancor::Error>(&archive).map_err(|error| {
        report.fatal(
            STAGE,
            "common_serialization_failed",
            "aborting common catalog export",
            format!("error={error}"),
        );
        fefw_core::SaveError::Corrupted(format!("common catalog serialization failed: {error}"))
    })?;

    let out_dir = out_dir.as_ref();
    fs::create_dir_all(out_dir).map_err(|error| {
        report.fatal(
            STAGE,
            "create_common_dir_failed",
            "aborting common catalog export",
            format!("path={}, error={error}", out_dir.display()),
        );
        fefw_core::SaveError::Io(error)
    })?;
    let out_path = out_dir.join("common.rkyv");
    // `.tmp` + rename: an interrupted run must not leave a truncated archive that the resolver
    // then has to reject.
    let tmp_path = out_path.with_extension("rkyv.tmp");
    fs::write(&tmp_path, bytes).map_err(|error| {
        report.fatal(
            STAGE,
            "common_write_failed",
            "aborting common catalog export",
            format!("path={}, error={error}", tmp_path.display()),
        );
        let _ = fs::remove_file(&tmp_path);
        fefw_core::SaveError::Io(error)
    })?;
    fs::rename(&tmp_path, &out_path).map_err(|error| {
        report.fatal(
            STAGE,
            "common_write_failed",
            "aborting common catalog export",
            format!("path={}, error={error}", out_path.display()),
        );
        let _ = fs::remove_file(&tmp_path);
        fefw_core::SaveError::Io(error)
    })?;

    info!(
        path = %out_path.display(),
        pairs = archive.support_pairs.len(),
        points = archive.support_point_characters.len(),
        mapped_support_characters = mapped,
        "exported common support topology archive"
    );
    Ok(())
}

/// Root document of `support_topology.yml`.
///
/// Unknown keys are rejected: a typo in the tracked source must not silently compile into an
/// archive that drops topology, which would regress bond names to canonical English ids.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct CommonTopologySource {
    #[serde(default)]
    support_pairs: Vec<CommonTopologyPair>,
    #[serde(default)]
    support_point_characters: Vec<CommonTopologyPoint>,
    /// Canonical support id to unit PID hash; required for localized bond names.
    #[serde(default)]
    support_characters: Vec<CommonTopologyCharacter>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct CommonTopologyPair {
    a: String,
    b: String,
    max: String,
    #[serde(default)]
    flags: BTreeMap<String, u32>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct CommonTopologyPoint {
    hash: u32,
    a: String,
    b: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct CommonTopologyCharacter {
    id: String,
    pid_hash: u32,
    /// The unit PID the hash was derived from, kept so the hash is verifiable rather than
    /// trusted: a hand edit that breaks one digit would otherwise map a different unit.
    ///
    /// Optional because `fefw-extractor data export-topology` regenerates the source from a
    /// compiled `common.rkyv`, which stores only the hash. Hand-authored entries should keep
    /// it so the hash stays verifiable.
    #[serde(default)]
    pid: Option<String>,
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

    #[test]
    fn test_unsafe_language_code_does_not_escape_output_root() {
        let temp_dir = std::env::temp_dir().join(format!(
            "fefw_export_unsafe_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("system clock before UNIX epoch")
                .as_nanos()
        ));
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
        let result = DualCatalogExporter::export_language_bundle(
            &out_root,
            "../escaped",
            &bundle,
            ExportFormat::Yaml,
            &mut report,
        );
        assert!(result.is_err());
        assert_eq!(report.count_for(STAGE, "unsafe_language_code"), 1);
        assert!(!temp_dir.join("escaped").exists());
        assert!(!out_root.exists());

        let mut report = ExtractionReport::default();
        let result = DualCatalogExporter::export_language_bundle(
            &out_root,
            "common",
            &bundle,
            ExportFormat::Yaml,
            &mut report,
        );
        assert!(result.is_err());
        assert_eq!(report.count_for(STAGE, "unsafe_language_code"), 1);
        assert!(!out_root.exists());

        let _ = fs::remove_dir_all(&temp_dir);
    }
}
