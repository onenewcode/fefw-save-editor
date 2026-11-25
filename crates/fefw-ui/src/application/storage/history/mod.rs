//! Version history: a two-table redb catalog and content-addressed immutable objects.

pub mod objects;
pub mod version;

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, Weak};
use std::time::{SystemTime, UNIX_EPOCH};

use redb::{Database, ReadableDatabase, ReadableTable, TableDefinition};

use crate::application::storage::history::objects::ObjectStore;
use crate::application::storage::history::version::{
    FileDiffStatus, VersionComparison, VersionComparisonEntry, VersionFileEntry, VersionId,
    VersionRecord, VersionSourceKind,
};
use crate::application::storage::workspace_reader::{
    CapturedFile, compute_canonical_manifest_hash,
};
use fefw_core::domain::identity::{PathKey, WorkspaceId};
use fefw_core::error::{Result, SaveError};

/// Current on-disk schema. Any other value rebuilds an empty database.
const SCHEMA: u64 = 1;
/// New database file name; the old `catalog.redb` engine is never read.
const DB_FILE: &str = "history.redb";
const LEGACY_DB_FILE: &str = "catalog.redb";
const TABLE_META: TableDefinition<&str, u64> = TableDefinition::new("meta");
const TABLE_VERSIONS: TableDefinition<&str, &[u8]> = TableDefinition::new("versions");
const META_SCHEMA: &str = "schema";
const META_NEXT_DISPLAY_NUMBER: &str = "next_display_number";

/// Version history repository for one workspace.
pub struct HistoryRepository {
    workspace_id: WorkspaceId,
    history_dir: PathBuf,
    db: Arc<Database>,
    objects: ObjectStore,
}

/// Process-wide registry so several repositories can share one workspace database handle.
/// redb takes an exclusive file lock per open handle, so a second open of the same file must
/// reuse the first handle instead of creating a competing one.
static DB_REGISTRY: Mutex<Option<HashMap<PathBuf, Weak<Database>>>> = Mutex::new(None);

impl HistoryRepository {
    /// Opens (or rebuilds) the history database for a workspace.
    ///
    /// A missing or mismatched schema marker rebuilds an empty database: this project keeps
    /// no compatibility path for older history layouts.
    pub fn open(history_dir: impl AsRef<Path>, workspace_id: WorkspaceId) -> Result<Self> {
        let root = history_dir.as_ref().to_path_buf();
        fs::create_dir_all(&root)?;
        // The previous engine's database is never read; drop it so a workspace only has one.
        let _ = fs::remove_file(root.join(LEGACY_DB_FILE));

        let db_path = canonical_db_path(&root.join(DB_FILE));
        let db = open_shared(&db_path)?;
        match read_meta(&db, META_SCHEMA)? {
            Some(SCHEMA) => {}
            Some(_) => {
                drop(db);
                let db = rebuild(&db_path)?;
                return Self::from_database(root, workspace_id, db);
            }
            None => ensure_schema(&db)?,
        }

        Self::from_database(root, workspace_id, db)
    }

    fn from_database(root: PathBuf, workspace_id: WorkspaceId, db: Arc<Database>) -> Result<Self> {
        let objects = ObjectStore::new(&root)?;
        Ok(Self {
            workspace_id,
            history_dir: root,
            db,
            objects,
        })
    }

    pub fn workspace_id(&self) -> WorkspaceId {
        self.workspace_id
    }

    pub fn history_dir(&self) -> &Path {
        &self.history_dir
    }

    /// Publishes the first version of a workspace.
    pub fn publish_initial_baseline(&mut self, files: &[CapturedFile]) -> Result<VersionRecord> {
        self.publish(VersionSourceKind::InitialBaseline, files, None, None)
    }

    /// Publishes a save or restore version.
    ///
    /// `tx_id` is the save-transaction id recorded with the version so recovery can tell a
    /// committed transaction from an interrupted one.
    pub fn publish_version(
        &mut self,
        source_kind: VersionSourceKind,
        files: &[CapturedFile],
        restore_source_id: Option<VersionId>,
        tx_id: Option<u64>,
    ) -> Result<VersionRecord> {
        self.publish(source_kind, files, restore_source_id, tx_id)
    }

    fn publish(
        &mut self,
        source_kind: VersionSourceKind,
        files: &[CapturedFile],
        restore_source_id: Option<VersionId>,
        tx_id: Option<u64>,
    ) -> Result<VersionRecord> {
        // Derive each version entry from the object actually stored, so the recorded digest
        // and length always identify the bytes in the content-addressed store rather than a
        // caller-declared value.
        let mut version_files = Vec::with_capacity(files.len());
        for file in files {
            let (content_sha256, byte_len) = self.objects.store_object(&file.bytes)?;
            version_files.push(VersionFileEntry {
                path_key: file.path_key.clone(),
                display_path: file.display_path.clone(),
                content_sha256,
                byte_len,
            });
        }

        let manifest_hash = compute_canonical_manifest_hash(files);
        let created_at = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|elapsed| elapsed.as_secs())
            .unwrap_or(0);

