//! Versioned, language-free convoy topology and capability model.
//!
//! This module describes what is known about a save profile without granting a write.
//! Unknown profiles, catalog fingerprints, slot counts, or item rules stay explicitly
//! unknown. A known stack rule never turns into a regular-instance rule by item name,
//! translation, or UI placement.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

/// Regular-instance slots in the externally documented 131072 topology.
pub const REGULAR_SLOTS_131072: u16 = 999;
/// Fixed stack homes in the externally documented 131072 topology.
pub const STACK_SLOTS_131072: u16 = 330;
/// Total initialized convoy slots in the externally documented 131072 topology.
pub const TOTAL_SLOTS_131072: u16 = REGULAR_SLOTS_131072 + STACK_SLOTS_131072;
/// Per-home stack capacity in the externally documented 131072 topology.
pub const STACK_CAPACITY_131072: u16 = 999;

/// Evidence attached to a profile or a single edit action.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum EvidenceLevel {
    /// No usable evidence, including missing or unrecognized versions.
    #[default]
    Unknown,
    /// A source explicitly labels the statement as inferred.
    Inferred,
    /// A versioned source or code path directly states the behavior, but this project
    /// has not independently validated it against a save sample.
    SourceConfirmed,
    /// A save sample was read and compared, but the game-side write behavior remains
    /// unverified.
    SampleValidated,
    /// A real save round trip and the corresponding game behavior were verified.
    GameValidated,
}

impl EvidenceLevel {
    /// Only independently completed game-side validation can admit a write.
    #[must_use]
    pub const fn can_admit_writes(self) -> bool {
        matches!(self, Self::GameValidated)
    }

    /// Whether this level can expose a structurally known rule for reading.
    ///
    /// Source-confirmed rules remain read-only until a separate action reaches
    /// `GameValidated` evidence.
    #[must_use]
    pub const fn can_expose_rules(self) -> bool {
        matches!(
            self,
            Self::SourceConfirmed | Self::SampleValidated | Self::GameValidated
        )
    }

    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Unknown => "unknown",
            Self::Inferred => "inferred",
            Self::SourceConfirmed => "source-confirmed",
            Self::SampleValidated => "sample-validated",
            Self::GameValidated => "game-validated",
        }
    }

    const fn to_fingerprint_tag(self) -> u16 {
        match self {
            Self::Unknown => 0,
            Self::Inferred => 1,
            Self::SourceConfirmed => 2,
            Self::SampleValidated => 3,
            Self::GameValidated => 4,
        }
    }
}

/// Save-format family. Unknown is deliberately not treated as the latest known family.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum FormatFamily {
    #[default]
    Unknown,
    /// A 999-slot regular area followed by 330 fixed stack homes.
    Transporter999Plus330,
}

impl FormatFamily {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Unknown => "unknown",
            Self::Transporter999Plus330 => "transporter-999-plus-330",
        }
    }
}

/// Payload location component of a storage-scope identity.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PayloadPath {
    #[default]
    Main,
    /// An embedded payload identified by its containing block hash and ordinal.
    Embedded { block_hash: u32, index: u16 },
}

impl PayloadPath {
    #[must_use]
    pub const fn main() -> Self {
        Self::Main
    }

    #[must_use]
    pub const fn embedded(block_hash: u32, index: u16) -> Self {
        Self::Embedded { block_hash, index }
    }

    #[must_use]
    pub const fn is_main(self) -> bool {
        matches!(self, Self::Main)
    }

    #[must_use]
    pub const fn block_hash(self) -> Option<u32> {
        match self {
            Self::Main => None,
            Self::Embedded { block_hash, .. } => Some(block_hash),
        }
    }

    #[must_use]
    pub const fn embedded_index(self) -> Option<u16> {
        match self {
            Self::Main => None,
            Self::Embedded { index, .. } => Some(index),
        }
    }
}

/// One canonical AST member-path segment.
///
/// A segment may carry a member name, an ordinal index, or both. The name is the
/// language-free AST/block name; localized labels are never identity.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct MemberSegment {
    name: Option<String>,
    index: Option<u32>,
}

impl MemberSegment {
    #[must_use]
    pub fn named(name: impl Into<String>) -> Self {
        Self {
            name: Some(name.into()),
            index: None,
        }
    }

    #[must_use]
    pub const fn indexed(index: u32) -> Self {
        Self {
            name: None,
            index: Some(index),
        }
    }

    #[must_use]
    pub fn named_indexed(name: impl Into<String>, index: u32) -> Self {
        Self {
            name: Some(name.into()),
            index: Some(index),
        }
    }

    #[must_use]
    pub fn name(&self) -> Option<&str> {
        self.name.as_deref()
    }

    #[must_use]
    pub const fn index(&self) -> Option<u32> {
        self.index
    }

    fn is_valid(&self) -> bool {
        self.index.is_some()
            || self
                .name
                .as_deref()
                .is_some_and(|name| !name.trim().is_empty())
    }
}

/// Canonical AST member path. Empty paths are intentionally not a known scope.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct MemberPath {
    segments: Vec<MemberSegment>,
}

impl MemberPath {
    #[must_use]
    pub fn new(segments: Vec<MemberSegment>) -> Self {
        Self { segments }
    }

    #[must_use]
    pub fn named<I, S>(names: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        Self::new(
            names
                .into_iter()
                .map(|name| MemberSegment::named(name))
                .collect(),
        )
    }

    #[must_use]
    pub fn from_names<I, S>(names: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        Self::named(names)
    }

