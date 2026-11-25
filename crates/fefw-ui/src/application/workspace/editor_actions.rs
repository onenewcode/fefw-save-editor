//! Language-independent editor targets, typed actions, and application errors.
//!
//! Every action target carries the complete document binding captured from the
//! workspace session. UI list positions, filtered rows, localized names, and
//! person IDs are not accepted as target identities.

use std::fmt;

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::application::workspace::document::DocumentRevision;
use crate::application::workspace::editing::{DocumentBinding, EditBindingError};
use crate::application::workspace::fields::{NumericEditError, NumericField};
use crate::application::workspace::identity::{FieldId, FileId, OpaqueRecordId};
use crate::application::workspace::read_model::WorkspaceBinding;
pub use fefw_core::domain::convoy_topology::{
    ActionCapability, CapabilityAccess, CapabilityReason, CatalogFingerprint, MemberPath,
    PayloadPath, ScopeId,
};
use fefw_core::domain::convoy_topology::{EditAction, StackHome, Stackability};
use fefw_core::error::SaveError;
use fefw_core::infra::hash::content_sha256;

/// A physical slot identity inside one scoped collection.
///
/// `index` is a collection slot, never a filtered UI row. The scope keeps equal
/// slot numbers in different payloads or containers distinct.
#[derive(Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub struct SlotKey {
    scope: ScopeId,
    index: u32,
}

impl SlotKey {
    pub(crate) fn new(scope: ScopeId, index: u32) -> Self {
        Self { scope, index }
    }

    /// Returns the owning scope.
    #[must_use]
    pub fn scope(&self) -> &ScopeId {
        &self.scope
    }

    /// Returns the physical collection slot index.
    #[must_use]
    pub fn index(&self) -> u32 {
        self.index
    }
}

/// Deterministic fingerprint of an observed collection.
///
/// Variable-length collections use this together with a document revision so an
/// old action cannot be applied after reordering or replacing elements.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
pub struct CollectionFingerprint([u8; 32]);

impl CollectionFingerprint {
    pub(crate) fn from_bytes(bytes: &[u8]) -> Self {
        Self(content_sha256(bytes))
    }

    /// Returns the raw SHA-256 fingerprint.
    #[must_use]
    pub fn bytes(&self) -> [u8; 32] {
        self.0
    }

    /// Returns a lower-case hexadecimal representation for diagnostics.
    #[must_use]
    pub fn to_hex(self) -> String {
        let mut output = String::with_capacity(64);
        for byte in self.0 {
            use std::fmt::Write;
            let _ = write!(output, "{byte:02x}");
        }
        output
    }
}

impl fmt::Display for CollectionFingerprint {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.to_hex())
    }
}

/// Inventory container kind, including topology-verified convoy regions.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum InventoryContainer {
    /// A convoy region whose stackability has not been verified.
    Unknown,
    /// A regular-instance convoy slot.
    ConvoyRegular,
    /// A fixed-home stack convoy slot.
    ConvoyFixedStack {
        home: StackHome,
        capacity: u16,
    },
    UnitCarried,
    Supports,
    Flags,
}

impl InventoryContainer {
    /// Compatibility name for callers that only know the broad convoy container.
    #[allow(non_upper_case_globals)]
    pub const Convoy: Self = Self::Unknown;

    /// Compatibility name for a topology-verified regular convoy target.
    #[allow(non_upper_case_globals)]
    pub const Regular: Self = Self::ConvoyRegular;
}

/// Explicit inventory destination or existing entry.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum InventoryLocation {
    ExistingConvoySlot {
        slot: SlotKey,
        stackability: Stackability,
    },
    AddToConvoySlot {
        destination: SlotKey,
    },
    ExistingCarriedEntry {
        record_id: OpaqueRecordId,
        entry_index: u32,
    },
    AppendCarriedEntry {
        record_id: OpaqueRecordId,
    },
}

/// Fully bound inventory target.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct TypedInventoryTarget {
    binding: DocumentBinding,
    scope: ScopeId,
    container: InventoryContainer,
    location: InventoryLocation,
    home: Option<StackHome>,
    capacity: Option<u16>,
    stackability: Stackability,
    collection_revision: DocumentRevision,
    collection_fingerprint: CollectionFingerprint,
}

#[derive(Clone, Debug)]
pub(crate) struct InventoryTargetMetadata {
    pub home: Option<StackHome>,
    pub capacity: Option<u16>,
    pub stackability: Stackability,
    pub collection_revision: DocumentRevision,
    pub collection_fingerprint: CollectionFingerprint,
}

