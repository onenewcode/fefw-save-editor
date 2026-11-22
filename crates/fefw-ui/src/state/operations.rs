//! AppState operation adapters; the application owns workspace mutation and disk jobs.

use std::path::PathBuf;

use crate::application::history::{VersionId, VersionRecord};
use crate::application::workspace::{
    EditIntent, EditResult, ExportJob, FileId, HistoryDeleteJob, OpenedWorkspace, PrepareSave,
    SaveCompletion, SaveFinished, SaveSnapshot, WorkspaceActionError, WorkspaceApplication,
};
use fefw_core::error::{Result, SaveError};

use crate::state::workspace::AppState;

fn transaction_error(error: WorkspaceActionError) -> SaveError {
    SaveError::Corrupted(error.to_string())
}

impl AppState {
    /// Builds an export job from live state for the given version and destination.
    ///
    /// The adapter claims [`crate::state::WorkspaceOperation::Export`] before dispatching the
    /// job: export reads version objects while a delete may collect them.
    pub fn prepare_export(
        &self,
        version_id: VersionId,
        destination: PathBuf,
        display_name: String,
    ) -> Result<ExportJob> {
        let history = self
            .history_repo
            .as_ref()
            .ok_or_else(|| SaveError::Corrupted("No history repository open".to_string()))?;
        let history_dir = history.history_dir().to_path_buf();
        let workspace_id = self
            .workspace()
            .map(|session| session.workspace_id())
            .ok_or_else(|| SaveError::Corrupted("No active workspace ID".to_string()))?;
        Ok(ExportJob::new(
            history_dir,
            workspace_id,
            version_id,
            destination,
            display_name,
        ))
    }

    /// Builds a delete job from live state, or reports why the workspace is not deletable.
    ///
    /// The adapter claims [`crate::state::WorkspaceOperation::Delete`] before dispatching the
    /// job: deletion collects unreferenced objects, so it must not overlap a save or restore.
    pub fn prepare_history_delete(&self, version_ids: Vec<VersionId>) -> Result<HistoryDeleteJob> {
        let history = self
            .history_repo
            .as_ref()
            .ok_or_else(|| SaveError::Corrupted("No history repository open".to_string()))?;
        let history_dir = history.history_dir().to_path_buf();
        let workspace_id = self
            .workspace()
            .map(|session| session.workspace_id())
            .ok_or_else(|| SaveError::Corrupted("No active workspace ID".to_string()))?;
        Ok(HistoryDeleteJob::new(
            history_dir,
            workspace_id,
            version_ids,
        ))
    }

    /// Installs an opened workspace into `AppState`, replacing the active one atomically.
    pub fn apply_open(&mut self, opened: OpenedWorkspace) {
        self.history_repo = Some(opened.history);
        let application = opened
            .application
            .with_catalog_identities(self.catalog_identity_policy());
        self.current_file_id = first_file_id(&application);
        self.workspace = Some(application);
        self.drafts.clear();
    }

    /// Apply a typed edit intent into the active workspace application.
    pub fn apply_intent(&mut self, intent: EditIntent) -> Result<EditResult> {
        self.refuse_when_busy().map_err(SaveError::Corrupted)?;
        let workspace = self
            .workspace
            .as_mut()
            .ok_or_else(|| SaveError::Corrupted("No active workspace application".to_string()))?;
        Ok(workspace.apply_intent(intent)?)
    }

    /// Builds the save transaction without touching the disk.
    ///
    /// Returns `None` when nothing is pending (identities are reconciled first). The caller
    /// owns the job and decides where to run it: `save_all` runs it inline, the UI runs it on
    /// a blocking worker and applies the result later.
    pub fn prepare_save(&mut self) -> Result<Option<SaveSnapshot>> {
        // Draft settlement must precede plan construction. Never silently omit or erase
        // inputs that have not reached the domain session, even on a clean workspace.
        if !self.drafts.is_empty() {
            return Err(SaveError::Corrupted(
                "unsettled field input must be resolved before saving".to_string(),
            ));
        }
        let history_dir = self
            .history_repo
            .as_ref()
            .map(|history| history.history_dir().to_path_buf());
        let prepared = {
            let workspace = self.workspace.as_mut().ok_or_else(|| {
                SaveError::Corrupted("No active workspace application".to_string())
            })?;
            workspace
                .prepare_save(history_dir.as_deref(), workspace.binding())
                .map_err(transaction_error)?
        };
        match prepared {
            PrepareSave::NoChange { .. } => Ok(None),
            PrepareSave::Saving(snapshot) => Ok(Some(*snapshot)),
        }
    }

    /// Applies a typed save completion to the session, rejecting a stale generation.
    ///
    /// The worker ran against the bytes captured when the job was built. The
    /// application transaction compares its frozen binding (workspace, session, folder
    /// generation, and revision) with the live session and refuses a completion whose
    /// workspace moved on, so a stale result never overwrites the current baselines.
    pub fn apply_save(&mut self, completion: SaveCompletion) -> Result<SaveFinished> {
        self.workspace
            .as_mut()
            .ok_or_else(|| SaveError::Corrupted("No active workspace application".to_string()))?
            .finish_save(completion)
            .map_err(transaction_error)
    }

    /// Execute a full save transaction across all modified documents in the workspace.
    ///
    /// This is the synchronous composition used by tests and by the non-UI adapters.
    /// The editor builds the same snapshot through `prepare_save` and runs `SaveSnapshot::execute`
    /// on a blocking worker before applying the completion with `apply_save`.
    pub fn save_all(&mut self) -> Result<Option<SaveFinished>> {
        self.begin_operation(crate::state::WorkspaceOperation::Save)
            .map_err(SaveError::Corrupted)?;
        let result = (|| {
            let Some(job) = self.prepare_save()? else {
                return Ok(None);
            };
            self.apply_save(job.execute()).map(Some)
        })();
        self.end_operation();
        result
    }

    /// Restore a specific version into the workspace.
    pub fn restore_version(&mut self, version_id: VersionId) -> Result<VersionRecord> {
        self.begin_operation(crate::state::WorkspaceOperation::Restore)
            .map_err(SaveError::Corrupted)?;
        let result = (|| {
            if self.is_dirty() {
                return Err(SaveError::Corrupted(
                "unsettled field inputs or pending changes must be resolved before restoring a version".to_string(),
            ));
            }

            let record = {
                let workspace = self.workspace.as_mut().ok_or_else(|| {
                    SaveError::Corrupted("No active workspace application".to_string())
                })?;
                let history = self.history_repo.as_mut().ok_or_else(|| {
                    SaveError::Corrupted("No history repository open".to_string())
                })?;
                workspace.restore_version(history, version_id)?
            };
            self.current_file_id = self.workspace.as_ref().and_then(first_file_id);
            self.drafts.clear();
            Ok(record)
        })();
        self.end_operation();
        result
    }
}

fn first_file_id(application: &WorkspaceApplication) -> Option<FileId> {
    application
        .documents()
        .iter()
        .find(|document| document.is_domain_editable())
        .map(|document| document.entry().file_id)
        .or_else(|| {
            application
                .documents()
                .first()
                .map(|document| document.entry().file_id)
        })
}