    #[must_use]
    pub fn block_and_indices(
        block_name: impl Into<String>,
        indices: impl IntoIterator<Item = u32>,
    ) -> Self {
        let mut segments = Vec::with_capacity(1);
        segments.push(MemberSegment::named(block_name));
        segments.extend(indices.into_iter().map(MemberSegment::indexed));
        Self::new(segments)
    }

    #[must_use]
    pub fn as_segments(&self) -> &[MemberSegment] {
        &self.segments
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.segments.is_empty()
    }

    fn is_known(&self) -> bool {
        !self.segments.is_empty() && self.segments.iter().all(MemberSegment::is_valid)
    }

    #[must_use]
    pub fn canonical(&self) -> String {
        let mut output = String::new();
        for segment in &self.segments {
            output.push('/');
            if let Some(name) = &segment.name {
                output.push_str(name);
            }
            if let Some(index) = segment.index {
                use std::fmt::Write;
                let _ = write!(output, "[{index}]");
            }
        }
        output
    }

    fn canonical_bytes(&self) -> Vec<u8> {
        let mut bytes = Vec::new();
        bytes.extend_from_slice(&len_u32(self.segments.len()).to_le_bytes());
        for segment in &self.segments {
            write_optional_str(&mut bytes, segment.name());
            match segment.index() {
                Some(index) => {
                    bytes.push(1);
                    bytes.extend_from_slice(&index.to_le_bytes());
                }
                None => bytes.push(0),
            }
        }
        bytes
    }
}

/// A storage-scope identity: payload location plus AST member path.
///
/// This is the only core-owned scope shape. There is no public deserialization
/// path that can manufacture an arbitrary scope: adapters receive it from a
/// validated read model or use the explicit constructors below.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ScopeId {
    payload: PayloadPath,
    members: MemberPath,
}

impl ScopeId {
    #[must_use]
    pub fn new(payload: PayloadPath, members: MemberPath) -> Self {
        Self { payload, members }
    }

    #[must_use]
    pub fn from_member_names<I, S>(payload: PayloadPath, names: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        Self::new(payload, MemberPath::from_names(names))
    }

    #[must_use]
    pub fn main() -> Self {
        Self::new(PayloadPath::Main, MemberPath::default())
    }

    #[must_use]
    pub fn main_block(
        block_name: impl Into<String>,
        member_indices: impl IntoIterator<Item = u32>,
    ) -> Self {
        Self::new(
            PayloadPath::Main,
            MemberPath::block_and_indices(block_name, member_indices),
        )
    }

    #[must_use]
    pub fn embedded_block(
        parent_block_hash: u32,
        index: u16,
        block_name: impl Into<String>,
        member_indices: impl IntoIterator<Item = u32>,
    ) -> Self {
        Self::new(
            PayloadPath::embedded(parent_block_hash, index),
            MemberPath::block_and_indices(block_name, member_indices),
        )
    }

    /// The current-army `Transporter/TransporterData` scope from the 131072 evidence.
    #[must_use]
    pub fn main_transporter() -> Self {
        Self::new(
            PayloadPath::Main,
            MemberPath::named(["Transporter", "TransporterData"]),
        )
    }

    #[must_use]
    pub const fn payload(&self) -> PayloadPath {
        self.payload
    }

    #[must_use]
    pub fn members(&self) -> &MemberPath {
        &self.members
    }

    #[must_use]
    pub fn member_path(&self) -> &MemberPath {
        self.members()
    }

    #[must_use]
    pub fn is_known(&self) -> bool {
        self.members.is_known()
    }

    #[must_use]
    pub fn is_main_transporter(&self) -> bool {
        self == &Self::main_transporter()
    }

    /// Stable canonical byte encoding for fingerprints and cross-layer comparison.
    #[must_use]
    pub fn canonical_bytes(&self) -> Vec<u8> {
        let mut bytes = Vec::new();
        match self.payload {
            PayloadPath::Main => bytes.push(0),
            PayloadPath::Embedded { block_hash, index } => {
                bytes.push(1);
                bytes.extend_from_slice(&block_hash.to_le_bytes());
                bytes.extend_from_slice(&index.to_le_bytes());
            }
        }
        bytes.extend_from_slice(&self.members.canonical_bytes());
        bytes
    }

    /// Human-readable canonical identity for diagnostics and test fixtures.
    #[must_use]
    pub fn canonical(&self) -> String {
        match self.payload {
            PayloadPath::Main => format!("main{}", self.members.canonical()),
            PayloadPath::Embedded { block_hash, index } => {
                format!(
                    "embedded:{block_hash:08x}:{index}{}",
                    self.members.canonical()
                )
            }
        }
    }
}

impl fmt::Display for ScopeId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.canonical())
    }
}

/// Stable identity for the language-free catalog rules used by a save profile.
///
/// The value is an opaque FNV-1a 64-bit digest. Callers must not derive semantic
/// rules from its numeric value, and zero means "not available".
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CatalogFingerprint(u64);

impl CatalogFingerprint {
    pub const UNKNOWN: Self = Self(0);

    #[must_use]
    pub const fn from_u64(value: u64) -> Self {
        Self(value)
    }

    #[must_use]
    pub const fn as_u64(self) -> u64 {
        self.0
    }

    #[must_use]
    pub const fn is_known(self) -> bool {
        self.0 != 0
    }

    /// FNV-1a 64-bit over an already canonical byte encoding.
    ///
    /// This is a drift fingerprint, not a save-format checksum and not a substitute for
    /// validating the catalog source.
    #[must_use]
    pub fn of_canonical_bytes(bytes: &[u8]) -> Self {
        Self(fnv1a_64(bytes).max(1))
    }

