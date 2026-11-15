//! Versioned catalogs separate verified entity definitions from localized message references.

use std::collections::HashSet;
use std::path::{Component, Path};

use rkyv::{Archive, Deserialize, Serialize};
use serde::{Deserialize as SerdeDeserialize, Serialize as SerdeSerialize};

use super::common::ItemKind;
use super::model::{ArchivedLanguageCatalogArchive, LanguageCatalogArchive};
use crate::error::{AssetError, Result};

const CATALOG_MAGIC: &[u8; 8] = b"FEFWCAT\0";
pub(crate) const CATALOG_HEADER_SIZE: usize = 32;

/// Current version of the entity-backed language catalog envelope and payload.
pub const LANGUAGE_CATALOG_FORMAT_VERSION: u32 = 2;

/// Definition table owning an entity identity.
#[derive(
    Archive,
    Serialize,
    Deserialize,
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    SerdeSerialize,
    SerdeDeserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum CatalogEntityKind {
    Item,
    Skill,
    Unit,
    Job,
    Flag,
}

impl CatalogEntityKind {
    pub(crate) fn from_archived(kind: &ArchivedCatalogEntityKind) -> Self {
        match kind {
            ArchivedCatalogEntityKind::Item => Self::Item,
            ArchivedCatalogEntityKind::Skill => Self::Skill,
            ArchivedCatalogEntityKind::Unit => Self::Unit,
            ArchivedCatalogEntityKind::Job => Self::Job,
            ArchivedCatalogEntityKind::Flag => Self::Flag,
        }
    }
}

/// Encoding of a localized message's preserved source bytes.
#[derive(
    Archive,
    Serialize,
    Deserialize,
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    SerdeSerialize,
    SerdeDeserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum CatalogTextEncoding {
    Utf8,
    Utf16Le,
    Utf16Be,
}

impl CatalogTextEncoding {
    fn from_archived(encoding: &ArchivedCatalogTextEncoding) -> Self {
        match encoding {
            ArchivedCatalogTextEncoding::Utf8 => Self::Utf8,
            ArchivedCatalogTextEncoding::Utf16Le => Self::Utf16Le,
            ArchivedCatalogTextEncoding::Utf16Be => Self::Utf16Be,
        }
    }
}

/// A message reference scoped to its language-relative resource file.
#[derive(Archive, Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
pub struct CatalogMessageReference {
    pub source_path: String,
    pub label: String,
}

/// Start and end controls retain syntax without assigning game-specific meanings.
#[derive(Archive, Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
pub enum CatalogControlKind {
    Start,
    End,
}

/// Ordered message contents, including controls whose semantics remain unresolved.
#[derive(Archive, Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
pub enum CatalogMessageToken {
    Text(String),
    Control {
        kind: CatalogControlKind,
        group: u16,
        tag: u16,
        payload: Vec<u8>,
    },
}

/// A lossless message interval and its syntax-preserving token sequence.
#[derive(Archive, Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
pub struct CatalogMessage {
    pub encoding: CatalogTextEncoding,
    pub raw: Vec<u8>,
    pub tokens: Vec<CatalogMessageToken>,
}

impl CatalogMessage {
    /// Concatenates text tokens without inserting values for control records.
    pub fn plain_text(&self) -> String {
        self.render_template("")
    }

    /// Preserves token order and places the supplied marker at each unresolved control.
    pub fn render_template(&self, unknown_control: &str) -> String {
        let mut rendered = String::new();
        for token in &self.tokens {
            rendered.push_str(match token {
                CatalogMessageToken::Text(text) => text,
                CatalogMessageToken::Control { .. } => unknown_control,
            });
        }
        rendered
    }

    /// Substitutes a resolved `name_arg` string for `group=1, tag=0` start controls.
    pub fn render_with_arg(&self, arg: &str) -> String {
        let mut rendered = String::new();
        for token in &self.tokens {
            match token {
                CatalogMessageToken::Text(text) => rendered.push_str(text),
                CatalogMessageToken::Control {
                    kind: CatalogControlKind::Start,
                    group: 1,
                    tag: 0,
                    ..
                } => rendered.push_str(arg),
                CatalogMessageToken::Control { .. } => {}
            }
        }
        rendered
    }

