//! Record-driven extraction using source-pinned disk layouts and explicit message references.

use std::collections::{BTreeMap, BTreeSet};
use std::fs::File;
use std::io::Read;
use std::path::{Component, Path, PathBuf};

use fefw_assets::ItemKind;
use fefw_assets::catalog::{
    CatalogClassification, CatalogControlKind, CatalogEntity, CatalogEntityKind,
    CatalogEntitySource, CatalogMessage, CatalogMessageReference, CatalogMessageToken, CatalogText,
    CatalogTextContent, CatalogTextEncoding, FlagDisplayInfo, ItemDisplayInfo, JobDisplayInfo,
    LanguageCatalogArchive, SkillDisplayInfo, UnitDisplayInfo, VersionedLanguageCatalogArchive,
};
use fefw_core::infra::hash::id_hash;
use fefw_core::{Result, SaveError};
use serde::Deserialize;

use crate::diagnostics::ExtractionReport;
use crate::extraction_report::{InputKind, InputSource, InputState, MergeAction, MergeRecord};
use crate::game_data::{self, GameDataLayout, GameDataRow, GameDataValue};
use crate::msbt::{MsbtControlKind, MsbtEncoding, MsbtFile, MsbtReport, MsbtToken};

const MAX_PROFILE_BYTES: u64 = 4 * 1024 * 1024;
const MAX_TABLE_BYTES: u64 = 64 * 1024 * 1024;
const MAX_TOTAL_TABLE_BYTES: u64 = 256 * 1024 * 1024;
const MAX_LOCALIZED_BYTES: usize = 256 * 1024 * 1024;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ExtractionProfile {
    pub format_version: u32,
    #[serde(default)]
    pub language_directories: BTreeMap<String, String>,
    pub tables: Vec<TableProfile>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct TableProfile {
    pub path: String,
    pub sha256: String,
    pub kind: CatalogEntityKind,
    pub layout: GameDataLayout,
    #[serde(default)]
    pub texts: Vec<TextField>,
    pub raw_kind_field: Option<String>,
    pub raw_usage_field: Option<String>,
    #[serde(default)]
    pub item_categories: Vec<ItemCategoryRule>,
    #[serde(default)]
    pub merge: MergeMode,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct TextField {
    pub field: String,
    pub role: String,
    pub message_file: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ItemCategoryRule {
    pub raw_kind: u8,
    pub raw_usage: Option<u8>,
    pub category: String,
}

#[derive(Debug, Default, Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum MergeMode {
    #[default]
    Unique,
    Replace,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct TextReference {
    role: String,
    file: String,
    label: Option<String>,
}

#[derive(Debug, Clone)]
pub(crate) struct Definition {
    entity: CatalogEntity,
    category: String,
    references: Vec<TextReference>,
    fields: BTreeMap<String, GameDataValue>,
}

pub(crate) struct Definitions {
    pub entities: Vec<Definition>,
    pub inputs: Vec<InputSource>,
    pub merges: Vec<MergeRecord>,
}

pub(crate) struct LocalizedCatalog {
    pub archive: VersionedLanguageCatalogArchive,
    pub inputs: Vec<InputSource>,
}

fn invalid(message: impl Into<String>) -> SaveError {
    SaveError::Corrupted(message.into())
}

pub(crate) fn read_bounded(path: &Path, limit: u64) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    File::open(path)?.take(limit + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > limit {
        return Err(invalid(format!("{} exceeds {limit} bytes", path.display())));
    }
    Ok(bytes)
}

fn relative_path(value: &str) -> Result<&Path> {
    let path = Path::new(value);
    let canonical = path
        .components()
        .map(|part| part.as_os_str().to_string_lossy())
        .collect::<Vec<_>>()
        .join("/");
    if value.is_empty()
        || value.contains('\\')
        || value != canonical
        || path
            .components()
            .any(|part| !matches!(part, Component::Normal(_)))
    {
        return Err(invalid(format!(
            "expected a canonical relative path with single '/' separators and no '.' components: {value:?}"
        )));
    }
    Ok(path)
}

pub(crate) fn load_profile(path: &Path) -> Result<(ExtractionProfile, String)> {
    let bytes = read_bounded(path, MAX_PROFILE_BYTES)?;
    let profile: ExtractionProfile = serde_json::from_slice(&bytes)
        .map_err(|error| invalid(format!("extraction profile {}: {error}", path.display())))?;
    if profile.format_version != 1 || profile.tables.is_empty() || profile.tables.len() > 256 {
        return Err(invalid(
            "extraction profile requires version 1 and 1..=256 tables",
        ));
    }
    for (language, directory) in &profile.language_directories {
        if !crate::diagnostics::is_safe_path_component(language)
            || !crate::diagnostics::is_safe_path_component(directory)
        {
            return Err(invalid(
                "language_directories requires safe language/directory components",
            ));
        }
    }
    let mut table_sources = BTreeMap::new();
    for table in &profile.tables {
        relative_path(&table.path)?;
        if let Some(previous) = table_sources.insert(&table.path, &table.sha256)
            && previous != &table.sha256
        {
            return Err(invalid(format!(
                "profile specifies different fingerprints for {}",
                table.path
            )));
        }
        if table.sha256.len() != 64
            || !table
                .sha256
                .bytes()
                .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
        {
            return Err(invalid(format!(
                "{} requires a lowercase SHA-256",
                table.path
            )));
        }
        let mut roles = BTreeSet::new();
        if table.texts.len() > 64 {
            return Err(invalid("a table profile exceeds 64 text roles"));
        }
        for text in &table.texts {
            relative_path(&text.message_file)?;
            if text.field.is_empty() || text.role.is_empty() || !roles.insert(&text.role) {
                return Err(invalid(format!(
                    "{} has empty or repeated text roles",
                    table.path
                )));
            }
        }
        if table.kind != CatalogEntityKind::Item && !table.item_categories.is_empty() {
            return Err(invalid("item category rules require an item table"));
        }
        for rule in &table.item_categories {
            rule.category
                .parse::<ItemKind>()
                .map_err(|error| invalid(error.to_string()))?;
        }
    }
    Ok((profile, crate::data::sha256_hex(&bytes)))
}

pub(crate) fn load_definitions(
    rom_root: &Path,
    profile: &ExtractionProfile,
    report: &mut ExtractionReport,
) -> Result<Definitions> {
    let mut definitions: BTreeMap<(CatalogEntityKind, u32), Definition> = BTreeMap::new();
    let mut inputs = BTreeMap::new();
    let mut merges = Vec::new();
    let mut remaining_bytes = MAX_TOTAL_TABLE_BYTES;
    let mut remaining_decoded = MAX_LOCALIZED_BYTES;
    for table in &profile.tables {
        let path = rom_root.join(relative_path(&table.path)?);
        let bytes = read_bounded(&path, MAX_TABLE_BYTES)?;
        remaining_bytes = remaining_bytes
            .checked_sub(bytes.len() as u64)
            .ok_or_else(|| invalid("combined GameData input exceeds 256 MiB"))?;
        let digest = crate::data::sha256_hex(&bytes);
        if digest != table.sha256 {
            return Err(invalid(format!(
                "source fingerprint mismatch for {}: expected {}, got {digest}",
                table.path, table.sha256
            )));
        }
        inputs
            .entry(table.path.clone())
            .or_insert_with(|| InputSource {
                kind: InputKind::Table,
                path: table.path.clone(),
                state: InputState::Present {
                    byte_len: bytes.len() as u64,
                    sha256: digest,
                },
            });
        let decoded = game_data::parse(&bytes, &table.layout)
            .map_err(|error| invalid(format!("{}: {error}", table.path)))?;
        for row in decoded.rows {
            for value in row.fields.values() {
                let size = match value {
                    GameDataValue::Text(Some(value)) => value.len(),
                    GameDataValue::Opaque(value) => value.len(),
                    GameDataValue::Text(None) | GameDataValue::Unsigned(_) => 0,
                };
                remaining_decoded = remaining_decoded
                    .checked_sub(size)
                    .ok_or_else(|| invalid("combined decoded GameData exceeds 256 MiB"))?;
            }
            let definition = definition_from_row(table, row, bytes.len() as u64)?;
            let key = (table.kind, definition.entity.hash);
            if let Some(previous) = definitions.get_mut(&key) {
                if previous.entity.id != definition.entity.id {
                    return Err(invalid(format!(
                        "hash collision in {:?}: {} and {} at 0x{:08X}",
                        table.kind, previous.entity.id, definition.entity.id, key.1
                    )));
                }
                let equal = previous.category == definition.category
                    && previous.entity.classification == definition.entity.classification
                    && previous.references == definition.references
                    && previous.fields == definition.fields
                    && previous.entity.raw_kind == definition.entity.raw_kind
                    && previous.entity.raw_usage == definition.entity.raw_usage;
                if equal {
                    let previous_path = previous.entity.sources[0].path.clone();
                    for source in &definition.entity.sources {
                        if !previous.entity.sources.contains(source) {
                            previous.entity.sources.push(source.clone());
                        }
                    }
                    merges.push(MergeRecord {
                        kind: table.kind,
                        id: definition.entity.id.clone(),
                        previous_path,
                        incoming_path: table.path.clone(),
                        action: MergeAction::Coalesced,
                    });
                    report.ignored(
                        "catalog",
                        "repeated_definition",
                        "retaining one entity identity",
                        format!("id={}, source={}", definition.entity.id, table.path),
                    );
                    continue;
                }
                if matches!(table.merge, MergeMode::Unique) {
                    return Err(invalid(format!(
                        "conflicting definition {} in {} and {}; an explicit replace profile is required",
                        definition.entity.id, previous.entity.sources[0].path, table.path
                    )));
                }
                merges.push(MergeRecord {
                    kind: table.kind,
                    id: definition.entity.id.clone(),
                    previous_path: previous.entity.sources[0].path.clone(),
                    incoming_path: table.path.clone(),
                    action: MergeAction::Replaced,
                });
            }
            definitions.insert(key, definition);
        }
    }
    if definitions.is_empty() {
        return Err(invalid("profile decoded no entity records"));
    }
    Ok(Definitions {
        entities: definitions.into_values().collect(),
        inputs: inputs.into_values().collect(),
        merges,
    })
}

fn numeric_field(row: &GameDataRow, field: Option<&str>) -> Result<Option<u8>> {
    match field {
        None => Ok(None),
        Some(field) => match row.fields.get(field) {
            Some(GameDataValue::Unsigned(value)) => Ok(Some(*value)),
            _ => Err(invalid(format!(
                "{}: field {field:?} is not a decoded u8/b8",
                row.id
            ))),
        },
    }
}

fn definition_from_row(
    table: &TableProfile,
    row: GameDataRow,
    byte_len: u64,
) -> Result<Definition> {
    let namespace = match table.kind {
        CatalogEntityKind::Item => Some("IID_"),
        CatalogEntityKind::Skill => Some("SID_"),
        CatalogEntityKind::Unit => Some("PID_"),
        CatalogEntityKind::Job => Some("JID_"),
        CatalogEntityKind::Flag => None,
    };
    if namespace.is_some_and(|prefix| !row.id.starts_with(prefix) || row.id.len() == prefix.len())
        || [
            "MIID_", "MSID_", "MPID_", "MJID_", "IID_H_", "SID_H_", "PID_H_", "JID_H_",
        ]
        .iter()
        .any(|prefix| row.id.starts_with(prefix))
    {
        return Err(invalid(format!(
            "{}: {:?} row key {:?} is not a native entity identity",
            table.path, table.kind, row.id
        )));
    }
    let raw_kind = numeric_field(&row, table.raw_kind_field.as_deref())?;
    let raw_usage = numeric_field(&row, table.raw_usage_field.as_deref())?;
    let mut category = ItemKind::Other.as_str().to_owned();
    let mut matched = false;
    for rule in &table.item_categories {
        if raw_kind == Some(rule.raw_kind)
            && rule.raw_usage.is_none_or(|usage| raw_usage == Some(usage))
        {
            if matched {
                return Err(invalid(format!(
                    "{} matches ambiguous item category rules",
                    row.id
                )));
            }
            category = rule
                .category
                .parse::<ItemKind>()
                .map_err(|error| invalid(error.to_string()))?
                .as_str()
                .to_owned();
            matched = true;
        }
    }
    let mut references = Vec::new();
    for binding in &table.texts {
        match row.fields.get(&binding.field) {
            Some(GameDataValue::Text(label)) => {
                references.push(TextReference {
                    role: binding.role.clone(),
                    file: binding.message_file.clone(),
                    label: label.clone().filter(|value| !value.is_empty()),
                });
            }
            _ => {
                return Err(invalid(format!(
                    "{}: text field {:?} is not a decoded string reference",
                    row.id, binding.field
                )));
            }
        }
    }
    Ok(Definition {
        entity: CatalogEntity {
            kind: table.kind,
            hash: id_hash(&row.id),
            id: row.id,
            sources: vec![CatalogEntitySource {
                path: table.path.clone(),
                sha256: table.sha256.clone(),
                byte_len,
                row_offset: row.source_offset as u64,
            }],
            raw_kind,
            raw_usage,
            classification: if matched {
                CatalogClassification::Mapped(category.clone())
            } else {
                CatalogClassification::Unmapped
            },
            texts: Vec::new(),
        },
        category,
        references,
        fields: row.fields,
    })
}

pub(crate) fn localize(
    definitions: &Definitions,
    language: &str,
    language_dir: &Path,
    rom_root: &Path,
    profile_sha256: &str,
    report: &mut ExtractionReport,
) -> Result<LocalizedCatalog> {
    let paths: BTreeSet<&str> = definitions
        .entities
        .iter()
        .flat_map(|definition| {
            definition
                .references
                .iter()
                .filter(|reference| reference.label.is_some())
                .map(|reference| reference.file.as_str())
        })
        .collect();
    let mut messages = BTreeMap::new();
    let mut inputs = definitions.inputs.clone();
    let mut remaining_messages = MAX_LOCALIZED_BYTES;
    for relative in paths {
        let path = language_dir.join(relative_path(relative)?);
        let resource_path = path
            .strip_prefix(rom_root)
            .map_err(|_| invalid("message resource escaped the RomFS root"))?
            .components()
            .map(|part| part.as_os_str().to_string_lossy())
            .collect::<Vec<_>>()
            .join("/");
        if !path.try_exists()? {
            inputs.push(InputSource {
                kind: InputKind::Message,
                path: resource_path,
                state: InputState::Missing,
            });
            report.fallback(
                "catalog",
                "missing_message_resource",
                "retaining identities without this language's text",
                format!("language={language}, path={}", path.display()),
            );
            continue;
        }
        let mut diagnostics = MsbtReport::default();
        let result = MsbtFile::open(&path, &mut diagnostics);
        diagnostics.copy_to(report);
        let file = result?;
        inputs.push(InputSource {
            kind: InputKind::Message,
            path: resource_path,
            state: InputState::Present {
                byte_len: file.source_byte_len,
                sha256: file.source_sha256.clone(),
            },
        });
        for record in file.records.values() {
            remaining_messages = remaining_messages
                .checked_sub(record.raw.len())
                .ok_or_else(|| invalid("localized message sources exceed 256 MiB"))?;
        }
        messages.insert(relative, file);
    }
    let mut output = VersionedLanguageCatalogArchive {
        catalog: LanguageCatalogArchive {
            lang: language.to_owned(),
            units: Vec::new(),
            jobs: Vec::new(),
            items: Vec::new(),
            skills: Vec::new(),
            flags: Vec::new(),
            support_chars: Vec::new(),
        },
        profile_sha256: profile_sha256.to_owned(),
        entities: Vec::with_capacity(definitions.entities.len()),
    };
    let mut remaining_text = MAX_LOCALIZED_BYTES;
    for definition in &definitions.entities {
        let mut entity = definition.entity.clone();
        for reference in &definition.references {
            let Some(label) = &reference.label else {
                entity.texts.push(CatalogText {
                    role: reference.role.clone(),
                    content: CatalogTextContent::NoReference,
                });
                continue;
            };
            let message_reference = CatalogMessageReference {
                source_path: reference.file.clone(),
                label: label.clone(),
            };
            let Some(file) = messages.get(reference.file.as_str()) else {
                entity.texts.push(CatalogText {
                    role: reference.role.clone(),
                    content: CatalogTextContent::MissingResource(message_reference),
                });
                continue;
            };
            let Some(record) = file.records.get(label) else {
                report.fallback(
                    "catalog",
                    "missing_message_label",
                    "leaving the referenced text unavailable",
                    format!(
                        "language={language}, id={}, file={}, label={}",
                        entity.id, reference.file, label
                    ),
                );
                entity.texts.push(CatalogText {
                    role: reference.role.clone(),
                    content: CatalogTextContent::MissingLabel(message_reference),
                });
                continue;
            };
            let text = file
                .messages
                .get(label)
                .ok_or_else(|| invalid("MSBT text and raw-record indices disagree"))?;
            remaining_text = remaining_text
                .checked_sub(record.raw.len())
                .and_then(|remaining| remaining.checked_sub(text.len()))
                .ok_or_else(|| invalid("expanded entity texts exceed 256 MiB"))?;
            entity.texts.push(CatalogText {
                role: reference.role.clone(),
                content: CatalogTextContent::Resolved {
                    reference: message_reference,
                    message: CatalogMessage {
                        encoding: match record.encoding {
                            MsbtEncoding::Utf8 => CatalogTextEncoding::Utf8,
                            MsbtEncoding::Utf16Le => CatalogTextEncoding::Utf16Le,
                            MsbtEncoding::Utf16Be => CatalogTextEncoding::Utf16Be,
                        },
                        raw: record.raw.clone(),
                        tokens: record
                            .tokens
                            .iter()
                            .map(|token| match token {
                                MsbtToken::Text(value) => CatalogMessageToken::Text(value.clone()),
                                MsbtToken::Control(control) => CatalogMessageToken::Control {
                                    kind: match control.kind {
                                        MsbtControlKind::Start => CatalogControlKind::Start,
                                        MsbtControlKind::End => CatalogControlKind::End,
                                    },
                                    group: control.group,
                                    tag: control.tag,
                                    payload: control.payload.clone(),
                                },
                            })
                            .collect(),
                    },
                },
            });
        }
        for role in ["name", "description"] {
            if !entity.texts.iter().any(|text| text.role == role) {
                entity.texts.push(CatalogText {
                    role: role.to_owned(),
                    content: CatalogTextContent::NoReference,
                });
            }
        }
        let name_arg = entity
            .texts
            .iter()
            .find(|text| text.role == "name_arg")
            .and_then(|text| match &text.content {
                CatalogTextContent::Resolved { message, .. } => Some(message.plain_text()),
                _ => None,
            });
        let name = entity
            .texts
            .iter()
            .find(|text| text.role == "name")
            .and_then(|text| match &text.content {
                CatalogTextContent::Resolved { message, .. } => Some(match &name_arg {
                    Some(arg) => message.render_with_arg(arg),
                    None => message.plain_text(),
                }),
                _ => None,
            })
            .filter(|value| !value.is_empty())
            .unwrap_or_else(|| entity.id.clone());
        match entity.kind {
            CatalogEntityKind::Item => output.catalog.items.push(ItemDisplayInfo {
                hash: entity.hash,
                name,
                kind: definition.category.clone(),
            }),
            CatalogEntityKind::Skill => output.catalog.skills.push(SkillDisplayInfo {
                hash: entity.hash,
                sid: entity.id.clone(),
                name,
            }),
            CatalogEntityKind::Unit => output.catalog.units.push(UnitDisplayInfo {
                hash: entity.hash,
                pid: entity.id.clone(),
                name,
                kind: "unknown".to_owned(),
            }),
            CatalogEntityKind::Job => output.catalog.jobs.push(JobDisplayInfo {
                hash: entity.hash,
                jid: entity.id.clone(),
                name,
                kind: "unknown".to_owned(),
            }),
            CatalogEntityKind::Flag => output.catalog.flags.push(FlagDisplayInfo {
                hash: entity.hash,
                name: entity.id.clone(),
                label: name,
                category: "general".to_owned(),
            }),
        }
        output.entities.push(entity);
    }
    output.sort_indices();
    Ok(LocalizedCatalog {
        archive: output,
        inputs,
    })
}

pub(crate) fn profile_required() -> SaveError {
    invalid(
        "a source-pinned GameData layout profile is required: pass --profile <profile.json>; string scanning cannot distinguish entity definitions from name/help references",
    )
}

pub(crate) fn default_output() -> PathBuf {
    PathBuf::from("crates/fefw-assets/data")
}
