//! Workspace open use case.
//!
//! Opening owns the pending-save recovery, the managed-file capture, the first
//! history baseline, and session construction; the adapter only installs the
//! returned session into its own state.

use std::path::{Path, PathBuf};

use crate::application::history::HistoryStore;
use crate::application::storage::history::HistoryRepository;
use crate::application::storage::persist;
use crate::application::storage::workspace_reader::WorkspaceReader;
use crate::application::workspace::coverage::CoveragePolicy;
use crate::application::workspace::identity::{FolderGeneration, SessionId, WorkspaceId};
use crate::application::workspace::session::WorkspaceSession;
use fefw_core::error::{Result, SaveError};

/// A managed save slot projected for the active workspace.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct SlotInfo {
    pub path: PathBuf,
    pub name: String,
    pub is_auto: bool,
    pub has_backup: bool,
    pub mtime: u64,
    /// Workspace document this slot navigates to, when the slot came from a workspace.
    #[serde(default)]
    pub file_id: Option<u64>,
}

/// Everything opening a folder needs, owned and free of view handles.
///
/// `execute` runs recovery, capture and the first-baseline publish on a blocking
/// thread; the adapter installs the returned session into its state.
pub struct OpenJob {
    pub(crate) folder_path: PathBuf,
    pub(crate) workspace_id: WorkspaceId,
    pub(crate) history_dir: PathBuf,
}

/// The result of an off-thread open, ready to install into the app state.
pub struct OpenedWorkspace {
    pub(crate) folder_path: PathBuf,
    pub(crate) workspace_id: WorkspaceId,
    pub(crate) session: WorkspaceSession,
    pub(crate) slots: Vec<SlotInfo>,
    /// The repository the worker already opened; the adapter adopts it instead of
    /// reopening, so the exact handle that recovered and published is the one the
    /// session uses.
    pub(crate) history: HistoryStore,
}

impl OpenJob {
    /// Builds the job for a folder, or rejects a path that is not a directory up front.
    ///
    /// `app_dir` is the running app's own directory: the caller passes the one its
    /// state captured at startup instead of resolving it here, so an app never reads
    /// the process environment after construction.
    pub fn new(folder_path: PathBuf, app_dir: &Path) -> Result<Self> {
        if !folder_path.is_dir() {
            return Err(SaveError::Corrupted(format!(
                "Path is not a directory: {:?}",
                folder_path
            )));
        }
        let workspace_id = WorkspaceId::from_folder_path(&folder_path);
        let history_dir = app_dir.join("history").join(workspace_id.to_string());
        Ok(Self {
            folder_path,
            workspace_id,
            history_dir,
        })
    }

    pub fn folder_path(&self) -> &PathBuf {
        &self.folder_path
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
        let session = WorkspaceSession::from_captured(captured, SessionId::new())?;
        let mut slots = Vec::new();
        for doc in &session.documents {
            slots.push(SlotInfo {
                path: self.folder_path.join(doc.entry.path_key.as_relative_path()),
                name: doc.entry.display_path.clone(),
                is_auto: false,
                has_backup: false,
                mtime: 0,
                file_id: Some(doc.entry.file_id.0),
            });
        }
        Ok(OpenedWorkspace {
            folder_path: self.folder_path,
            workspace_id: self.workspace_id,
            session,
            slots,
            history: HistoryStore::from_repository(history),
        })
    }
}