    /// Reports unresolved control semantics independently of the plain text projection.
    pub fn has_unresolved_controls(&self) -> bool {
        self.tokens
            .iter()
            .any(|token| matches!(token, CatalogMessageToken::Control { .. }))
    }
}

/// Distinguishes absent references from missing resources and successfully resolved messages.
#[derive(Archive, Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
pub enum CatalogTextContent {
    NoReference,
    MissingResource(CatalogMessageReference),
    MissingLabel(CatalogMessageReference),
    Resolved {
        reference: CatalogMessageReference,
        message: CatalogMessage,
    },
}

/// One explicitly assigned role, including its unresolved reference when localization fails.
#[derive(Archive, Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
pub struct CatalogText {
    pub role: String,
    pub content: CatalogTextContent,
}

/// Availability of a text role in one language archive.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CatalogTextState {
    NoReference,
    MissingResource,
    MissingLabel,
    Resolved,
}

/// Borrowed text metadata and syntax from a validated entity-backed archive.
#[derive(Clone, Copy)]
pub struct CatalogTextRef<'archive> {
    archived: &'archive ArchivedCatalogText,
}

impl std::fmt::Debug for CatalogTextRef<'_> {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("CatalogTextRef")
            .field("role", &self.role())
            .field("state", &self.state())
            .field("source_path", &self.source_path())
            .field("label", &self.label())
            .field("encoding", &self.encoding())
            .finish()
    }
}

impl<'archive> From<&'archive ArchivedCatalogText> for CatalogTextRef<'archive> {
    fn from(text: &'archive ArchivedCatalogText) -> Self {
        Self { archived: text }
    }
}

impl<'archive> CatalogTextRef<'archive> {
    /// Returns the role assigned by the extraction profile.
    pub fn role(self) -> &'archive str {
        self.archived.role.as_str()
    }

    /// Returns the recorded resolution state without conflating missing-text causes.
    pub fn state(self) -> CatalogTextState {
        match &self.archived.content {
            ArchivedCatalogTextContent::NoReference => CatalogTextState::NoReference,
            ArchivedCatalogTextContent::MissingResource(_) => CatalogTextState::MissingResource,
            ArchivedCatalogTextContent::MissingLabel(_) => CatalogTextState::MissingLabel,
            ArchivedCatalogTextContent::Resolved { .. } => CatalogTextState::Resolved,
        }
    }

    fn reference(self) -> Option<&'archive ArchivedCatalogMessageReference> {
        match &self.archived.content {
            ArchivedCatalogTextContent::NoReference => None,
            ArchivedCatalogTextContent::MissingResource(reference)
            | ArchivedCatalogTextContent::MissingLabel(reference)
            | ArchivedCatalogTextContent::Resolved { reference, .. } => Some(reference),
        }
    }

    fn message(self) -> Option<&'archive ArchivedCatalogMessage> {
        match &self.archived.content {
            ArchivedCatalogTextContent::Resolved { message, .. } => Some(message),
            _ => None,
        }
    }

    /// Returns the language-relative resource path, including for unresolved references.
    pub fn source_path(self) -> Option<&'archive str> {
        self.reference()
            .map(|reference| reference.source_path.as_str())
    }

    /// Returns the exact message label, including for unresolved references.
    pub fn label(self) -> Option<&'archive str> {
        self.reference().map(|reference| reference.label.as_str())
    }

    /// Borrows the original bounded message interval when its reference resolved.
    pub fn raw(self) -> Option<&'archive [u8]> {
        self.message().map(|message| message.raw.as_slice())
    }

    /// Returns the encoding of a resolved message.
    pub fn encoding(self) -> Option<CatalogTextEncoding> {
        self.message()
            .map(|message| CatalogTextEncoding::from_archived(&message.encoding))
    }

    /// Concatenates text tokens; unavailable roles return `None` rather than empty text.
    pub fn plain_text(self) -> Option<String> {
        self.render_template("")
    }

    /// Renders resolved syntax with an explicit marker at each unresolved control.
    pub fn render_template(self, unknown_control: &str) -> Option<String> {
        self.message()
            .map(|message| render_message(message, unknown_control))
    }

    /// Substitutes a resolved `name_arg` string for `group=1, tag=0` start controls.
    pub fn render_with_arg(self, arg: &str) -> Option<String> {
        self.message().map(|message| {
            let mut rendered = String::new();
            for token in message.tokens.iter() {
                match token {
                    ArchivedCatalogMessageToken::Text(text) => rendered.push_str(text.as_str()),
                    ArchivedCatalogMessageToken::Control {
                        kind: ArchivedCatalogControlKind::Start,
                        group,
                        tag,
                        ..
                    } if group.to_native() == 1 && tag.to_native() == 0 => {
                        rendered.push_str(arg);
                    }
                    ArchivedCatalogMessageToken::Control { .. } => {}
                }
            }
            rendered
        })
    }

    /// Reports whether a resolved message contains controls with unassigned semantics.
    pub fn has_unresolved_controls(self) -> bool {
        self.message().is_some_and(|message| {
            message
                .tokens
                .iter()
                .any(|token| matches!(token, ArchivedCatalogMessageToken::Control { .. }))
        })
    }
}