    #[must_use]
    pub fn to_hex(self) -> String {
        format!("{:016x}", self.0)
    }
}

impl fmt::Display for CatalogFingerprint {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.to_hex())
    }
}

/// Operation names used by the capability matrix.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum EditAction {
    Read,
    Set,
    Add,
    Replace,
    Remove,
    Batch,
    Repair,
}

/// Compatibility name for consumers that call the operation axis `ActionKind`.
pub type ActionKind = EditAction;

impl EditAction {
    pub const ALL: [Self; 7] = [
        Self::Read,
        Self::Set,
        Self::Add,
        Self::Replace,
        Self::Remove,
        Self::Batch,
        Self::Repair,
    ];

    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Read => "read",
            Self::Set => "set",
            Self::Add => "add",
            Self::Replace => "replace",
            Self::Remove => "remove",
            Self::Batch => "batch",
            Self::Repair => "repair",
        }
    }

    const fn tag(self) -> u8 {
        match self {
            Self::Read => 1,
            Self::Set => 2,
            Self::Add => 3,
            Self::Replace => 4,
            Self::Remove => 5,
            Self::Batch => 6,
            Self::Repair => 7,
        }
    }
}

/// A profile's build, format, scope, catalog identity, and per-action evidence.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EvidenceProfile {
    pub build: String,
    pub save_version: Option<u32>,
    pub format_family: FormatFamily,
    pub codec_version: u16,
    pub scope: ScopeId,
    pub catalog_fingerprint: CatalogFingerprint,
    pub validation: EvidenceLevel,
    action_evidence: BTreeMap<EditAction, EvidenceLevel>,
}

impl EvidenceProfile {
    #[must_use]
    pub fn new(
        build: impl Into<String>,
        save_version: Option<u32>,
        format_family: FormatFamily,
        codec_version: u16,
        scope: ScopeId,
        catalog_fingerprint: CatalogFingerprint,
        validation: EvidenceLevel,
    ) -> Self {
        Self {
            build: build.into(),
            save_version,
            format_family,
            codec_version,
            scope,
            catalog_fingerprint,
            validation,
            action_evidence: BTreeMap::new(),
        }
    }

    /// A conservative profile that grants no knowledge or write capability.
    #[must_use]
    pub fn unknown() -> Self {
        Self::new(
            String::new(),
            None,
            FormatFamily::Unknown,
            0,
            ScopeId::default(),
            CatalogFingerprint::UNKNOWN,
            EvidenceLevel::Unknown,
        )
    }

    /// The externally documented 131072 shape.
    ///
    /// This records source confirmation only. It intentionally does not claim that a
    /// real save or the game accepted a write.
    #[must_use]
    pub fn source_confirmed_131072(catalog_fingerprint: CatalogFingerprint) -> Self {
        let mut profile = Self::new(
            "1.1.1",
            Some(131_072),
            FormatFamily::Transporter999Plus330,
            1,
            ScopeId::main_transporter(),
            catalog_fingerprint,
            EvidenceLevel::SourceConfirmed,
        );
        for action in EditAction::ALL {
            profile = profile.with_action_evidence(action, EvidenceLevel::SourceConfirmed);
        }
        profile
    }

    #[must_use]
    pub fn with_action_evidence(mut self, action: EditAction, level: EvidenceLevel) -> Self {
        self.action_evidence.insert(action, level);
        self
    }

    /// Whether the profile identifies a versioned build/format/scope without
    /// consulting the save's observed slot count.
    #[must_use]
    pub fn has_complete_identity(&self) -> bool {
        !self.build.trim().is_empty()
            && self.save_version.is_some()
            && self.format_family != FormatFamily::Unknown
            && self.codec_version != 0
            && self.scope.is_known()
            && self.catalog_fingerprint.is_known()
    }

    /// Whether the rule inputs have at least one independent sample read-back.
    #[must_use]
    pub fn has_rule_evidence(&self) -> bool {
        self.validation.can_expose_rules()
            && self.evidence_for(EditAction::Add).can_expose_rules()
            && self.evidence_for(EditAction::Set).can_expose_rules()
    }

    #[must_use]
    pub fn rule_evidence(&self) -> EvidenceLevel {
        self.validation
            .min(self.evidence_for(EditAction::Add))
            .min(self.evidence_for(EditAction::Set))
    }

    #[must_use]
    pub fn action_evidence(&self) -> &BTreeMap<EditAction, EvidenceLevel> {
        &self.action_evidence
    }

    /// Missing actions stay unknown even when the profile has an overall evidence level.
    #[must_use]
    pub fn evidence_for(&self, action: EditAction) -> EvidenceLevel {
        self.action_evidence
            .get(&action)
            .copied()
            .unwrap_or(EvidenceLevel::Unknown)
    }

    #[must_use]
    pub fn is_unknown(&self) -> bool {
        self.build.trim().is_empty()
            && self.save_version.is_none()
            && self.format_family == FormatFamily::Unknown
            && self.codec_version == 0
            && !self.scope.is_known()
            && !self.catalog_fingerprint.is_known()
            && self.validation == EvidenceLevel::Unknown
            && self.action_evidence.is_empty()
    }
}

/// Access state exposed to application/UI consumers.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum CapabilityAccess {
    /// The data can be read but no write or rule admission is established.
    Readable,
    #[default]
    Unknown,
    ReadOnly,
    Writable,
    /// The target is protected or excluded from the editor.
    Unavailable,
}