impl TypedInventoryTarget {
    pub(crate) fn new(
        binding: DocumentBinding,
        scope: ScopeId,
        container: InventoryContainer,
        location: InventoryLocation,
        metadata: InventoryTargetMetadata,
    ) -> Self {
        Self {
            binding,
            scope,
            container,
            location,
            home: metadata.home,
            capacity: metadata.capacity,
            stackability: metadata.stackability,
            collection_revision: metadata.collection_revision,
            collection_fingerprint: metadata.collection_fingerprint,
        }
    }

    /// Returns the complete document binding.
    #[must_use]
    pub fn binding(&self) -> DocumentBinding {
        self.binding
    }

    /// Returns the inventory scope.
    #[must_use]
    pub fn scope(&self) -> &ScopeId {
        &self.scope
    }

    /// Returns the inventory container kind.
    #[must_use]
    pub fn container(&self) -> &InventoryContainer {
        &self.container
    }

    /// Returns the existing entry or add destination.
    #[must_use]
    pub fn location(&self) -> &InventoryLocation {
        &self.location
    }

    /// Returns the fixed stack home when this target is topology-verified.
    #[must_use]
    pub fn home(&self) -> Option<StackHome> {
        self.home
    }

    /// Returns the catalog capacity when this target is topology-verified.
    #[must_use]
    pub fn capacity(&self) -> Option<u16> {
        self.capacity
    }

    /// Returns the observed stackability rule for this target.
    #[must_use]
    pub fn stackability(&self) -> &Stackability {
        &self.stackability
    }

    /// Returns the document revision observed with the collection fingerprint.
    #[must_use]
    pub fn collection_revision(&self) -> DocumentRevision {
        self.collection_revision
    }

    /// Returns the observed collection fingerprint.
    #[must_use]
    pub fn collection_fingerprint(&self) -> CollectionFingerprint {
        self.collection_fingerprint
    }
}

/// Numeric target with an observed starting value.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct NumericEditorTarget {
    binding: DocumentBinding,
    scope: ScopeId,
    field: NumericField,
    record_id: Option<OpaqueRecordId>,
    expected_value: i64,
}

impl NumericEditorTarget {
    pub(crate) fn new(
        binding: DocumentBinding,
        scope: ScopeId,
        field: NumericField,
        record_id: Option<OpaqueRecordId>,
        expected_value: i64,
    ) -> Self {
        Self {
            binding,
            scope,
            field,
            record_id,
            expected_value,
        }
    }

    /// Returns the complete document binding.
    #[must_use]
    pub fn binding(&self) -> DocumentBinding {
        self.binding
    }

    /// Returns the field scope.
    #[must_use]
    pub fn scope(&self) -> &ScopeId {
        &self.scope
    }

    /// Returns the numeric field.
    #[must_use]
    pub fn field(&self) -> NumericField {
        self.field
    }

    /// Returns the stable record target, when the field is record-scoped.
    #[must_use]
    pub fn record_id(&self) -> Option<OpaqueRecordId> {
        self.record_id
    }

    /// Returns the value observed when the target was resolved.
    #[must_use]
    pub fn expected_value(&self) -> i64 {
        self.expected_value
    }
}

/// Flag value representation, including narrow/wide storage width.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct FlagValueState {
    pub is_wide: bool,
    pub value: i32,
}

/// Exact flag occurrence target.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct FlagEditorTarget {
    binding: DocumentBinding,
    scope: ScopeId,
    map_index: u32,
    flag_hash: u32,
    occurrence: u32,
    expected_value: FlagValueState,
}

impl FlagEditorTarget {
    pub(crate) fn new(
        binding: DocumentBinding,
        scope: ScopeId,
        map_index: u32,
        flag_hash: u32,
        occurrence: u32,
        expected_value: FlagValueState,
    ) -> Self {
        Self {
            binding,
            scope,
            map_index,
            flag_hash,
            occurrence,
            expected_value,
        }
    }

    /// Returns the complete document binding.
    #[must_use]
    pub fn binding(&self) -> DocumentBinding {
        self.binding
    }

    /// Returns the flag map scope.
    #[must_use]
    pub fn scope(&self) -> &ScopeId {
        &self.scope
    }

    /// Returns the physical map index.
    #[must_use]
    pub fn map_index(&self) -> u32 {
        self.map_index
    }

    /// Returns the flag hash.
    #[must_use]
    pub fn flag_hash(&self) -> u32 {
        self.flag_hash
    }

    /// Returns the occurrence ordinal within the map for this hash.
    #[must_use]
    pub fn occurrence(&self) -> u32 {
        self.occurrence
    }

    /// Returns the observed value and storage width.
    #[must_use]
    pub fn expected_value(&self) -> FlagValueState {
        self.expected_value
    }
}