fn render_message(message: &ArchivedCatalogMessage, unknown_control: &str) -> String {
    let mut rendered = String::new();
    for token in message.tokens.iter() {
        rendered.push_str(match token {
            ArchivedCatalogMessageToken::Text(text) => text.as_str(),
            ArchivedCatalogMessageToken::Control { .. } => unknown_control,
        });
    }
    rendered
}

/// Explicit profile classification, separate from an unrecognized raw kind or usage.
#[derive(Archive, Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
pub enum CatalogClassification {
    Unmapped,
    Mapped(String),
}

/// Validated item classification without allocating its archived category string.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CatalogClassificationRef {
    Unmapped,
    Mapped(ItemKind),
}

/// A source-table row contributing to an entity's definition.
#[derive(Archive, Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
pub struct CatalogEntitySource {
    pub path: String,
    pub sha256: String,
    pub byte_len: u64,
    pub row_offset: u64,
}

/// Borrowed location and fingerprint for one contributing source-table row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CatalogEntitySourceRef<'archive> {
    pub path: &'archive str,
    pub sha256: &'archive str,
    pub byte_len: u64,
    pub row_offset: u64,
}

impl<'archive> From<&'archive ArchivedCatalogEntitySource> for CatalogEntitySourceRef<'archive> {
    fn from(source: &'archive ArchivedCatalogEntitySource) -> Self {
        Self {
            path: source.path.as_str(),
            sha256: source.sha256.as_str(),
            byte_len: source.byte_len.to_native(),
            row_offset: source.row_offset.to_native(),
        }
    }
}

/// An entity defined by a source table row, with independently associated texts.
#[derive(Archive, Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
pub struct CatalogEntity {
    pub kind: CatalogEntityKind,
    pub hash: u32,
    pub id: String,
    pub sources: Vec<CatalogEntitySource>,
    pub classification: CatalogClassification,
    pub raw_kind: Option<u8>,
    pub raw_usage: Option<u8>,
    pub texts: Vec<CatalogText>,
}

/// Language display data and the source definitions that justify its entity identities.
#[derive(Archive, Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
pub struct VersionedLanguageCatalogArchive {
    pub catalog: LanguageCatalogArchive,
    pub profile_sha256: String,
    pub entities: Vec<CatalogEntity>,
}

impl VersionedLanguageCatalogArchive {
    /// Sorts display and entity indices without merging identities or equal names.
    pub fn sort_indices(&mut self) {
        self.catalog.sort_indices();
        self.entities
            .sort_by_key(|entity| (entity.kind, entity.hash));
    }
}

