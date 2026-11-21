//! Read-side history facade for adapters.
//!
//! Adapters list, compare, read, delete, and export committed versions through
//! [`HistoryStore`] and the version vocabulary re-exported here; they never open
//! the `redb` repository or name infrastructure handle types directly.

use std::path::Path;

use crate::application::storage::history::HistoryRepository;
use fefw_core::error::Result;

pub use crate::application::storage::history::version::{
    FileDiffStatus, VersionComparison, VersionComparisonEntry, VersionFileEntry, VersionId,
    VersionRecord, VersionSourceKind,
};

/// Committed-version store used by the adapter.
pub struct HistoryStore {
    repository: HistoryRepository,
}

impl HistoryStore {
    /// Wraps a repository the application layer already opened.
    pub(crate) fn from_repository(repository: HistoryRepository) -> Self {
        Self { repository }
    }

    /// Returns the directory holding this workspace's `history.redb`.
    pub fn history_dir(&self) -> &Path {
        self.repository.history_dir()
    }

    /// Lists committed versions.
    ///
    /// # Errors
    ///
    /// Returns a database read error.
    pub fn list_versions(&self) -> Result<Vec<VersionRecord>> {
        self.repository.list_versions()
    }

    /// Loads one committed version.
    ///
    /// # Errors
    ///
    /// Returns a database read error.
    pub fn get_version(&self, version_id: VersionId) -> Result<Option<VersionRecord>> {
        self.repository.get_version(version_id)
    }

    /// Compares two committed versions.
    ///
    /// # Errors
    ///
    /// Returns a missing-version or database read error.
    pub fn compare_versions(
        &self,
        left_id: VersionId,
        right_id: VersionId,
    ) -> Result<VersionComparison> {
        self.repository.compare_versions(left_id, right_id)
    }

    /// Reads the bytes of one content-addressed object.
    ///
    /// # Errors
    ///
    /// Returns a missing-object or I/O error.
    pub fn read_file_bytes(&self, content_sha256: &[u8; 32]) -> Result<Vec<u8>> {
        self.repository.read_file_bytes(content_sha256)
    }

    /// Deletes committed versions and garbage-collects their objects.
    ///
    /// # Errors
    ///
    /// Returns a database write error.
    pub fn delete_versions(&mut self, version_ids: &[VersionId]) -> Result<usize> {
        self.repository.delete_versions(version_ids)
    }

    /// Mutably borrows the underlying repository for an application use case.
    pub(crate) fn repository_mut(&mut self) -> &mut HistoryRepository {
        &mut self.repository
    }
}