/// Exact support-pair target.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct SupportEditorTarget {
    binding: DocumentBinding,
    scope: ScopeId,
    pair_hash: u32,
    expected_points: u32,
    expected_extra: u32,
    collection_revision: DocumentRevision,
    collection_fingerprint: CollectionFingerprint,
}

impl SupportEditorTarget {
    pub(crate) fn new(
        binding: DocumentBinding,
        scope: ScopeId,
        pair_hash: u32,
        expected_points: u32,
        expected_extra: u32,
        collection_revision: DocumentRevision,
        collection_fingerprint: CollectionFingerprint,
    ) -> Self {
        Self {
            binding,
            scope,
            pair_hash,
            expected_points,
            expected_extra,
            collection_revision,
            collection_fingerprint,
        }
    }

    /// Returns the complete document binding.
    #[must_use]
    pub fn binding(&self) -> DocumentBinding {
        self.binding
    }

    /// Returns the support table scope.
    #[must_use]
    pub fn scope(&self) -> &ScopeId {
        &self.scope
    }

    /// Returns the support pair hash.
    #[must_use]
    pub fn pair_hash(&self) -> u32 {
        self.pair_hash
    }

    /// Returns the observed support points.
    #[must_use]
    pub fn expected_points(&self) -> u32 {
        self.expected_points
    }

    /// Returns the observed reserved word that must be preserved.
    #[must_use]
    pub fn expected_extra(&self) -> u32 {
        self.expected_extra
    }

    /// Returns the document revision observed with the support collection.
    #[must_use]
    pub fn collection_revision(&self) -> DocumentRevision {
        self.collection_revision
    }

    /// Returns the fingerprint observed for the complete support collection.
    #[must_use]
    pub fn collection_fingerprint(&self) -> CollectionFingerprint {
        self.collection_fingerprint
    }
}

/// Typed target carried by an editor intent.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum EditorTarget {
    Numeric(NumericEditorTarget),
    Flag(FlagEditorTarget),
    Support(SupportEditorTarget),
    Inventory(TypedInventoryTarget),
}

impl EditorTarget {
    fn binding(&self) -> DocumentBinding {
        match self {
            Self::Numeric(target) => target.binding(),
            Self::Flag(target) => target.binding(),
            Self::Support(target) => target.binding(),
            Self::Inventory(target) => target.binding(),
        }
    }
}

/// Action kind used by capability and error reporting.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
pub enum EditorActionKind {
    Numeric,
    SetFlag,
    SetSupportPoints,
    AddInventoryItem,
    ReplaceInventoryItem,
    RemoveInventoryItem,
}

/// Action payload applied after target validation.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum EditorAction {
    Numeric { value: i64 },
    Flag { value: FlagValueState },
    SupportPoints { points: u32 },
    AddInventoryItem { item_id: u32, quantity: u16 },
    ReplaceInventoryItem { item_id: u32, quantity: u16 },
    RemoveInventoryItem,
}

impl EditorAction {
    pub(crate) fn kind(&self) -> EditorActionKind {
        match self {
            Self::Numeric { .. } => EditorActionKind::Numeric,
            Self::Flag { .. } => EditorActionKind::SetFlag,
            Self::SupportPoints { .. } => EditorActionKind::SetSupportPoints,
            Self::AddInventoryItem { .. } => EditorActionKind::AddInventoryItem,
            Self::ReplaceInventoryItem { .. } => EditorActionKind::ReplaceInventoryItem,
            Self::RemoveInventoryItem => EditorActionKind::RemoveInventoryItem,
        }
    }
}

/// A fully bound action. Fields are private so an adapter cannot submit a value
/// without a target obtained from the application facade.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct EditorIntent {
    target: EditorTarget,
    action: EditorAction,
}

impl EditorIntent {
    /// Creates a numeric edit intent for a resolved field target.
    #[must_use]
    pub fn numeric(target: NumericEditorTarget, value: i64) -> Self {
        Self {
            target: EditorTarget::Numeric(target),
            action: EditorAction::Numeric { value },
        }
    }

    /// Creates an exact flag edit intent.
    #[must_use]
    pub fn set_flag(target: FlagEditorTarget, value: FlagValueState) -> Self {
        Self {
            target: EditorTarget::Flag(target),
            action: EditorAction::Flag { value },
        }
    }

    /// Creates an exact support-points edit intent.
    #[must_use]
    pub fn set_support_points(target: SupportEditorTarget, points: u32) -> Self {
        Self {
            target: EditorTarget::Support(target),
            action: EditorAction::SupportPoints { points },
        }
    }

