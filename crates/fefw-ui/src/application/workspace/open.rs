//! Workspace open use case.
//!
//! Opening owns the pending-save recovery, the managed-file capture, the first
//! history baseline, and application construction; the adapter only installs the
//! returned application into its own state.

use std::path::{Path, PathBuf};

use crate::application::history::HistoryStore;
use crate::application::storage::history::HistoryRepository;
use crate::application::storage::persist;
use crate::application::storage::workspace_reader::WorkspaceReader;
use crate::application::workspace::{
    CoveragePolicy, FolderGeneration, SessionId, WorkspaceApplication, WorkspaceId,
};
use fefw_core::error::{Result, SaveError};

/// Everything opening a folder needs, owned and free of view handles.
///
/// `execute` runs recovery, capture and the first-baseline publish on a blocking
/// thread; the adapter installs the returned application into its state.
pub struct OpenJob {
    pub(crate) folder_path: PathBuf,
    pub(crate) workspace_id: WorkspaceId,
    pub(crate) history_dir: PathBuf,
}

/// The result of an off-thread open, ready to install into the app state.
pub struct OpenedWorkspace {
    pub(crate) application: WorkspaceApplication,
    /// The repository the worker already opened; the adapter adopts it instead of
    /// reopening, so the exact handle that recovered and published is the one the
    /// session uses.
    pub(crate) history: HistoryStore,
}

impl OpenJob {
    /// Builds the job for a folder, or rejects a path that is not a directory up front.
    ///
    /// `history_root` comes from the running editor's fixed application paths.
    /// This use case only selects the workspace subdirectory; it never discovers
    /// platform directories or reads process environment.
    pub fn new(folder_path: PathBuf, history_root: &Path) -> Result<Self> {
        if !folder_path.is_dir() {
            return Err(SaveError::Corrupted(format!(
                "Path is not a directory: {:?}",
                folder_path
            )));
        }
        let workspace_id = WorkspaceId::from_folder_path(&folder_path);
        let history_dir = history_root.join(workspace_id.to_string());
        Ok(Self {
            folder_path,
            workspace_id,
            history_dir,
        })
    }

    /// Runs recovery, capture and the baseline publish on a blocking thread.
    pub fn execute(self) -> Result<OpenedWorkspace> {
        let policy = CoveragePolicy::managed_files_v2();
        let reader = WorkspaceReader::with_default_config();
        let mut history = HistoryRepository::open(&self.history_dir, self.workspace_id)?;
        persist::recover_pending(&self.folder_path, &history)?;
        let captured = reader.capture_workspace(
            &self.folder_path,
            self.workspace_id,
            FolderGeneration::initial(),
            &policy,
        )?;
        if captured.files.is_empty() {
            return Err(SaveError::Corrupted(
                "the directory contains no managed files".to_string(),
            ));
        }
        if history.list_versions()?.is_empty() {
            history.publish_initial_baseline(&captured.files)?;
        }
        let application = WorkspaceApplication::from_captured(captured, SessionId::new())?;
        Ok(OpenedWorkspace {
            application,
            history: HistoryStore::from_repository(history),
        })
    }
}