/// Encodes a validated catalog behind a fixed, aligned version header.
///
/// # Errors
///
/// Returns an error for serialization failures, conflicting identities, missing provenance,
/// invalid message roles, or display records that disagree with their entity definitions.
pub fn encode_versioned_catalog(archive: &VersionedLanguageCatalogArchive) -> Result<Vec<u8>> {
    let payload = rkyv::to_bytes::<rkyv::rancor::Error>(archive)
        .map_err(|error| corrupt(format!("catalog serialization failed: {error}")))?;
    let archived =
        rkyv::access::<ArchivedVersionedLanguageCatalogArchive, rkyv::rancor::Error>(&payload)
            .map_err(|error| corrupt(format!("serialized catalog is invalid: {error}")))?;
    validate_versioned_archive(archived)?;
    let payload_length =
        u64::try_from(payload.len()).map_err(|_| corrupt("catalog payload length exceeds u64"))?;
    let mut bytes = vec![0; CATALOG_HEADER_SIZE];
    bytes[..8].copy_from_slice(CATALOG_MAGIC);
    bytes[8..12].copy_from_slice(&LANGUAGE_CATALOG_FORMAT_VERSION.to_le_bytes());
    bytes[12..16].copy_from_slice(&(CATALOG_HEADER_SIZE as u32).to_le_bytes());
    bytes[16..24].copy_from_slice(&payload_length.to_le_bytes());
    bytes.extend_from_slice(&payload);
    Ok(bytes)
}

/// Reads the language envelope version, returning zero for legacy display archives.
///
/// # Errors
///
/// Returns an error for an invalid or unsupported envelope; payload validation is separate.
pub fn language_catalog_format_version(bytes: &[u8]) -> Result<u32> {
    Ok(if versioned_payload(bytes)?.is_some() {
        LANGUAGE_CATALOG_FORMAT_VERSION
    } else {
        0
    })
}

pub(crate) fn versioned_payload(bytes: &[u8]) -> Result<Option<&[u8]>> {
    if !bytes.starts_with(CATALOG_MAGIC) {
        return Ok(None);
    }
    let header = bytes
        .get(..CATALOG_HEADER_SIZE)
        .ok_or_else(|| corrupt("truncated catalog version header"))?;
    let version = u32::from_le_bytes(header[8..12].try_into().expect("fixed version field"));
    if version != LANGUAGE_CATALOG_FORMAT_VERSION {
        return Err(corrupt(format!(
            "unsupported language catalog version {version}; expected {LANGUAGE_CATALOG_FORMAT_VERSION}"
        )));
    }
    let header_size = u32::from_le_bytes(header[12..16].try_into().expect("fixed size field"));
    if header_size != CATALOG_HEADER_SIZE as u32 {
        return Err(corrupt(format!(
            "unsupported catalog header size {header_size}"
        )));
    }
    let length = u64::from_le_bytes(header[16..24].try_into().expect("fixed length field"));
    let payload = &bytes[CATALOG_HEADER_SIZE..];
    if u64::try_from(payload.len()).ok() != Some(length) {
        return Err(corrupt("catalog payload length does not match its header"));
    }
    if header[24..].iter().any(|byte| *byte != 0) {
        return Err(corrupt("catalog header has unsupported reserved fields"));
    }
    Ok(Some(payload))
}

fn corrupt(message: impl Into<String>) -> AssetError {
    AssetError::Corrupted(message.into())
}

