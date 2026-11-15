//! Workspace application module: identity, coverage policies, edit intents, and session states.

pub mod changes;
pub mod coverage;
mod discard;
pub mod document;
pub mod editing;
pub mod fields;
pub mod identity;
pub mod session;

pub use changes::{DiscardPreview, DiscardScope, PendingChangeSet, PendingDiff};
pub use coverage::{
    CoveragePolicy, ExcludedObservation, MANAGED_FILES_V2_DESCRIPTION, MANAGED_FILES_V2_POLICY_ID,
    VersionCoverage,
};
pub use document::{DocumentBuffer, DocumentEntry, DocumentRevision, RecordIndex};
pub use editing::{EditIntent, EditResult, StructureChangeInfo};
pub use fields::{
    FieldTarget, NumericBatchOutcome, NumericEdit, NumericEditError, NumericField, NumericSnapshot,
    PreparedNumericEdits, UnitStat,
};
pub use identity::{
    DocumentGeneration, FieldId, FileId, FolderGeneration, OpaqueRecordId, PathKey, ScanGeneration,
    SessionId, WorkspaceId,
};
pub use session::{CompositeFreezeToken, WorkspaceSession};