impl CapabilityAccess {
    #[must_use]
    pub const fn allows_write(self) -> bool {
        matches!(self, Self::Writable)
    }

    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Readable => "readable",
            Self::Unknown => "unknown",
            Self::ReadOnly => "read-only",
            Self::Writable => "writable",
            Self::Unavailable => "unavailable",
        }
    }
}

/// Non-localized explanation for a capability decision.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum CapabilityReason {
    UnknownFormat,
    UnsupportedBuild,
    MissingMetadata,
    UnknownMetadata,
    VersionMismatch,
    NoCodec,
    NoTopology,
    ReadOnlyScope,
    ProtectedFile,
    UnknownProfile,
    UnknownScope,
    UnknownCatalogFingerprint,
    Uninitialized {
        observed_slots: u16,
    },
    Anomalous {
        observed_slots: u16,
        expected_slots: u16,
    },
    LayoutUnknown,
    EvidenceRequired {
        action: EditAction,
        actual: EvidenceLevel,
    },
    MissingBlock {
        scope: ScopeId,
    },
    MissingRecord {
        file_id: u64,
        record_id: u64,
    },
    Readable,
    Verified,
    Other(String),
}

impl CapabilityReason {
    /// Stable non-localized code suitable for diagnostics and adapter mapping.
    #[must_use]
    pub fn code(&self) -> &'static str {
        match self {
            Self::UnknownFormat => "unknown-format",
            Self::UnsupportedBuild => "unsupported-build",
            Self::MissingMetadata => "missing-metadata",
            Self::UnknownMetadata => "unknown-metadata",
            Self::VersionMismatch => "version-mismatch",
            Self::NoCodec => "no-codec",
            Self::NoTopology => "no-topology",
            Self::ReadOnlyScope => "read-only-scope",
            Self::ProtectedFile => "protected-file",
            Self::UnknownProfile => "unknown-profile",
            Self::UnknownScope => "unknown-scope",
            Self::UnknownCatalogFingerprint => "unknown-catalog-fingerprint",
            Self::Uninitialized { .. } => "uninitialized",
            Self::Anomalous { .. } => "anomalous-count",
            Self::LayoutUnknown => "layout-unknown",
            Self::EvidenceRequired { .. } => "evidence-required",
            Self::MissingBlock { .. } => "missing-block",
            Self::MissingRecord { .. } => "missing-record",
            Self::Readable => "readable",
            Self::Verified => "verified",
            Self::Other(_) => "other",
        }
    }
}

/// Capability for one operation on one storage scope.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ActionCapability {
    action: EditAction,
    access: CapabilityAccess,
    reason: CapabilityReason,
    evidence: EvidenceLevel,
}

impl ActionCapability {
    /// Create a capability and enforce the write-admission invariant.
    ///
    /// A public constructor cannot grant `Writable` without `GameValidated`
    /// evidence; such a request is downgraded to `ReadOnly` with a typed reason.
    #[must_use]
    pub fn new(
        action: EditAction,
        access: CapabilityAccess,
        reason: CapabilityReason,
        evidence: EvidenceLevel,
    ) -> Self {
        if access == CapabilityAccess::Writable && !evidence.can_admit_writes() {
            Self {
                action,
                access: CapabilityAccess::ReadOnly,
                reason: CapabilityReason::EvidenceRequired {
                    action,
                    actual: evidence,
                },
                evidence,
            }
        } else {
            Self {
                action,
                access,
                reason,
                evidence,
            }
        }
    }

    #[must_use]
    pub const fn action(&self) -> EditAction {
        self.action
    }

    #[must_use]
    pub const fn access(&self) -> CapabilityAccess {
        self.access
    }

    #[must_use]
    pub fn reason(&self) -> &CapabilityReason {
        &self.reason
    }

    #[must_use]
    pub const fn evidence(&self) -> EvidenceLevel {
        self.evidence
    }

    #[must_use]
    pub const fn allows_write(&self) -> bool {
        self.access.allows_write()
    }
}

/// Capability for a storage scope, with each edit action recorded separately.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScopeCapability {
    pub scope: ScopeId,
    pub access: CapabilityAccess,
    pub reason: CapabilityReason,
    actions: BTreeMap<EditAction, ActionCapability>,
}

impl ScopeCapability {
    #[must_use]
    pub fn new(
        scope: ScopeId,
        access: CapabilityAccess,
        reason: CapabilityReason,
        actions: impl IntoIterator<Item = ActionCapability>,
    ) -> Self {
        let mut action_map: BTreeMap<EditAction, ActionCapability> = actions
            .into_iter()
            .map(|capability| (capability.action(), capability))
            .collect();
        for action in EditAction::ALL {
            action_map.entry(action).or_insert_with(|| {
                ActionCapability::new(
                    action,
                    CapabilityAccess::Unknown,
                    CapabilityReason::UnknownProfile,
                    EvidenceLevel::Unknown,
                )
            });
        }
        Self {
            scope,
            access,
            reason,
            actions: action_map,
        }
    }

    #[must_use]
    pub fn action(&self, action: EditAction) -> &ActionCapability {
        self.actions
            .get(&action)
            .expect("ScopeCapability always records every EditAction")
    }

    #[must_use]
    pub fn allows(&self, action: EditAction) -> bool {
        self.action(action).access.allows_write()
    }

    pub fn actions(&self) -> impl Iterator<Item = &ActionCapability> {
        self.actions.values()
    }
}