fn is_sha256(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

fn is_source_path(value: &str) -> bool {
    !value.is_empty()
        && !value.contains('\\')
        && value
            .split('/')
            .all(|component| !matches!(component, "" | "." | ".."))
        && Path::new(value)
            .components()
            .all(|part| matches!(part, Component::Normal(_)))
}

fn identity_hash(value: &str) -> u32 {
    let hash = value.bytes().fold(0xCBF2_9CE4_8422_2325u64, |hash, byte| {
        hash.wrapping_mul(0x0000_0100_0000_01B3) ^ u64::from(byte)
    });
    hash as u32
}

fn is_entity_id(kind: CatalogEntityKind, identity: &str) -> bool {
    if identity.trim().is_empty() || identity.chars().any(char::is_control) {
        return false;
    }
    let prefix = match kind {
        CatalogEntityKind::Item => "IID_",
        CatalogEntityKind::Skill => "SID_",
        CatalogEntityKind::Unit => "PID_",
        CatalogEntityKind::Job => "JID_",
        CatalogEntityKind::Flag => {
            return ![
                "IID_", "SID_", "PID_", "JID_", "MIID_", "MSID_", "MPID_", "MJID_",
            ]
            .iter()
            .any(|prefix| identity.starts_with(prefix));
        }
    };
    identity.strip_prefix(prefix).is_some_and(|suffix| {
        !suffix.is_empty()
            && (!matches!(kind, CatalogEntityKind::Item | CatalogEntityKind::Skill)
                || !suffix.starts_with("H_"))
    })
}

fn validate_display_indices(catalog: &ArchivedLanguageCatalogArchive) -> Result<()> {
    let language = catalog.lang.as_str();
    if !is_source_path(language)
        || Path::new(language).components().count() != 1
        || language.eq_ignore_ascii_case("common")
    {
        return Err(corrupt(
            "catalog language must be one non-reserved path component",
        ));
    }
    let checks = [
        (
            "items",
            catalog
                .items
                .windows(2)
                .all(|pair| pair[0].hash < pair[1].hash),
        ),
        (
            "skills",
            catalog
                .skills
                .windows(2)
                .all(|pair| pair[0].hash < pair[1].hash),
        ),
        (
            "units",
            catalog
                .units
                .windows(2)
                .all(|pair| pair[0].hash < pair[1].hash),
        ),
        (
            "jobs",
            catalog
                .jobs
                .windows(2)
                .all(|pair| pair[0].hash < pair[1].hash),
        ),
        (
            "flags",
            catalog
                .flags
                .windows(2)
                .all(|pair| pair[0].hash < pair[1].hash),
        ),
        (
            "support_chars",
            catalog
                .support_chars
                .windows(2)
                .all(|pair| pair[0].0.as_str() < pair[1].0.as_str()),
        ),
    ];
    if let Some((table, _)) = checks.iter().find(|(_, valid)| !valid) {
        return Err(corrupt(format!(
            "catalog {table} identities are not strictly sorted"
        )));
    }
    Ok(())
}

fn validate_reference(reference: &ArchivedCatalogMessageReference) -> Result<()> {
    if !is_source_path(reference.source_path.as_str()) || reference.label.as_str().trim().is_empty()
    {
        return Err(corrupt("invalid message source path or label"));
    }
    Ok(())
}

struct MessageBytes<'source> {
    remaining: &'source [u8],
    encoding: CatalogTextEncoding,
}

impl MessageBytes<'_> {
    fn consume(&mut self, expected: &[u8]) -> Result<()> {
        self.remaining = self
            .remaining
            .strip_prefix(expected)
            .ok_or_else(|| corrupt("message tokens disagree with preserved source bytes"))?;
        Ok(())
    }

    fn word(&mut self, value: u16) -> Result<()> {
        self.consume(&match self.encoding {
            CatalogTextEncoding::Utf8 | CatalogTextEncoding::Utf16Le => value.to_le_bytes(),
            CatalogTextEncoding::Utf16Be => value.to_be_bytes(),
        })
    }

    fn marker(&mut self, value: u8) -> Result<()> {
        if self.encoding == CatalogTextEncoding::Utf8 {
            self.consume(&[value])
        } else {
            self.word(u16::from(value))
        }
    }
}

