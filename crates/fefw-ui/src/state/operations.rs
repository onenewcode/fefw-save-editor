//! WorkspaceCoordinator: sequential coordinator for workspace actions, intents, save, restore, export.

use std::path::PathBuf;

use crate::application::history::{VersionId, VersionRecord};
use crate::application::workspace::changes::{DiscardScope, PendingChangeSet};
use crate::application::workspace::editing::{EditIntent, EditResult};
use crate::application::workspace::open::{OpenJob, OpenedWorkspace};
use crate::application::workspace::restore;
use crate::application::workspace::versions::{ExportJob, HistoryDeleteJob};
use crate::application::workspace::{DraftTableGuard, WorkspaceActionError};
use crate::application::workspace::{
    PrepareSave, SaveCompletion, SaveFinished, SaveSnapshot, finish_session_save,
    prepare_session_save,
};
use fefw_core::error::{Result, SaveError};

use crate::state::workspace::AppState;

pub struct WorkspaceCoordinator;

fn transaction_error(error: WorkspaceActionError) -> SaveError {
    SaveError::Corrupted(error.to_string())
}

/// Everything a save needs, owned and free of view handles.
///
/// The engine builds this from live state, hands the frozen snapshot to a blocking
/// worker, and applies the typed completion on the engine thread. All disk and
/// `redb` work happens off-thread inside the application-owned transaction.
pub struct SaveJob {
    snapshot: SaveSnapshot,
}

impl SaveJob {
    /// Runs the application-owned transaction on a blocking thread and returns its typed result.
    #[must_use]
    pub fn execute(self) -> SaveCompletion {
        self.snapshot.execute()
    }

    /// The session revision frozen when this job was prepared.
    #[must_use]
    pub fn generation(&self) -> u64 {
        self.snapshot.generation()
    }
}

