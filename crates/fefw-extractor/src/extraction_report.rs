//! Persisted source inventory and coverage for one generated language archive.

use std::collections::BTreeMap;
use std::path::{Component, Path};

use fefw_assets::CatalogResolver;
use fefw_assets::catalog::{
    CatalogClassification, CatalogClassificationRef, CatalogEntityKind, CatalogTextContent,
    CatalogTextState, VersionedLanguageCatalogArchive,
};
use fefw_core::{Result, SaveError};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum InputKind {
    Table,
    Message,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub(crate) enum InputState {
    Present { byte_len: u64, sha256: String },
    Missing,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct InputSource {
    pub kind: InputKind,
    pub path: String,
    pub state: InputState,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct RoleCoverage {
    pub no_reference: usize,
    pub missing_resource: usize,
    pub missing_label: usize,
    pub resolved: usize,
    pub unresolved_controls: usize,
    pub empty_resolved: usize,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct ClassificationCoverage {
    pub unmapped: usize,
    pub mapped: BTreeMap<String, usize>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct MergeRecord {
    pub kind: CatalogEntityKind,
    pub id: String,
    pub previous_path: String,
    pub incoming_path: String,
    pub action: MergeAction,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum MergeAction {
    Coalesced,
    Replaced,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct GeneratorIdentity {
    pub version: String,
    pub revision: Option<String>,
    pub dirty: Option<bool>,
}

impl GeneratorIdentity {
    pub(crate) fn current() -> Self {
        Self {
            version: env!("CARGO_PKG_VERSION").to_owned(),
            revision: option_env!("FEFW_EXTRACTOR_REVISION").map(str::to_owned),
            dirty: option_env!("FEFW_EXTRACTOR_DIRTY").and_then(|value| value.parse().ok()),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct LanguageExtractionReport {
    pub format_version: u32,
    pub language: String,
    pub language_directory: String,
    pub profile_sha256: String,
    pub catalog_sha256: String,
    pub generator: GeneratorIdentity,
    pub inputs: Vec<InputSource>,
    pub entity_counts: BTreeMap<CatalogEntityKind, usize>,
    pub roles: BTreeMap<String, RoleCoverage>,
    pub classifications: ClassificationCoverage,
    pub merges: Vec<MergeRecord>,
}

impl LanguageExtractionReport {
    pub(crate) fn build(
        archive: &VersionedLanguageCatalogArchive,
        catalog_bytes: &[u8],
        language_directory: String,
        mut inputs: Vec<InputSource>,
        merges: Vec<MergeRecord>,
    ) -> Self {
        inputs.sort_by(|left, right| (left.kind, &left.path).cmp(&(right.kind, &right.path)));
        let mut output = Self {
            format_version: 1,
            language: archive.catalog.lang.clone(),
            language_directory,
            profile_sha256: archive.profile_sha256.clone(),
            catalog_sha256: crate::data::sha256_hex(catalog_bytes),
            generator: GeneratorIdentity::current(),
            inputs,
            entity_counts: BTreeMap::new(),
            roles: BTreeMap::new(),
            classifications: ClassificationCoverage::default(),
            merges,
        };
        for entity in &archive.entities {
            *output.entity_counts.entry(entity.kind).or_default() += 1;
            if entity.kind == CatalogEntityKind::Item {
                match &entity.classification {
                    CatalogClassification::Unmapped => output.classifications.unmapped += 1,
                    CatalogClassification::Mapped(category) => {
                        let category = category
                            .parse::<fefw_assets::ItemKind>()
                            .map_or_else(|_| category.clone(), |kind| kind.as_str().to_owned());
                        *output.classifications.mapped.entry(category).or_default() += 1;
                    }
                }
            }
            for text in &entity.texts {
                let coverage = output.roles.entry(text.role.clone()).or_default();
                match &text.content {
                    CatalogTextContent::NoReference => coverage.no_reference += 1,
                    CatalogTextContent::MissingResource(_) => coverage.missing_resource += 1,
                    CatalogTextContent::MissingLabel(_) => coverage.missing_label += 1,
                    CatalogTextContent::Resolved { message, .. } => {
                        coverage.resolved += 1;
                        coverage.unresolved_controls +=
                            usize::from(message.has_unresolved_controls());
                        coverage.empty_resolved += usize::from(message.plain_text().is_empty());
                    }
                }
            }
        }
        output
    }
}

pub(crate) fn filename(catalog_sha256: &str) -> String {
    format!("extraction-report-{catalog_sha256}.json")
}

fn invalid(detail: impl Into<String>) -> SaveError {
    SaveError::Corrupted(format!("invalid extraction report: {}", detail.into()))
}

fn relative_path(value: &str) -> bool {
    let path = Path::new(value);
    !value.is_empty()
        && !value.contains('\\')
        && value
            == path
                .components()
                .map(|part| part.as_os_str().to_string_lossy())
                .collect::<Vec<_>>()
                .join("/")
        && path
            .components()
            .all(|part| matches!(part, Component::Normal(_)))
}

fn digest(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

pub(crate) fn validate_installed(
    root: &Path,
    language: &str,
    resolver: &CatalogResolver,
) -> Result<()> {
    let directory = root.join(language);
    let archive =
        crate::extraction::read_bounded(&directory.join("catalog.rkyv"), 512 * 1024 * 1024)?;
    let checksum = crate::data::sha256_hex(&archive);
    let path = directory.join(filename(&checksum));
    let bytes = crate::extraction::read_bounded(&path, 64 * 1024 * 1024)?;
    let report: LanguageExtractionReport = serde_json::from_slice(&bytes)
        .map_err(|error| invalid(format!("{}: {error}", path.display())))?;
    if report.format_version != 1
        || report.language != language
        || report.catalog_sha256 != checksum
        || Some(report.profile_sha256.as_str()) != resolver.source_profile_sha256()
        || !relative_path(&report.language_directory)
        || report.generator.version.trim().is_empty()
    {
        return Err(invalid("header or profile does not match the catalog"));
    }
    let mut inputs = BTreeMap::new();
    for input in &report.inputs {
        if !relative_path(&input.path)
            || inputs
                .insert((input.kind, input.path.as_str()), &input.state)
                .is_some()
        {
            return Err(invalid("invalid or duplicate input source"));
        }
        if let InputState::Present { sha256, .. } = &input.state
            && !digest(sha256)
        {
            return Err(invalid("source digest is not a lowercase SHA-256"));
        }
    }
    let mut entities = BTreeMap::new();
    let mut roles = BTreeMap::<String, RoleCoverage>::new();
    let mut classifications = ClassificationCoverage::default();
    for (kind, hash) in resolver.entity_keys() {
        *entities.entry(kind).or_default() += 1;
        for source in resolver.entity_sources(kind, hash) {
            match inputs.get(&(InputKind::Table, source.path)) {
                Some(InputState::Present { byte_len, sha256 })
                    if *byte_len == source.byte_len && sha256 == source.sha256 => {}
                _ => {
                    return Err(invalid(format!(
                        "table input {} does not match entity provenance",
                        source.path
                    )));
                }
            }
        }
        if kind == CatalogEntityKind::Item {
            match resolver.item_classification(hash) {
                Some(CatalogClassificationRef::Unmapped) => classifications.unmapped += 1,
                Some(CatalogClassificationRef::Mapped(kind)) => {
                    *classifications
                        .mapped
                        .entry(kind.as_str().to_owned())
                        .or_default() += 1
                }
                None => return Err(invalid("missing item classification")),
            }
        }
        for text in resolver.entity_texts(kind, hash) {
            let coverage = roles.entry(text.role().to_owned()).or_default();
            if let Some(resource) = text.source_path() {
                let path = format!("{}/{resource}", report.language_directory);
                match (
                    text.state(),
                    inputs.get(&(InputKind::Message, path.as_str())),
                ) {
                    (CatalogTextState::MissingResource, Some(InputState::Missing)) => {}
                    (
                        CatalogTextState::MissingLabel | CatalogTextState::Resolved,
                        Some(InputState::Present { .. }),
                    ) => {}
                    _ => {
                        return Err(invalid(format!(
                            "message source {path} does not match its text state"
                        )));
                    }
                }
            }
            match text.state() {
                CatalogTextState::NoReference => coverage.no_reference += 1,
                CatalogTextState::MissingResource => coverage.missing_resource += 1,
                CatalogTextState::MissingLabel => coverage.missing_label += 1,
                CatalogTextState::Resolved => {
                    coverage.resolved += 1;
                    coverage.unresolved_controls += usize::from(text.has_unresolved_controls());
                    coverage.empty_resolved +=
                        usize::from(text.plain_text().is_none_or(|value| value.is_empty()));
                }
            }
        }
    }
    if report.entity_counts != entities
        || report.roles != roles
        || report.classifications != classifications
    {
        return Err(invalid("coverage does not match the language archive"));
    }
    Ok(())
}