fn validate_message(message: &ArchivedCatalogMessage) -> Result<()> {
    let mut bytes = MessageBytes {
        remaining: message.raw.as_slice(),
        encoding: CatalogTextEncoding::from_archived(&message.encoding),
    };
    for token in message.tokens.iter() {
        match token {
            ArchivedCatalogMessageToken::Text(text) => {
                if text.as_str().contains(['\0', '\u{e}', '\u{f}']) {
                    return Err(corrupt(
                        "message text contains a terminator or control marker",
                    ));
                }
                if bytes.encoding == CatalogTextEncoding::Utf8 {
                    bytes.consume(text.as_str().as_bytes())?;
                } else {
                    for unit in text.as_str().encode_utf16() {
                        bytes.word(unit)?;
                    }
                }
            }
            ArchivedCatalogMessageToken::Control {
                kind,
                group,
                tag,
                payload,
            } => {
                let start = matches!(kind, ArchivedCatalogControlKind::Start);
                if !start && !payload.is_empty() {
                    return Err(corrupt(
                        "closing message control cannot have an argument payload",
                    ));
                }
                bytes.marker(if start { 0x0e } else { 0x0f })?;
                bytes.word(group.to_native())?;
                bytes.word(tag.to_native())?;
                if start {
                    let length = u16::try_from(payload.len())
                        .map_err(|_| corrupt("message control payload exceeds its u16 length"))?;
                    bytes.word(length)?;
                    bytes.consume(payload.as_slice())?;
                }
            }
        }
    }
    bytes.marker(0)
}

fn validate_text(text: &ArchivedCatalogText) -> Result<()> {
    match &text.content {
        ArchivedCatalogTextContent::NoReference => Ok(()),
        ArchivedCatalogTextContent::MissingResource(reference)
        | ArchivedCatalogTextContent::MissingLabel(reference) => validate_reference(reference),
        ArchivedCatalogTextContent::Resolved { reference, message } => {
            validate_reference(reference)?;
            validate_message(message)
        }
    }
}

fn validate_sources<'archive>(
    entity: &'archive ArchivedCatalogEntity,
    source_files: &mut std::collections::HashMap<&'archive str, (&'archive str, u64)>,
) -> Result<()> {
    if entity.sources.is_empty() {
        return Err(corrupt("entity has no source provenance"));
    }
    let mut sources = HashSet::new();
    for source in entity.sources.iter() {
        let path = source.path.as_str();
        let digest = source.sha256.as_str();
        let byte_len = source.byte_len.to_native();
        let row_offset = source.row_offset.to_native();
        if !is_source_path(path) || !is_sha256(digest) || row_offset >= byte_len {
            return Err(corrupt(
                "entity has invalid source provenance or row bounds",
            ));
        }
        if !sources.insert((path, digest, byte_len, row_offset)) {
            return Err(corrupt("entity repeats a source row"));
        }
        if source_files
            .insert(path, (digest, byte_len))
            .is_some_and(|previous| previous != (digest, byte_len))
        {
            return Err(corrupt(format!(
                "catalog has contradictory source file fingerprints for {path:?}"
            )));
        }
    }
    Ok(())
}

