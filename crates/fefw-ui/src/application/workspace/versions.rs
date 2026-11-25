//! Version-history use cases: delete a committed version, export a version package.
//!
//! Both run the disk/redb work on the adapter's blocking worker; the jobs carry only
//! owned inputs so they stay `Send` and free of view handles.

use std::path::PathBuf;

use crate::application::history::VersionId;
use crate::application::storage::export::ExportCoordinator;
use crate::application::storage::history::HistoryRepository;
use crate::application::workspace::identity::WorkspaceId;
use fefw_core::error::Result;

/// A history write (version deletion) with owned inputs, runnable on a blocking thread.
///
/// Deletion rewrites the `redb` tables and garbage-collects objects; doing it inside the
/// engine turn stalls every frame. The job carries the directory and workspace id so the
/// worker opens the same repository the engine holds (shared registry) and reports a plain
/// count the engine installs.
pub struct HistoryDeleteJob {
    history_dir: PathBuf,
    workspace_id: WorkspaceId,
    version_ids: Vec<VersionId>,
}

impl HistoryDeleteJob {
    pub fn new(
        history_dir: PathBuf,
        workspace_id: WorkspaceId,
        version_ids: Vec<VersionId>,
    ) -> Self {
        Self {
            history_dir,
            workspace_id,
            version_ids,
        }
    }

    pub fn execute(self) -> Result<usize> {
        let mut history = HistoryRepository::open(&self.history_dir, self.workspace_id)?;
        history.delete_versions(&self.version_ids)
    }
}

/// A version export with owned inputs, runnable on a blocking thread.
///
/// Export reads the version's objects and writes a package directory; large workspaces make
/// that a real disk cost, so it runs off the engine turn and returns just the package path.
pub struct ExportJob {
    history_dir: PathBuf,
    workspace_id: WorkspaceId,
    version_id: VersionId,
    destination: PathBuf,
    display_name: String,
}

impl ExportJob {
    pub fn new(
        history_dir: PathBuf,
        workspace_id: WorkspaceId,
        version_id: VersionId,
        destination: PathBuf,
        display_name: String,
    ) -> Self {
        Self {
            history_dir,
            workspace_id,
            version_id,
            destination,
            display_name,
        }
    }

    pub fn execute(self) -> Result<PathBuf> {
        let history = HistoryRepository::open(&self.history_dir, self.workspace_id)?;
        let package = ExportCoordinator::export_version(
            &history,
            self.version_id,
            &self.destination,
            &self.display_name,
        )?;
        Ok(package.package_root)
    }
}