    /// Creates an inventory add intent for a bound destination.
    #[must_use]
    pub fn add_inventory(target: TypedInventoryTarget, item_id: u32, quantity: u16) -> Self {
        Self {
            target: EditorTarget::Inventory(target),
            action: EditorAction::AddInventoryItem { item_id, quantity },
        }
    }

    /// Creates an inventory replacement intent for an existing entry.
    #[must_use]
    pub fn replace_inventory(target: TypedInventoryTarget, item_id: u32, quantity: u16) -> Self {
        Self {
            target: EditorTarget::Inventory(target),
            action: EditorAction::ReplaceInventoryItem { item_id, quantity },
        }
    }

    /// Creates an inventory removal intent for an existing entry.
    #[must_use]
    pub fn remove_inventory(target: TypedInventoryTarget) -> Self {
        Self {
            target: EditorTarget::Inventory(target),
            action: EditorAction::RemoveInventoryItem,
        }
    }

    /// Returns the complete document binding.
    #[must_use]
    pub fn binding(&self) -> DocumentBinding {
        self.target.binding()
    }

    /// Returns the typed target.
    #[must_use]
    pub fn target(&self) -> &EditorTarget {
        &self.target
    }

    /// Returns the requested action.
    #[must_use]
    pub fn action(&self) -> &EditorAction {
        &self.action
    }

    /// Returns the action kind used in capability and error reporting.
    #[must_use]
    pub fn action_kind(&self) -> EditorActionKind {
        self.action.kind()
    }
}

/// Compatibility alias for the canonical domain capability access enum.
pub type CapabilityLevel = CapabilityAccess;

/// Read-model section that failed to decode.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
pub enum ReadCategory {
    Document,
    Units,
    Skills,
    Inventory,
    Convoy,
    Economy,
    Settings,
    Supports,
    Flags,
}

/// Expected state captured by an editor target.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum ExpectedValue {
    Integer(i64),
    Flag(FlagValueState),
    Absent,
}

/// Structured editor failure with retained target and cause identities.
#[derive(Debug, Error)]
#[non_exhaustive]
pub enum EditorError {
    /// A document binding could not be resolved at all.
    #[error("editor target could not be resolved: {reason}")]
    ResolveBinding {
        #[source]
        reason: EditBindingError,
    },
    /// A complete binding was captured, but the session has moved since.
    #[error("editor target binding is stale: {reason}")]
    StaleBinding {
        binding: DocumentBinding,
        #[source]
        reason: EditBindingError,
    },
    /// A target's value precondition no longer matches.
    #[error(
        "editor target {field_id} changed from {expected:?} to {actual:?}",
        field_id = .field_id
    )]
    ExpectedValueChanged {
        file_id: FileId,
        field_id: FieldId,
        record_id: Option<OpaqueRecordId>,
        expected: ExpectedValue,
        actual: ExpectedValue,
    },
    /// A variable-length collection moved since the target was captured.
    #[error(
        "editor collection changed for {container:?} in {scope:?} for {file_id}: expected {expected_fingerprint}, actual {actual_fingerprint} at revision {document_revision:?}"
    )]
    CollectionChanged {
        file_id: FileId,
        binding: Box<DocumentBinding>,
        scope: Box<ScopeId>,
        container: Option<InventoryContainer>,
        expected_fingerprint: CollectionFingerprint,
        actual_fingerprint: CollectionFingerprint,
        document_revision: DocumentRevision,
        record_id: Option<OpaqueRecordId>,
    },
    /// The target's record no longer exists in the bound document.
    #[error("record {record_id} does not exist in {file_id}")]
    RecordNotFound {
        file_id: FileId,
        record_id: OpaqueRecordId,
    },
    /// The requested state is well-formed but the action is not admitted.
    #[error("editor action {action:?} is not writable")]
    CapabilityDenied {
        action: EditorActionKind,
        capability: ActionCapability,
    },
    /// An inventory action was paired with the wrong destination kind.
    #[error("editor action {action:?} does not match its inventory target")]
    ActionTargetMismatch { action: EditorActionKind },
    /// Numeric target resolution or validation failed.
    #[error(transparent)]
    Numeric(#[from] NumericEditError),
    /// Domain or codec validation failed for the target document.
    #[error("document {file_id} failed editor validation: {source}")]
    Domain {
        file_id: FileId,
        #[source]
        source: SaveError,
    },
}

