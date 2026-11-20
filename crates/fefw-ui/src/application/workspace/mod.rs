//! Workspace application contracts.
//!
//! Implementation modules are private. Adapters consume the live application,
//! edit intents, read models, history jobs and save transactions through this
//! single re-export surface.

mod application;
mod capabilities;
mod catalog_identity;
mod changes;
mod discard;
mod document;
mod editing;
mod editor_actions;
mod fields;
mod intents;
mod open;
mod read_model;
mod restore;
mod save_transaction;
mod targets;
mod validation;
mod versions;

pub use fefw_core::domain::convoy_topology::{
    ActionCapability, CapabilityAccess, CapabilityReason, CatalogFingerprint, MemberPath,
    PayloadPath, ScopeId,
};
pub use fefw_core::domain::identity::{
    DocumentGeneration, FieldId, FileId, FolderGeneration, OpaqueRecordId, PathKey, ScanGeneration,
    SessionId, WorkspaceId,
};

pub use application::WorkspaceApplication;
pub use catalog_identity::CatalogIdentityPolicy;
pub use changes::{DiscardPreview, DiscardScope, PendingChangeSet, PendingDiff};
pub(crate) use document::RecordIndex;
pub use document::{DocumentBuffer, DocumentEntry, DocumentRevision};
pub use editing::{
    BoundEditError, BoundEditIntent, DocumentBinding, EditBindingError, EditIntent, EditResult,
    StructureChangeInfo,
};
pub use editor_actions::{
    CollectionFingerprint, EditorAction, EditorActionKind, EditorError, EditorIntent, EditorTarget,
    ExpectedValue, FlagEditorTarget, FlagValueState, InventoryContainer, InventoryLocation,
    NumericEditorTarget, ReadCategory, SlotKey, SupportEditorTarget, TypedInventoryTarget,
    WorkspaceActionError,
};
pub use fefw_core::domain::coverage::{
    CoveragePolicy, ExcludedObservation, MANAGED_FILES_V2_DESCRIPTION, MANAGED_FILES_V2_POLICY_ID,
    VersionCoverage,
};
pub use fields::{
    FieldTarget, NumericBatchOutcome, NumericEdit, NumericEditError, NumericField, NumericSnapshot,
    PreparedNumericEdits, UnitStat,
};
pub use intents::EditorOutcome;
pub use open::{OpenJob, OpenedWorkspace};
pub use read_model::{
    CarriedItemView, ClassEntryView, ConvoyView, EconomyView, FileCapability, FileSnapshot,
    FlagMapView, FlagOccurrenceView, InventorySlotView, ItemView, MasteryView, PendingChangeView,
    SettingsView, SkillEntryView, SkillListView, SupportPairView, SupportsView, UnitRecordView,
    UnitStatsView, WorkspaceBinding, WorkspaceSnapshot,
};
pub(crate) use read_model::{
    convoy_fingerprint, items_fingerprint, project_file, supports_fingerprint,
};
pub use save_transaction::{DiskOutcome, PrepareSave, SaveCompletion, SaveFinished, SaveSnapshot};
pub use versions::{ExportJob, HistoryDeleteJob};