pub(crate) fn validate_versioned_archive(
    archive: &ArchivedVersionedLanguageCatalogArchive,
) -> Result<()> {
    if !is_sha256(archive.profile_sha256.as_str()) {
        return Err(corrupt(
            "catalog profile_sha256 must be 64 lowercase hexadecimal digits",
        ));
    }
    validate_display_indices(&archive.catalog)?;
    let catalog = &archive.catalog;
    let display_count = catalog.items.len()
        + catalog.skills.len()
        + catalog.units.len()
        + catalog.jobs.len()
        + catalog.flags.len();
    if display_count != archive.entities.len() {
        return Err(corrupt(
            "catalog display records and entity definitions do not correspond",
        ));
    }
    let mut previous = None;
    let mut source_files = std::collections::HashMap::new();
    for entity in archive.entities.iter() {
        let kind = CatalogEntityKind::from_archived(&entity.kind);
        let hash = entity.hash.to_native();
        let key = (kind, hash);
        if previous.is_some_and(|previous| previous >= key) {
            return Err(corrupt(
                "catalog entity definitions must be sorted and unique by kind/hash",
            ));
        }
        previous = Some(key);
        let identity = entity.id.as_str();
        if !is_entity_id(kind, identity) || identity_hash(identity) != hash {
            return Err(corrupt(format!(
                "invalid {kind:?} entity identity {identity:?} for 0x{hash:08X}"
            )));
        }
        validate_sources(entity, &mut source_files)
            .map_err(|error| corrupt(format!("entity {identity:?}: {error}")))?;
        let classification = match &entity.classification {
            ArchivedCatalogClassification::Unmapped => None,
            ArchivedCatalogClassification::Mapped(category) => {
                if kind != CatalogEntityKind::Item {
                    return Err(corrupt(format!(
                        "non-item entity {identity:?} has an item classification"
                    )));
                }
                Some(
                    category
                        .as_str()
                        .parse::<ItemKind>()
                        .map_err(|error| corrupt(error.to_string()))?,
                )
            }
        };
        let mut roles = HashSet::new();
        for text in entity.texts.iter() {
            if text.role.as_str().trim().is_empty() || !roles.insert(text.role.as_str()) {
                return Err(corrupt(format!(
                    "entity {identity:?} has invalid or duplicate text roles"
                )));
            }
            validate_text(text).map_err(|error| {
                corrupt(format!(
                    "entity {identity:?}, role {:?}: {error}",
                    text.role.as_str()
                ))
            })?;
        }
        let name_arg = entity
            .texts
            .iter()
            .find(|text| text.role.as_str() == "name_arg")
            .and_then(|text| CatalogTextRef::from(text).plain_text());
        let expected_name = entity
            .texts
            .iter()
            .find(|text| text.role.as_str() == "name")
            .and_then(|text| {
                let text_ref = CatalogTextRef::from(text);
                match &name_arg {
                    Some(arg) => text_ref.render_with_arg(arg),
                    None => text_ref.plain_text(),
                }
            })
            .filter(|name| !name.is_empty())
            .unwrap_or_else(|| identity.to_owned());
        let display_matches = match kind {
            CatalogEntityKind::Item => catalog
                .items
                .binary_search_by_key(&hash, |item| item.hash.to_native())
                .ok()
                .is_some_and(|index| {
                    catalog.items[index].name.as_str() == expected_name
                        && catalog.items[index].kind.as_str().parse::<ItemKind>().ok()
                            == Some(classification.unwrap_or(ItemKind::Other))
                }),
            CatalogEntityKind::Skill => catalog
                .skills
                .binary_search_by_key(&hash, |skill| skill.hash.to_native())
                .ok()
                .is_some_and(|index| {
                    catalog.skills[index].sid.as_str() == identity
                        && catalog.skills[index].name.as_str() == expected_name
                }),
            CatalogEntityKind::Unit => catalog
                .units
                .binary_search_by_key(&hash, |unit| unit.hash.to_native())
                .ok()
                .is_some_and(|index| {
                    catalog.units[index].pid.as_str() == identity
                        && catalog.units[index].name.as_str() == expected_name
                }),
            CatalogEntityKind::Job => catalog
                .jobs
                .binary_search_by_key(&hash, |job| job.hash.to_native())
                .ok()
                .is_some_and(|index| {
                    catalog.jobs[index].jid.as_str() == identity
                        && catalog.jobs[index].name.as_str() == expected_name
                }),
            CatalogEntityKind::Flag => catalog
                .flags
                .binary_search_by_key(&hash, |flag| flag.hash.to_native())
                .ok()
                .is_some_and(|index| {
                    catalog.flags[index].name.as_str() == identity
                        && catalog.flags[index].label.as_str() == expected_name
                }),
        };
        if !display_matches {
            return Err(corrupt(format!(
                "entity {identity:?} does not match its display record"
            )));
        }
    }
    Ok(())
}