        let write = self.db.begin_write().map_err(db_err)?;
        let (display_number, previous_version_id) = {
            let meta = write.open_table(TABLE_META).map_err(db_err)?;
            let next = meta
                .get(META_NEXT_DISPLAY_NUMBER)
                .map_err(db_err)?
                .map(|value| value.value())
                .unwrap_or(1);
            drop(meta);

            let versions = write.open_table(TABLE_VERSIONS).map_err(db_err)?;
            let mut latest: Option<(u32, VersionId)> = None;
            for entry in versions.iter().map_err(db_err)? {
                let (_, value) = entry.map_err(db_err)?;
                let record: VersionRecord =
                    serde_json::from_slice(value.value()).map_err(json_err)?;
                if latest.is_none_or(|(number, _)| record.display_number > number) {
                    latest = Some((record.display_number, record.version_id));
                }
            }
            (next, latest.map(|(_, id)| id))
        };

        let record = VersionRecord {
            version_id: VersionId::new(),
            workspace_id: self.workspace_id,
            display_number: display_number as u32,
            source_kind,
            created_at,
            manifest_hash,
            previous_version_id,
            restore_source_version_id: restore_source_id,
            tx_id,
            files: version_files,
        };

        {
            let mut versions = write.open_table(TABLE_VERSIONS).map_err(db_err)?;
            let key = record.version_id.to_string();
            let value = serde_json::to_vec(&record).map_err(json_err)?;
            versions
                .insert(key.as_str(), value.as_slice())
                .map_err(db_err)?;
            drop(versions);

            let mut meta = write.open_table(TABLE_META).map_err(db_err)?;
            meta.insert(META_NEXT_DISPLAY_NUMBER, display_number + 1)
                .map_err(db_err)?;
        }
        write.commit().map_err(db_err)?;

        Ok(record)
    }

    /// Returns the version produced by save/restore transaction `tx_id`, if it committed.
    pub fn version_for_tx(&self, tx_id: u64) -> Result<Option<VersionRecord>> {
        let read = self.db.begin_read().map_err(db_err)?;
        let versions = match read.open_table(TABLE_VERSIONS) {
            Ok(versions) => versions,
            Err(redb::TableError::TableDoesNotExist(_)) => return Ok(None),
            Err(error) => return Err(db_err(error)),
        };
        for entry in versions.iter().map_err(db_err)? {
            let (_, value) = entry.map_err(db_err)?;
            let record: VersionRecord = serde_json::from_slice(value.value()).map_err(json_err)?;
            if record.tx_id == Some(tx_id) {
                return Ok(Some(record));
            }
        }
        Ok(None)
    }

    /// Lists every version ordered by display number.
    pub fn list_versions(&self) -> Result<Vec<VersionRecord>> {
        let read = self.db.begin_read().map_err(db_err)?;
        let versions = match read.open_table(TABLE_VERSIONS) {
            Ok(versions) => versions,
            Err(redb::TableError::TableDoesNotExist(_)) => return Ok(Vec::new()),
            Err(error) => return Err(db_err(error)),
        };
        let mut records: Vec<VersionRecord> = Vec::new();
        for entry in versions.iter().map_err(db_err)? {
            let (_, value) = entry.map_err(db_err)?;
            records.push(serde_json::from_slice(value.value()).map_err(json_err)?);
        }
        records.sort_by_key(|record: &VersionRecord| std::cmp::Reverse(record.display_number));
        Ok(records)
    }

    /// Retrieves a single version record.
    pub fn get_version(&self, version_id: VersionId) -> Result<Option<VersionRecord>> {
        let read = self.db.begin_read().map_err(db_err)?;
        let versions = match read.open_table(TABLE_VERSIONS) {
            Ok(versions) => versions,
            Err(redb::TableError::TableDoesNotExist(_)) => return Ok(None),
            Err(error) => return Err(db_err(error)),
        };
        let key = version_id.to_string();
        Ok(match versions.get(key.as_str()).map_err(db_err)? {
            Some(value) => Some(serde_json::from_slice(value.value()).map_err(json_err)?),
            None => None,
        })
    }

    /// Compares two versions of this workspace by their recorded file entries.
    pub fn compare_versions(
        &self,
        left_id: VersionId,
        right_id: VersionId,
    ) -> Result<VersionComparison> {
        let left_version = self
            .get_version(left_id)?
            .ok_or_else(|| SaveError::Corrupted(format!("Version {} not found", left_id)))?;
        let right_version = self
            .get_version(right_id)?
            .ok_or_else(|| SaveError::Corrupted(format!("Version {} not found", right_id)))?;

        let mut paths: Vec<PathKey> = left_version
            .files
            .iter()
            .chain(right_version.files.iter())
            .map(|file| file.path_key.clone())
            .collect();
        paths.sort();
        paths.dedup();

        let mut entries = Vec::with_capacity(paths.len());
        for path_key in paths {
            let left = left_version.file(&path_key);
            let right = right_version.file(&path_key);
            let status = match (left, right) {
                (Some(a), Some(b)) if a.content_sha256 == b.content_sha256 => {
                    FileDiffStatus::Unchanged
                }
                (Some(_), Some(_)) => FileDiffStatus::Modified,
                (None, Some(_)) => FileDiffStatus::Added,
                (Some(_), None) => FileDiffStatus::Removed,
                (None, None) => continue,
            };
            entries.push(VersionComparisonEntry {
                path_key: path_key.clone(),
                display_path: path_key.display_path(),
                status,
                left_sha256: left.map(|file| file.content_sha256),
                right_sha256: right.map(|file| file.content_sha256),
                left_len: left.map(|file| file.byte_len),
                right_len: right.map(|file| file.byte_len),
            });
        }

        Ok(VersionComparison {
            left_version,
            right_version,
            entries,
        })
    }

    /// Reads file content bytes from the object store.
    pub fn read_file_bytes(&self, content_sha256: &[u8; 32]) -> Result<Vec<u8>> {
        self.objects.read_object(content_sha256)
    }

    /// Stores raw file bytes into the object store.
    pub fn store_object(&mut self, bytes: &[u8]) -> Result<([u8; 32], u64)> {
        self.objects.store_object(bytes)
    }

    /// Deletes versions and collects the objects they no longer reference.
    pub fn delete_versions(&mut self, version_ids: &[VersionId]) -> Result<usize> {
        let write = self.db.begin_write().map_err(db_err)?;
        {
            let mut versions = write.open_table(TABLE_VERSIONS).map_err(db_err)?;
            for version_id in version_ids {
                let key = version_id.to_string();
                versions.remove(key.as_str()).map_err(db_err)?;
            }
        }
        write.commit().map_err(db_err)?;
        self.run_gc()
    }

    /// Deletes objects that no remaining version references.
    pub fn run_gc(&mut self) -> Result<usize> {
        let mut referenced = std::collections::HashSet::new();
        for record in self.list_versions()? {
            for file in record.files {
                referenced.insert(file.content_sha256);
            }
        }

        let mut removed = 0;
        for hash in self.objects.list_objects()? {
            if !referenced.contains(&hash) {
                self.objects.delete_object(&hash)?;
                removed += 1;
            }
        }
        Ok(removed)
    }
}

