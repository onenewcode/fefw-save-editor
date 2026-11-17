//! History storage repository: redb catalog and content-addressed immutable objects.

pub mod annotation;
pub mod catalog;
pub mod objects;
pub mod version;

use std::fs::{File, OpenOptions};
use std::path::{Path, PathBuf};
use uuid::Uuid;

use crate::app::workspace::coverage::{CoveragePolicy, ExcludedObservation};
use crate::app::workspace::identity::{PathKey, WorkspaceId};
use crate::error::Result;
use crate::infra::history::annotation::AnnotationResult;
use crate::infra::history::catalog::HistoryCatalog;
use crate::infra::history::objects::ObjectStore;
use crate::infra::history::version::{
    RestorePathResult, VersionComparison, VersionId, VersionRecord, VersionSourceKind,
};
use crate::infra::workspace_reader::CapturedFile;

/// Complete history repository managing version metadata and immutable content objects.
pub struct HistoryRepository {
    workspace_id: WorkspaceId,
    history_dir: PathBuf,
    catalog: HistoryCatalog,
    objects: ObjectStore,
}

impl HistoryRepository {
    /// Open or initialize a history repository for a workspace.
    pub fn open(history_dir: impl AsRef<Path>, workspace_id: WorkspaceId) -> Result<Self> {
        let root = history_dir.as_ref().to_path_buf();
        std::fs::create_dir_all(&root)?;
        let _writer = acquire_history_write_lock(&root)?;

        let db_path = root.join("catalog.redb");
        let mut catalog = HistoryCatalog::open(&db_path)?;
        catalog.register_workspace(workspace_id, &format!("Workspace {}", workspace_id))?;

        let objects = ObjectStore::new(&root)?;

        Ok(Self {
            workspace_id,
            history_dir: root,
            catalog,
            objects,
        })
    }

    pub fn workspace_id(&self) -> WorkspaceId {
        self.workspace_id
    }

    pub fn history_dir(&self) -> &Path {
        &self.history_dir
    }

    /// Publish the initial baseline version atomically.
    pub fn publish_initial_baseline(
        &mut self,
        tx_id: Uuid,
        files: &[CapturedFile],
        excluded: &[ExcludedObservation],
        policy: &CoveragePolicy,
    ) -> Result<VersionRecord> {
        let _writer = acquire_history_write_lock(&self.history_dir)?;
        // 1. Store all file contents into immutable object store
        for f in files {
            self.objects.store_object(&f.bytes)?;
        }

        // 2. Publish in redb catalog
        self.catalog
            .publish_initial_baseline(self.workspace_id, tx_id, files, excluded, policy)
    }

    /// Publish a regular save, external observation, or restore version.
    #[allow(clippy::too_many_arguments)]
    pub fn publish_version(
        &mut self,
        tx_id: Uuid,
        plan_hash: [u8; 32],
        source_kind: VersionSourceKind,
        files: &[CapturedFile],
        excluded: &[ExcludedObservation],
        policy: &CoveragePolicy,
        restore_source_id: Option<VersionId>,
    ) -> Result<VersionRecord> {
        let _writer = acquire_history_write_lock(&self.history_dir)?;
        // 1. Store new or changed file contents into immutable object store
        for f in files {
            self.objects.store_object(&f.bytes)?;
        }

        // 2. Publish in redb catalog
        self.catalog.publish_version(
            self.workspace_id,
            tx_id,
            plan_hash,
            source_kind,
            files,
            excluded,
            policy,
            restore_source_id,
        )
    }

    /// List all versions in this workspace.
    pub fn list_versions(&self, include_trash: bool) -> Result<Vec<VersionRecord>> {
        self.catalog.list_versions(self.workspace_id, include_trash)
    }

    /// Retrieve a single version record.
    pub fn get_version(&self, version_id: VersionId) -> Result<Option<VersionRecord>> {
        self.catalog.get_version(version_id)
    }