/// Failure at the workspace application boundary.
#[derive(Debug, Error)]
#[non_exhaustive]
pub enum WorkspaceActionError {
    /// A typed editor failure.
    #[error(transparent)]
    Editor(#[from] EditorError),
    /// The requested file is not part of this session.
    #[error("document {file_id} does not exist in this workspace session")]
    MissingFile { file_id: FileId },
    /// A requested scope is not present in the document.
    #[error("scope {scope:?} does not exist in {file_id}")]
    MissingScope { file_id: FileId, scope: ScopeId },
    /// A requested record is not present in the document.
    #[error("record {record_id} does not exist in {file_id}")]
    MissingRecord {
        file_id: FileId,
        record_id: OpaqueRecordId,
    },
    /// A requested physical slot is not present in the collection.
    #[error("slot {slot:?} does not exist")]
    MissingSlot { slot: SlotKey },
    /// The save draft guard was captured from a different workspace state.
    #[error("workspace draft guard is stale")]
    StaleDraftGuard {
        /// Binding captured by the caller.
        expected: Box<WorkspaceBinding>,
        /// Binding currently owned by the session.
        actual: Box<WorkspaceBinding>,
    },
    /// A transaction completion does not belong to the active operation.
    #[error("save completion does not belong to the active operation")]
    StaleCompletion,
    /// The facade has no history directory to run a transaction against.
    #[error("workspace history directory is not configured")]
    MissingHistoryDir,
    /// Another disk operation owns the workspace for the moment.
    #[error("a workspace {operation} is in progress")]
    Busy { operation: &'static str },
    /// A save transaction failed against the disk.
    #[error("workspace save transaction failed: {source}")]
    Transaction {
        /// Underlying transaction failure.
        #[source]
        source: SaveError,
    },
    /// A save transaction could not roll back and needs pending-save recovery.
    #[error("workspace save transaction requires recovery: {source}")]
    RecoveryRequired {
        /// Underlying transaction failure.
        #[source]
        source: SaveError,
    },
}

impl From<EditBindingError> for WorkspaceActionError {
    fn from(reason: EditBindingError) -> Self {
        Self::Editor(EditorError::ResolveBinding { reason })
    }
}

/// Builds a precise stale-binding reason from two complete bindings.
pub(crate) fn binding_mismatch(
    expected: DocumentBinding,
    actual: DocumentBinding,
) -> EditBindingError {
    if expected.workspace_id() != actual.workspace_id() {
        return EditBindingError::WorkspaceChanged {
            expected: expected.workspace_id(),
            actual: actual.workspace_id(),
        };
    }
    if expected.session_id() != actual.session_id() {
        return EditBindingError::SessionChanged {
            expected: expected.session_id(),
            actual: actual.session_id(),
        };
    }
    if expected.folder_generation() != actual.folder_generation() {
        return EditBindingError::FolderGenerationChanged {
            expected: expected.folder_generation(),
            actual: actual.folder_generation(),
        };
    }
    if expected.document_generation() != actual.document_generation() {
        return EditBindingError::DocumentGenerationChanged {
            file_id: expected.file_id(),
            expected: expected.document_generation(),
            actual: actual.document_generation(),
        };
    }
    EditBindingError::DocumentRevisionChanged {
        file_id: expected.file_id(),
        expected: expected.document_revision(),
        actual: actual.document_revision(),
    }
}

/// Returns the stable scope for a numeric field.
pub(crate) fn numeric_scope(field: NumericField) -> ScopeId {
    match field {
        NumericField::Gold | NumericField::Renown | NumericField::Karma => {
            ScopeId::new(PayloadPath::Main, MemberPath::named(["GameUserData"]))
        }
        NumericField::Difficulty | NumericField::Mode | NumericField::Playthrough => {
            ScopeId::new(PayloadPath::Main, MemberPath::named(["Header"]))
        }
        NumericField::ConvoyQuantity(_) => ScopeId::main_transporter(),
        NumericField::UnitLevel
        | NumericField::UnitExp
        | NumericField::UnitHpCurrent
        | NumericField::UnitStat(_)
        | NumericField::UnitMastery(_) => {
            ScopeId::new(PayloadPath::Main, MemberPath::named(["UnitPool"]))
        }
    }
}

pub(crate) fn domain_action(action: EditorActionKind) -> EditAction {
    match action {
        EditorActionKind::Numeric
        | EditorActionKind::SetFlag
        | EditorActionKind::SetSupportPoints => EditAction::Set,
        EditorActionKind::AddInventoryItem => EditAction::Add,
        EditorActionKind::ReplaceInventoryItem => EditAction::Replace,
        EditorActionKind::RemoveInventoryItem => EditAction::Remove,
    }
}

pub(crate) fn make_capability(
    action: EditAction,
    access: CapabilityAccess,
    reason: CapabilityReason,
) -> ActionCapability {
    ActionCapability::new(action, access, reason)
}