impl From<&CapturedFile> for VersionFileEntry {
    fn from(file: &CapturedFile) -> Self {
        Self {
            path_key: file.path_key.clone(),
            display_path: file.display_path.clone(),
            content_sha256: file.content_sha256,
            byte_len: file.byte_len,
        }
    }
}

fn canonical_db_path(path: &Path) -> PathBuf {
    match path.parent() {
        Some(parent) => parent
            .canonicalize()
            .unwrap_or_else(|_| parent.to_path_buf())
            .join(path.file_name().unwrap_or_default()),
        None => path.to_path_buf(),
    }
}

fn open_shared(path: &Path) -> Result<Arc<Database>> {
    let mut registry = DB_REGISTRY
        .lock()
        .map_err(|_| SaveError::Corrupted("history registry lock poisoned".to_string()))?;
    let map = registry.get_or_insert_with(HashMap::new);
    if let Some(db) = map.get(path).and_then(Weak::upgrade) {
        return Ok(db);
    }
    let db = Arc::new(Database::create(path).map_err(db_err)?);
    map.insert(path.to_path_buf(), Arc::downgrade(&db));
    Ok(db)
}

fn rebuild(path: &Path) -> Result<Arc<Database>> {
    {
        let mut registry = DB_REGISTRY
            .lock()
            .map_err(|_| SaveError::Corrupted("history registry lock poisoned".to_string()))?;
        if let Some(map) = registry.as_mut() {
            map.remove(path);
        }
    }
    let _ = fs::remove_file(path);
    let db = open_shared(path)?;
    ensure_schema(&db)?;
    Ok(db)
}

fn ensure_schema(db: &Database) -> Result<()> {
    let write = db.begin_write().map_err(db_err)?;
    {
        let mut meta = write.open_table(TABLE_META).map_err(db_err)?;
        if meta.get(META_SCHEMA).map_err(db_err)?.is_none() {
            meta.insert(META_SCHEMA, SCHEMA).map_err(db_err)?;
        }
        if meta
            .get(META_NEXT_DISPLAY_NUMBER)
            .map_err(db_err)?
            .is_none()
        {
            meta.insert(META_NEXT_DISPLAY_NUMBER, 1).map_err(db_err)?;
        }
    }
    write.commit().map_err(db_err)?;
    Ok(())
}

fn read_meta(db: &Database, key: &str) -> Result<Option<u64>> {
    let read = db.begin_read().map_err(db_err)?;
    match read.open_table(TABLE_META) {
        Ok(meta) => Ok(meta.get(key).map_err(db_err)?.map(|value| value.value())),
        Err(redb::TableError::TableDoesNotExist(_)) => Ok(None),
        Err(error) => Err(db_err(error)),
    }
}

fn db_err(error: impl std::fmt::Display) -> SaveError {
    SaveError::Corrupted(format!("history database error: {error}"))
}

fn json_err(error: impl std::fmt::Display) -> SaveError {
    SaveError::Corrupted(format!("history record encoding error: {error}"))
}