/// Physical identity of a fixed stack home.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct StackHome {
    ordinal: u16,
    slot: u16,
}

impl StackHome {
    #[must_use]
    pub const fn new(ordinal: u16, slot: u16) -> Self {
        Self { ordinal, slot }
    }

    #[must_use]
    pub const fn ordinal(self) -> u16 {
        self.ordinal
    }

    #[must_use]
    pub const fn slot(self) -> u16 {
        self.slot
    }
}

/// A catalog item's storage rule.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Stackability {
    Regular,
    Stack { home: StackHome, capacity: u16 },
    Unknown { reason: StackabilityUnknownReason },
}

impl Stackability {
    #[must_use]
    pub const fn is_stack(&self) -> bool {
        matches!(self, Self::Stack { .. })
    }

    #[must_use]
    pub const fn is_unknown(&self) -> bool {
        matches!(self, Self::Unknown { .. })
    }
}

/// Why a catalog item has no verified stackability.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum StackabilityUnknownReason {
    MissingCatalogRule,
    UnknownProfile,
    IncompleteProfile,
    UnverifiedProfile,
    UnverifiedRule,
    UnknownCodecVersion,
    UnknownSaveVersion,
    UnknownCatalogFingerprint,
}

/// A destination category used by language-free item rules.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum InventoryDestination {
    ConvoyRegular,
    ConvoyStack,
    CarriedSlot,
}

impl InventoryDestination {
    const fn tag(self) -> u8 {
        match self {
            Self::ConvoyRegular => 1,
            Self::ConvoyStack => 2,
            Self::CarriedSlot => 3,
        }
    }
}

/// Observed initialization state of the target structure.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum ConvoyLayoutState {
    #[default]
    Unknown,
    Uninitialized {
        observed_slots: u16,
    },
    Initialized {
        observed_slots: u16,
    },
    Anomalous {
        observed_slots: u16,
        expected_slots: u16,
    },
}

impl ConvoyLayoutState {
    #[must_use]
    pub const fn is_initialized(&self) -> bool {
        matches!(self, Self::Initialized { .. })
    }

    #[must_use]
    pub const fn observed_slots(&self) -> Option<u16> {
        match self {
            Self::Unknown => None,
            Self::Uninitialized { observed_slots }
            | Self::Initialized { observed_slots }
            | Self::Anomalous { observed_slots, .. } => Some(*observed_slots),
        }
    }
}

/// Structural errors that prevent a topology from expressing a usable rule set.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum TopologyError {
    #[error(
        "stack home for item 0x{item_hash:08X} has ordinal {ordinal} and slot {slot}; expected slot {expected_slot}"
    )]
    InvalidStackHome {
        item_hash: u32,
        ordinal: u16,
        slot: u16,
        expected_slot: u16,
    },
    #[error("stack home ordinal {ordinal}, slot {slot} is assigned more than once")]
    DuplicateStackHome { ordinal: u16, slot: u16 },
    #[error("catalog item 0x{item_hash:08X} has more than one rule")]
    DuplicateItem { item_hash: u32 },
    #[error("stack capacity {capacity} for item 0x{item_hash:08X} is outside 1..={max}")]
    InvalidStackCapacity {
        item_hash: u32,
        capacity: u16,
        max: u16,
    },
}

/// Versioned convoy layout plus item rules.
///
/// The fixed homes are validated independently of item names or translations. An
/// uninitialized, anomalous, or unknown observed count never becomes writable.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConvoyTopology {
    profile: EvidenceProfile,
    regular_slots: u16,
    stack_slots: u16,
    observed_slot_count: Option<u16>,
    homes: Vec<StackHome>,
    rules: BTreeMap<u32, Stackability>,
    material_ids: BTreeSet<String>,
    destinations: BTreeMap<u32, BTreeSet<InventoryDestination>>,
    semantic_kinds: BTreeMap<String, String>,
}

impl ConvoyTopology {
    /// Build the 131072 topology with the canonical 330 fixed homes.
    ///
    /// `item_rules` can be empty while catalog metadata is unavailable. Missing rules
    /// remain unknown; they are never defaulted to stack or regular.
    pub fn try_new_131072(
        profile: EvidenceProfile,
        observed_slot_count: Option<u16>,
        item_rules: impl IntoIterator<Item = (u32, Stackability)>,
    ) -> Result<Self, TopologyError> {
        let homes = Self::standard_homes_131072();
        let mut rules = BTreeMap::new();
        let mut used_homes = BTreeSet::new();

        for (item_hash, rule) in item_rules {
            if rules.insert(item_hash, rule.clone()).is_some() {
                return Err(TopologyError::DuplicateItem { item_hash });
            }
            if let Stackability::Stack { home, capacity } = rule {
                if home.ordinal() >= STACK_SLOTS_131072 {
                    return Err(TopologyError::InvalidStackHome {
                        item_hash,
                        ordinal: home.ordinal(),
                        slot: home.slot(),
                        expected_slot: REGULAR_SLOTS_131072.saturating_add(home.ordinal()),
                    });
                }
                let expected_slot = REGULAR_SLOTS_131072 + home.ordinal();
                if home.slot() != expected_slot {
                    return Err(TopologyError::InvalidStackHome {
                        item_hash,
                        ordinal: home.ordinal(),
                        slot: home.slot(),
                        expected_slot,
                    });
                }
                if !used_homes.insert(home) {
                    return Err(TopologyError::DuplicateStackHome {
                        ordinal: home.ordinal(),
                        slot: home.slot(),
                    });
                }
                if capacity == 0 || capacity > STACK_CAPACITY_131072 {
                    return Err(TopologyError::InvalidStackCapacity {
                        item_hash,
                        capacity,
                        max: STACK_CAPACITY_131072,
                    });
                }
            }
        }

        Ok(Self {
            profile,
            regular_slots: REGULAR_SLOTS_131072,
            stack_slots: STACK_SLOTS_131072,
            observed_slot_count,
            homes,
            rules,
            material_ids: BTreeSet::new(),
            destinations: BTreeMap::new(),
            semantic_kinds: BTreeMap::new(),
        })
    }

