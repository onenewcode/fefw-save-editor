//! Stable document identity captured for a deferred record edit.

use super::AppState;
use crate::application::workspace::{
    DocumentBinding, DocumentGeneration, DocumentRevision, FileId, FolderGeneration,
    OpaqueRecordId, SessionId, WorkspaceId,
};

/// Complete identity used to reject an edit prepared against an older record position.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct RecordBinding {
    document: DocumentBinding,
    record_id: OpaqueRecordId,
}

impl RecordBinding {
    /// Constructs the complete observed binding used by record interaction contracts.
    #[must_use]
    pub fn from_observed(
        workspace_id: WorkspaceId,
        session_id: SessionId,
        folder_generation: FolderGeneration,
        file_id: FileId,
        document_generation: DocumentGeneration,
        document_revision: DocumentRevision,
        record_id: OpaqueRecordId,
    ) -> Self {
        Self {
            document: DocumentBinding::from_observed(
                workspace_id,
                session_id,
                folder_generation,
                file_id,
                document_generation,
                document_revision,
            ),
            record_id,
        }
    }

    /// Returns the stable identity of the edited unit record.
    #[must_use]
    pub const fn record_id(self) -> OpaqueRecordId {
        self.record_id
    }

    /// Captures the current document binding if `record_id` still sits at `unit_idx`.
    #[must_use]
    pub fn capture(state: &AppState, unit_idx: usize, record_id: OpaqueRecordId) -> Option<Self> {
        let file_id = state.current_file_id?;
        let session = state.workspace()?;
        let binding = session.document_binding(file_id).ok()?;
        if session.document(file_id)?.record_position(record_id)? != unit_idx {
            return None;
        }
        Some(Self {
            document: binding,
            record_id,
        })
    }

    /// Whether this binding still names the same live document and record.
    #[must_use]
    pub fn is_current(&self, state: &AppState) -> bool {
        let Some(session) = state.workspace() else {
            return false;
        };
        let Ok(current) = session.document_binding(self.document.file_id()) else {
            return false;
        };
        current == self.document
            && session
                .document(self.document.file_id())
                .and_then(|document| document.record_position(self.record_id))
                .is_some()
    }
}