impl WorkspaceCoordinator {
    /// Builds an export job from live state for the given version and destination.
    ///
    /// The adapter claims [`crate::state::WorkspaceOperation::Export`] before dispatching the
    /// job: export reads version objects while a delete may collect them.
    pub fn prepare_export(
        state: &AppState,
        version_id: VersionId,
        destination: PathBuf,
        display_name: String,
    ) -> Result<ExportJob> {
        let history = state
            .history_repo
            .as_ref()
            .ok_or_else(|| SaveError::Corrupted("No history repository open".to_string()))?;
        let history_dir = history.history_dir().to_path_buf();
        let workspace_id = state
            .workspace_id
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
    pub fn prepare_history_delete(
        state: &AppState,
        version_ids: Vec<VersionId>,
    ) -> Result<HistoryDeleteJob> {
        let history = state
            .history_repo
            .as_ref()
            .ok_or_else(|| SaveError::Corrupted("No history repository open".to_string()))?;
        let history_dir = history.history_dir().to_path_buf();
        let workspace_id = state
            .workspace_id
            .ok_or_else(|| SaveError::Corrupted("No active workspace ID".to_string()))?;
        Ok(HistoryDeleteJob::new(
            history_dir,
            workspace_id,
            version_ids,
        ))
    }

    /// Installs an opened workspace into `AppState`, replacing the active one atomically.
    pub fn apply_open(state: &mut AppState, opened: OpenedWorkspace) -> Result<()> {
        let first_file_id = opened
            .session
            .documents
            .iter()
            .find(|d| d.is_domain_editable())
            .map(|d| d.entry.file_id)
            .or_else(|| opened.session.documents.first().map(|d| d.entry.file_id));

        state.workspace_root = Some(opened.folder_path.clone());
        state.game_folder = Some(opened.folder_path);
        state.workspace_id = Some(opened.workspace_id);
        state.session_id = Some(opened.session.session_id);
        state.available_slots = opened.slots;
        state.active_slot_idx = state
            .available_slots
            .iter()
            .position(|slot| slot.file_id == first_file_id.map(|id| id.0))
            .unwrap_or(0);
        state.history_repo = Some(opened.history);
        state.session = Some(opened.session);
        state.current_file_id = first_file_id;
        state.drafts.clear();
        state.is_dirty = false;
        state.sync_active_save_file();
        Ok(())
    }

    /// Open a save folder as a managed workspace (synchronous composition of the job).
    pub fn open_folder(state: &mut AppState, folder_path: PathBuf) -> Result<()> {
        let job = OpenJob::new(folder_path, &state.app_dir)?;
        let opened = job.execute()?;
        Self::apply_open(state, opened)
    }

    /// Apply a typed edit intent into the active workspace session.
    pub fn apply_intent(state: &mut AppState, intent: EditIntent) -> Result<EditResult> {
        state.refuse_when_busy().map_err(SaveError::Corrupted)?;
        let sess = state
            .session
            .as_mut()
            .ok_or_else(|| SaveError::Corrupted("No active workspace session".to_string()))?;

        let res = sess.apply_intent(intent)?;
        state.sync_active_save_file();
        state.refresh_toolbar_snapshot();
        Ok(res)
    }

    /// Discard pending changes within a given scope.
    pub fn discard_scope(state: &mut AppState, scope: DiscardScope) -> Result<PendingChangeSet> {
        state.refuse_when_busy().map_err(SaveError::Corrupted)?;
        let sess = state
            .session
            .as_mut()
            .ok_or_else(|| SaveError::Corrupted("No active workspace session".to_string()))?;

        let remaining = sess.discard_pending(scope)?;
        state.sync_active_save_file();
        state.refresh_toolbar_snapshot();
        Ok(remaining)
    }

    /// Builds the save transaction without touching the disk.
    ///
    /// Returns `None` when nothing is pending (identities are reconciled first). The caller
    /// owns the job and decides where to run it: `save_all` runs it inline, the UI runs it on
    /// a blocking worker and applies the result later.
    pub fn prepare_save(state: &mut AppState) -> Result<Option<SaveJob>> {
        // Draft settlement must precede plan construction. Never silently omit or erase
        // inputs that have not reached the domain session, even on a clean workspace.
        if !state.drafts.is_empty() {
            return Err(SaveError::Corrupted(
                "unsettled field input must be resolved before saving".to_string(),
            ));
        }
        let history_dir = state
            .history_repo
            .as_ref()
            .map(|history| history.history_dir().to_path_buf());
        let prepared = {
            let session = state
                .session
                .as_mut()
                .ok_or_else(|| SaveError::Corrupted("No active workspace session".to_string()))?;
            let guard = DraftTableGuard::new(session.binding());
            prepare_session_save(session, history_dir.as_deref(), guard)
                .map_err(transaction_error)?
        };
        match prepared {
            PrepareSave::NoChange { .. } => {
                state.is_dirty = false;
                Ok(None)
            }
            PrepareSave::Saving(snapshot) => Ok(Some(SaveJob {
                snapshot: *snapshot,
            })),
        }
    }

    /// Applies a typed save completion to the session, rejecting a stale generation.
    ///
    /// The worker ran against the bytes captured when the job was built. The
    /// application transaction compares its frozen binding (workspace, session, folder
    /// generation, and revision) with the live session and refuses a completion whose
    /// workspace moved on, so a stale result never overwrites the current baselines.
    pub fn apply_save(state: &mut AppState, completion: SaveCompletion) -> Result<SaveFinished> {
        let finished = {
            let session = state
                .session
                .as_mut()
                .ok_or_else(|| SaveError::Corrupted("No active workspace session".to_string()))?;
            finish_session_save(session, completion).map_err(transaction_error)?
        };
        state.sync_active_save_file();
        state.is_dirty = false;
        Ok(finished)
    }

    /// Execute a full save transaction across all modified documents in the workspace.
    ///
    /// This is the synchronous composition used by tests and by the non-UI adapters.
    /// The editor builds the same job through `prepare_save` and runs `SaveJob::execute`
    /// on a blocking worker before applying the completion with `apply_save`.
    pub fn save_all(state: &mut AppState) -> Result<Option<SaveFinished>> {
        let Some(job) = Self::prepare_save(state)? else {
            return Ok(None);
        };
        let completion = job.execute();
        Self::apply_save(state, completion).map(Some)
    }

    /// Restore a specific version into the workspace.
    pub fn restore_version(state: &mut AppState, version_id: VersionId) -> Result<VersionRecord> {
        if state.is_dirty() {
            return Err(SaveError::Corrupted(
                "unsettled field inputs or pending changes must be resolved before restoring a version".to_string(),
            ));
        }

        let root = state
            .workspace_root
            .as_ref()
            .cloned()
            .ok_or_else(|| SaveError::Corrupted("No active workspace root".to_string()))?;
        let ws_id = state
            .workspace_id
            .ok_or_else(|| SaveError::Corrupted("No active workspace ID".to_string()))?;

        let sess = state
            .session
            .as_mut()
            .ok_or_else(|| SaveError::Corrupted("No active workspace session".to_string()))?;

        let history = state
            .history_repo
            .as_mut()
            .ok_or_else(|| SaveError::Corrupted("No history repository open".to_string()))?;

        let record = restore::restore_workspace(sess, history, &root, ws_id, version_id)?;

        // Reload folder state
        Self::open_folder(state, root)?;

        Ok(record)
    }
}
