//! Workspace application module: edit intents, sessions, read models, and the save transaction.
//!
//! Workspace identity and coverage vocabulary lives in `fefw_core::domain`; the
//! re-exports below keep the adapter-facing paths stable.

pub mod capabilities;
pub mod changes;
mod discard;
pub mod document;
pub mod editing;
pub mod editor_actions;
pub mod fields;
pub mod intents;
pub mod open;
pub mod operations;
pub mod read_model;
pub mod restore;
pub mod save_transaction;
pub mod session;
pub mod targets;
pub mod validation;
pub mod versions;

pub use changes::{DiscardPreview, DiscardScope, PendingChangeSet, PendingDiff};
pub use coverage::{
    CoveragePolicy, ExcludedObservation, MANAGED_FILES_V2_DESCRIPTION, MANAGED_FILES_V2_POLICY_ID,
    VersionCoverage,
};
pub use document::{DocumentBuffer, DocumentEntry, DocumentRevision, RecordIndex};
pub use editing::{EditIntent, EditResult, StructureChangeInfo};
pub use editor_actions::{
    ActionCapability, CapabilityLevel, CapabilityReason, CollectionFingerprint, EditorAction,
    EditorActionKind, EditorError, EditorIntent, EditorTarget, ExpectedValue, FlagEditorTarget,
    FlagValueState, InventoryContainer, InventoryLocation, NumericEditorTarget, PayloadPath,
    ReadCategory, ScopeId, SlotKey, SupportEditorTarget, TypedInventoryTarget,
    WorkspaceActionError,
};
pub use fefw_core::domain::{coverage, identity};
pub use fields::{
    FieldTarget, NumericBatchOutcome, NumericEdit, NumericEditError, NumericField, NumericSnapshot,
    PreparedNumericEdits, UnitStat,
};
pub use identity::{
    DocumentGeneration, FieldId, FileId, FolderGeneration, OpaqueRecordId, PathKey, ScanGeneration,
    SessionId, WorkspaceId,
};
pub use open::{OpenJob, OpenedWorkspace, SlotInfo};
pub use operations::{EditorOutcome, WorkspaceApplication};
pub use read_model::{
    CarriedItemView, ClassEntryView, ConvoyView, EconomyView, FileCapability, FileSnapshot,
    FlagMapView, FlagOccurrenceView, InventorySlotView, ItemView, MasteryView, PendingChangeView,
    SettingsView, SkillEntryView, SkillListView, SupportPairView, SupportsView, UnitRecordView,
    UnitStatsView, WorkspaceBinding, WorkspaceSnapshot,
};
pub use save_transaction::{
    DiskOutcome, DraftTableGuard, PrepareSave, SaveCompletion, SaveFinished, SaveSnapshot,
    finish_session_save, prepare_session_save,
};
pub use session::WorkspaceSession;
pub use versions::{ExportJob, HistoryDeleteJob};