    /// An entirely unknown topology. It grants no read or write knowledge.
    #[must_use]
    pub fn unknown() -> Self {
        Self {
            profile: EvidenceProfile::unknown(),
            regular_slots: 0,
            stack_slots: 0,
            observed_slot_count: None,
            homes: Vec::new(),
            rules: BTreeMap::new(),
            material_ids: BTreeSet::new(),
            destinations: BTreeMap::new(),
            semantic_kinds: BTreeMap::new(),
        }
    }

    /// The canonical home sequence: slot `999 + ordinal`.
    #[must_use]
    pub fn standard_homes_131072() -> Vec<StackHome> {
        (0..STACK_SLOTS_131072)
            .map(|ordinal| StackHome::new(ordinal, REGULAR_SLOTS_131072 + ordinal))
            .collect()
    }

    #[must_use]
    pub fn profile(&self) -> &EvidenceProfile {
        &self.profile
    }

    #[must_use]
    pub const fn regular_slots(&self) -> u16 {
        self.regular_slots
    }

    #[must_use]
    pub const fn stack_slots(&self) -> u16 {
        self.stack_slots
    }

    #[must_use]
    pub const fn expected_slots(&self) -> u16 {
        self.regular_slots.saturating_add(self.stack_slots)
    }

    #[must_use]
    pub const fn observed_slot_count(&self) -> Option<u16> {
        self.observed_slot_count
    }

    #[must_use]
    pub fn homes(&self) -> &[StackHome] {
        &self.homes
    }

    #[must_use]
    pub fn stack_home(&self, ordinal: u16) -> Option<StackHome> {
        self.homes.get(usize::from(ordinal)).copied()
    }

    /// Attach language-free material identities to the rule fingerprint.
    ///
    /// Insertion is order-independent; empty and localized display names are not
    /// accepted as material identity.
    #[must_use]
    pub fn with_material_ids(mut self, material_ids: impl IntoIterator<Item = String>) -> Self {
        self.material_ids
            .extend(material_ids.into_iter().filter(|id| !id.trim().is_empty()));
        self
    }

    /// Attach language-free item destinations to the rule fingerprint.
    #[must_use]
    pub fn with_destinations(
        mut self,
        destinations: impl IntoIterator<Item = (u32, InventoryDestination)>,
    ) -> Self {
        for (item_hash, destination) in destinations {
            self.destinations
                .entry(item_hash)
                .or_default()
                .insert(destination);
        }
        self
    }

    /// Attach language-free skill semantic kinds to the rule fingerprint.
    ///
    /// Keys are canonical skill identifiers (for example `SID_...`), never localized
    /// display names.
    #[must_use]
    pub fn with_semantic_kinds(
        mut self,
        semantic_kinds: impl IntoIterator<Item = (String, String)>,
    ) -> Self {
        for (canonical_id, kind) in semantic_kinds {
            if !canonical_id.trim().is_empty() && !kind.trim().is_empty() {
                self.semantic_kinds.insert(canonical_id, kind);
            }
        }
        self
    }

    #[must_use]
    pub fn layout_state(&self) -> ConvoyLayoutState {
        match self.observed_slot_count {
            None => ConvoyLayoutState::Unknown,
            Some(0) => ConvoyLayoutState::Uninitialized { observed_slots: 0 },
            Some(observed_slots) if observed_slots == self.expected_slots() => {
                ConvoyLayoutState::Initialized { observed_slots }
            }
            Some(observed_slots) => ConvoyLayoutState::Anomalous {
                observed_slots,
                expected_slots: self.expected_slots(),
            },
        }
    }

    /// Replace the observed count without changing the declared layout.
    #[must_use]
    pub fn with_observed_slot_count(mut self, observed_slot_count: Option<u16>) -> Self {
        self.observed_slot_count = observed_slot_count;
        self
    }

    /// Resolve one catalog item without using its name or current holder state.
    #[must_use]
    pub fn stackability(&self, item_hash: u32) -> Stackability {
        let Some(unknown_reason) = self.profile_unknown_reason() else {
            if !self.profile.has_rule_evidence() {
                return Stackability::Unknown {
                    reason: StackabilityUnknownReason::UnverifiedProfile,
                };
            }
            return self
                .rules
                .get(&item_hash)
                .cloned()
                .unwrap_or(Stackability::Unknown {
                    reason: StackabilityUnknownReason::MissingCatalogRule,
                });
        };
        Stackability::Unknown {
            reason: unknown_reason,
        }
    }

