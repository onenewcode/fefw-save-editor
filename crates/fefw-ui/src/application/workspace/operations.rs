//! Workspace application facade.
//!
//! The facade owns the only `WorkspaceSession` and exposes read-only snapshots
//! plus guarded editor intents backed by format-safety capability checks. UI
//! and CLI adapters can consume these DTOs without importing infrastructure,
//! persistence, history, or capture types.

use crate::application::workspace::document::DocumentRevision;
use crate::application::workspace::editing::{EditIntent, EditResult};
use crate::application::workspace::editor_actions::WorkspaceActionError;
use crate::application::workspace::identity::FileId;
use crate::application::workspace::read_model::{
    FileSnapshot, WorkspaceBinding, WorkspaceSnapshot, project_file, project_workspace,
};
use crate::application::workspace::session::WorkspaceSession;
use fefw_core::domain::convoy_topology::ConvoyTopology;
use fefw_core::error::SaveError;

/// Result of a future admitted editor intent.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum EditorOutcome {
    Committed {
        file_id: FileId,
        document_revision: DocumentRevision,
        session_revision: u64,
    },
    NoChange {
        file_id: FileId,
    },
}

/// Minimal facade that exclusively owns the workspace session.
pub struct WorkspaceApplication {
    pub(crate) session: WorkspaceSession,
    pub(crate) topology: Option<ConvoyTopology>,
}

impl WorkspaceApplication {
    /// Wraps and owns an existing application session.
    #[must_use]
    pub fn from_session(session: WorkspaceSession) -> Self {
        Self {
            session,
            topology: None,
        }
    }

    /// Supplies an immutable, core-owned topology and catalog-rule projection.
    ///
    /// Composition roots may obtain this value from the registered catalog bridge.
    /// The application accepts only the canonical core topology and never imports
    /// assets or bridge types.
    #[must_use]
    pub fn with_topology(mut self, topology: ConvoyTopology) -> Self {
        self.topology = Some(topology);
        self
    }

    /// Consumes the facade and returns the owned workspace session.
    #[must_use]
    pub fn into_session(self) -> WorkspaceSession {
        self.session
    }

    /// Applies an internal [`EditIntent`] directly through the owned session.
    ///
    /// # Errors
    ///
    /// Returns domain or binding errors when the target file or payload check fails.
    pub fn apply_intent(&mut self, intent: EditIntent) -> Result<EditResult, SaveError> {
        self.session.apply_intent(intent)
    }

    /// Returns the current workspace binding.
    #[must_use]
    pub fn binding(&self) -> WorkspaceBinding {
        WorkspaceBinding::from_session(&self.session)
    }

    /// Produces an owned, language-independent snapshot of the whole workspace.
    #[must_use]
    pub fn snapshot(&self) -> WorkspaceSnapshot {
        project_workspace(&self.session, self.topology.as_ref())
    }

    /// Returns one file's read model.
    ///
    /// # Errors
    ///
    /// Returns [`WorkspaceActionError::MissingFile`] when the file is not part of
    /// this session.
    pub fn file_snapshot(&self, file_id: FileId) -> Result<FileSnapshot, WorkspaceActionError> {
        let document = self
            .session
            .get_document(file_id)
            .ok_or(WorkspaceActionError::MissingFile { file_id })?;
        Ok(project_file(
            &self.session,
            document,
            self.topology.as_ref(),
        ))
    }
}