    /// Check whether a tx_id has a committed operation in the redb catalog.
    pub fn get_committed_operation(&self, tx_id: Uuid) -> Result<Option<([u8; 32], VersionId)>> {
        self.catalog.get_committed_operation(tx_id)
    }

    /// Compare two versions. Both versions must belong to this workspace!
    pub fn compare_versions(
        &self,
        left_id: VersionId,
        right_id: VersionId,
    ) -> Result<VersionComparison> {
        self.catalog.compare_versions(left_id, right_id)
    }

    /// Query restore source for given paths in a version.
    pub fn query_restore_source(
        &self,
        version_id: VersionId,
        paths: &[PathKey],
    ) -> Result<Vec<RestorePathResult>> {
        self.catalog.query_restore_source(version_id, paths)
    }

    /// Read file content bytes from object store.
    pub fn read_file_bytes(&self, content_sha256: &[u8; 32]) -> Result<Vec<u8>> {
        self.objects.read_object(content_sha256)
    }

    /// Store raw file bytes into immutable object store.
    pub fn store_object(&mut self, bytes: &[u8]) -> Result<([u8; 32], u64)> {
        let _writer = acquire_history_write_lock(&self.history_dir)?;
        self.objects.store_object(bytes)
    }

    /// Retrieve canonical manifest entries for a manifest hash.
    pub fn get_manifest_entries(
        &self,
        manifest_hash: &[u8; 32],
    ) -> Result<Vec<crate::infra::workspace_reader::CanonicalManifestEntry>> {
        self.catalog.get_manifest_entries(manifest_hash)
    }

    /// Update an annotation note on a version.
    pub fn update_annotation(
        &mut self,
        version_id: VersionId,
        op_id: &str,
        expected_revision: u32,
        new_note: &str,
    ) -> Result<AnnotationResult> {
        self.catalog.update_annotation(
            self.workspace_id,
            version_id,
            op_id,
            expected_revision,
            new_note,
        )
    }

    /// Move versions to trash.
    pub fn move_to_trash(&mut self, version_ids: &[VersionId]) -> Result<()> {
        self.catalog.move_to_trash(self.workspace_id, version_ids)
    }

    /// Restore versions from trash.
    pub fn restore_from_trash(&mut self, version_ids: &[VersionId]) -> Result<()> {
        self.catalog
            .restore_from_trash(self.workspace_id, version_ids)
    }

    /// Purge versions permanently.
    pub fn purge_versions(&mut self, purge_set: &[VersionId]) -> Result<()> {
        self.catalog.purge_versions(self.workspace_id, purge_set)
    }

    /// Perform physical garbage collection on items in gc_queue.
    pub fn run_gc(&mut self) -> Result<usize> {
        let _writer = acquire_history_write_lock(&self.history_dir)?;
        let items = self.catalog.get_gc_queue_items()?;
        let mut count = 0;
        for (sha256, token) in items {
            if self
                .catalog
                .collect_gc_item(&self.objects, &sha256, &token)?
            {
                count += 1;
            }
        }
        Ok(count)
    }

    pub fn add_task_pin(
        &mut self,
        task_id: &str,
        version_id: Option<VersionId>,
        manifest_hash: Option<[u8; 32]>,
        content_sha256: Option<[u8; 32]>,
    ) -> Result<()> {
        let _writer = acquire_history_write_lock(&self.history_dir)?;
        self.catalog
            .add_task_pin(task_id, version_id, manifest_hash, content_sha256)
    }

    pub fn clear_task_pins(&mut self) -> Result<()> {
        let _writer = acquire_history_write_lock(&self.history_dir)?;
        self.catalog.clear_task_pins()
    }

    pub fn annotation_counts(&self) -> Result<(i64, i64, i64)> {
        self.catalog.annotation_counts(self.workspace_id)
    }
}

/// Keep object publication and physical collection mutually exclusive across repositories.
/// The owned file releases the operating-system lock on every return path.
fn acquire_history_write_lock(history_dir: &Path) -> Result<File> {
    let lock = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(history_dir.join(".history-write.lock"))?;
    lock.lock()?;
    Ok(lock)
}