    fn profile_unknown_reason(&self) -> Option<StackabilityUnknownReason> {
        if self.profile.format_family == FormatFamily::Unknown {
            return Some(StackabilityUnknownReason::UnknownProfile);
        }
        if !self.profile.scope.is_known() {
            return Some(StackabilityUnknownReason::UnknownProfile);
        }
        if self.profile.save_version.is_none() {
            return Some(StackabilityUnknownReason::UnknownSaveVersion);
        }
        if self.profile.codec_version == 0 {
            return Some(StackabilityUnknownReason::UnknownCodecVersion);
        }
        if !self.profile.catalog_fingerprint.is_known() {
            return Some(StackabilityUnknownReason::UnknownCatalogFingerprint);
        }
        if !self.profile.has_complete_identity() {
            return Some(StackabilityUnknownReason::IncompleteProfile);
        }
        let evidence = self.profile.rule_evidence();
        if !evidence.can_expose_rules() {
            return Some(StackabilityUnknownReason::UnverifiedRule);
        }
        None
    }

    #[must_use]
    pub fn scope_capability(&self) -> ScopeCapability {
        let profile_is_unknown = self.profile.is_unknown();
        let family_known = self.profile.format_family != FormatFamily::Unknown;
        let build_known = !self.profile.build.trim().is_empty();
        let scope_known = self.profile.scope.is_known();
        let version_known = self.profile.save_version.is_some();
        let codec_known = self.profile.codec_version != 0;
        let fingerprint_known = self.profile.catalog_fingerprint.is_known();
        let layout = self.layout_state();
        let write_actions = [
            EditAction::Set,
            EditAction::Add,
            EditAction::Replace,
            EditAction::Remove,
            EditAction::Batch,
            EditAction::Repair,
        ];
        let first_unverified_write = write_actions.into_iter().find(|action| {
            !self.profile.validation.can_admit_writes()
                || !self.profile.evidence_for(*action).can_admit_writes()
        });

        let (scope_access, scope_reason) = if profile_is_unknown {
            (CapabilityAccess::Unknown, CapabilityReason::UnknownProfile)
        } else if !family_known {
            (CapabilityAccess::Unknown, CapabilityReason::UnknownFormat)
        } else if !build_known {
            (
                CapabilityAccess::Unknown,
                CapabilityReason::UnsupportedBuild,
            )
        } else if !scope_known {
            (CapabilityAccess::Unknown, CapabilityReason::UnknownScope)
        } else if !version_known {
            (CapabilityAccess::Unknown, CapabilityReason::VersionMismatch)
        } else if !codec_known {
            (CapabilityAccess::Unknown, CapabilityReason::NoCodec)
        } else if !fingerprint_known {
            (
                CapabilityAccess::ReadOnly,
                CapabilityReason::UnknownCatalogFingerprint,
            )
        } else {
            match &layout {
                ConvoyLayoutState::Unknown => {
                    (CapabilityAccess::ReadOnly, CapabilityReason::LayoutUnknown)
                }
                ConvoyLayoutState::Uninitialized { observed_slots } => (
                    CapabilityAccess::ReadOnly,
                    CapabilityReason::Uninitialized {
                        observed_slots: *observed_slots,
                    },
                ),
                ConvoyLayoutState::Anomalous {
                    observed_slots,
                    expected_slots,
                } => (
                    CapabilityAccess::ReadOnly,
                    CapabilityReason::Anomalous {
                        observed_slots: *observed_slots,
                        expected_slots: *expected_slots,
                    },
                ),
                ConvoyLayoutState::Initialized { .. } if first_unverified_write.is_none() => {
                    (CapabilityAccess::Writable, CapabilityReason::Verified)
                }
                ConvoyLayoutState::Initialized { .. } => {
                    let action = first_unverified_write.unwrap_or(EditAction::Set);
                    (
                        CapabilityAccess::ReadOnly,
                        CapabilityReason::EvidenceRequired {
                            action,
                            actual: self.profile.evidence_for(action),
                        },
                    )
                }
            }
        };

        let blocked_reason = scope_reason.clone();
        let actions = EditAction::ALL
            .into_iter()
            .map(|action| {
                let evidence = self.profile.evidence_for(action);
                let (access, reason) = if action == EditAction::Read {
                    if profile_is_unknown {
                        (CapabilityAccess::Unknown, CapabilityReason::UnknownProfile)
                    } else if !build_known {
                        (
                            CapabilityAccess::Unknown,
                            CapabilityReason::UnsupportedBuild,
                        )
                    } else if family_known && scope_known {
                        (CapabilityAccess::Readable, CapabilityReason::Readable)
                    } else if !family_known {
                        (CapabilityAccess::Unknown, CapabilityReason::UnknownFormat)
                    } else {
                        (CapabilityAccess::Unknown, CapabilityReason::UnknownScope)
                    }
                } else if !family_known {
                    (CapabilityAccess::Unknown, CapabilityReason::UnknownFormat)
                } else if !build_known {
                    (
                        CapabilityAccess::Unknown,
                        CapabilityReason::UnsupportedBuild,
                    )
                } else if !scope_known {
                    (CapabilityAccess::Unknown, CapabilityReason::UnknownScope)
                } else if !version_known {
                    (CapabilityAccess::Unknown, CapabilityReason::VersionMismatch)
                } else if !codec_known {
                    (CapabilityAccess::Unknown, CapabilityReason::NoCodec)
                } else if !fingerprint_known {
                    (
                        CapabilityAccess::ReadOnly,
                        CapabilityReason::UnknownCatalogFingerprint,
                    )
                } else if !layout.is_initialized() {
                    (CapabilityAccess::ReadOnly, blocked_reason.clone())
                } else if !self.profile.validation.can_admit_writes() {
                    (
                        CapabilityAccess::ReadOnly,
                        CapabilityReason::EvidenceRequired {
                            action,
                            actual: self.profile.validation,
                        },
                    )
                } else if !evidence.can_admit_writes() {
                    (
                        CapabilityAccess::ReadOnly,
                        CapabilityReason::EvidenceRequired {
                            action,
                            actual: evidence,
                        },
                    )
                } else {
                    (CapabilityAccess::Writable, CapabilityReason::Verified)
                };
                (
                    action,
                    ActionCapability::new(action, access, reason, evidence),
                )
            })
            .collect();

        ScopeCapability {
            scope: self.profile.scope.clone(),
            access: scope_access,
            reason: scope_reason,
            actions,
        }
    }

    /// Digest of the exact topology and item rules. A changed home, cap, rule, or
    /// catalog fingerprint changes this value.
    #[must_use]
    pub fn rule_fingerprint(&self) -> CatalogFingerprint {
        let mut bytes = Vec::new();
        bytes.extend_from_slice(b"fefw.convoy-topology.v2\0");
        bytes.extend_from_slice(b"edr.core.format-profile\0");
        bytes.extend_from_slice(&2u16.to_le_bytes());
        bytes.extend_from_slice(&self.profile.catalog_fingerprint.as_u64().to_le_bytes());
        write_optional_str(&mut bytes, Some(self.profile.build.as_str()));
        match self.profile.save_version {
            Some(version) => {
                bytes.push(1);
                bytes.extend_from_slice(&version.to_le_bytes());
            }
            None => bytes.push(0),
        }
        bytes.push(match self.profile.format_family {
            FormatFamily::Unknown => 0,
            FormatFamily::Transporter999Plus330 => 1,
        });
        bytes.extend_from_slice(&self.profile.codec_version.to_le_bytes());
        bytes.extend_from_slice(&self.profile.scope.canonical_bytes());
        bytes.extend_from_slice(&self.profile.validation.to_fingerprint_tag().to_le_bytes());
        for action in EditAction::ALL {
            bytes.push(action.tag());
            bytes.extend_from_slice(
                &self
                    .profile
                    .evidence_for(action)
                    .to_fingerprint_tag()
                    .to_le_bytes(),
            );
        }
        bytes.extend_from_slice(&self.regular_slots.to_le_bytes());
        bytes.extend_from_slice(&self.stack_slots.to_le_bytes());
        match self.observed_slot_count {
            Some(count) => {
                bytes.push(1);
                bytes.extend_from_slice(&count.to_le_bytes());
            }
            None => bytes.push(0),
        }
        for home in &self.homes {
            bytes.extend_from_slice(&home.ordinal().to_le_bytes());
            bytes.extend_from_slice(&home.slot().to_le_bytes());
        }
        for (item_hash, rule) in &self.rules {
            bytes.extend_from_slice(&item_hash.to_le_bytes());
            match rule {
                Stackability::Regular => bytes.push(1),
                Stackability::Stack { home, capacity } => {
                    bytes.push(2);
                    bytes.extend_from_slice(&home.ordinal().to_le_bytes());
                    bytes.extend_from_slice(&home.slot().to_le_bytes());
                    bytes.extend_from_slice(&capacity.to_le_bytes());
                }
                Stackability::Unknown { reason } => {
                    bytes.push(3);
                    bytes.push(match reason {
                        StackabilityUnknownReason::MissingCatalogRule => 1,
                        StackabilityUnknownReason::UnknownProfile => 2,
                        StackabilityUnknownReason::IncompleteProfile => 3,
                        StackabilityUnknownReason::UnverifiedProfile => 4,
                        StackabilityUnknownReason::UnverifiedRule => 5,
                        StackabilityUnknownReason::UnknownCodecVersion => 6,
                        StackabilityUnknownReason::UnknownSaveVersion => 7,
                        StackabilityUnknownReason::UnknownCatalogFingerprint => 8,
                    });
                }
            }
        }
        bytes.extend_from_slice(&len_u32(self.material_ids.len()).to_le_bytes());
        for material in &self.material_ids {
            write_optional_str(&mut bytes, Some(material));
        }
        bytes.extend_from_slice(&len_u32(self.destinations.len()).to_le_bytes());
        for (item_hash, destinations) in &self.destinations {
            bytes.extend_from_slice(&item_hash.to_le_bytes());
            bytes.extend_from_slice(&len_u32(destinations.len()).to_le_bytes());
            for destination in destinations {
                bytes.push(destination.tag());
            }
        }
        bytes.extend_from_slice(&len_u32(self.semantic_kinds.len()).to_le_bytes());
        for (canonical_id, kind) in &self.semantic_kinds {
            write_optional_str(&mut bytes, Some(canonical_id));
            write_optional_str(&mut bytes, Some(kind));
        }
        CatalogFingerprint::of_canonical_bytes(&bytes)
    }
}

fn len_u32(len: usize) -> u32 {
    u32::try_from(len).unwrap_or(u32::MAX)
}

fn write_optional_str(bytes: &mut Vec<u8>, value: Option<&str>) {
    match value {
        Some(value) => {
            bytes.push(1);
            bytes.extend_from_slice(&len_u32(value.len()).to_le_bytes());
            bytes.extend_from_slice(value.as_bytes());
        }
        None => bytes.push(0),
    }
}

fn fnv1a_64(bytes: &[u8]) -> u64 {
    const BASIS: u64 = 0xCBF2_9CE4_8422_2325;
    const PRIME: u64 = 0x0000_0100_0000_01B3;

    let mut hash = BASIS;
    for byte in bytes {
        hash = (hash ^ u64::from(*byte)).wrapping_mul(PRIME);
    }
    hash
}
