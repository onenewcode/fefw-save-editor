//! Save persistence: validate a plan, write files atomically, publish a version, recover.
//!
//! Every write records a marker in the history directory before touching the workspace. A
//! crash leaves that marker behind, and the next open rolls the workspace back from the
//! pre-image copies the marker names.

use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::app::workspace::identity::{PathKey, WorkspaceId};
use crate::error::{Result, SaveError};
use crate::infra::hash::content_sha256;
use crate::infra::history::HistoryRepository;
use crate::infra::history::version::{VersionId, VersionRecord, VersionSourceKind};
use crate::infra::id::next_id;
use crate::infra::workspace_reader::CapturedFile;

/// Marker file written before any workspace file is touched.
pub const MARKER_FILE: &str = "pending.json";

/// Action kind for an individual file entry in a save plan.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum PlanActionKind {
    Replace {
        pre_sha256: [u8; 32],
        post_sha256: [u8; 32],
        byte_len: u64,
    },
    Create {
        post_sha256: [u8; 32],
        byte_len: u64,
    },
    Remove {
        pre_sha256: [u8; 32],
    },
    Preserve {
        sha256: [u8; 32],
    },
}

/// A single file action within a save plan.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlanAction {
    pub path_key: PathKey,
    pub kind: PlanActionKind,
}

/// A save or restore plan covering every managed file in the workspace.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavePlan {
    pub tx_id: u64,
    pub workspace_id: WorkspaceId,
    pub actions: Vec<PlanAction>,
}

impl SavePlan {
    /// Builds a plan, sorting actions deterministically by path.
    pub fn new(workspace_id: WorkspaceId, mut actions: Vec<PlanAction>) -> Self {
        actions.sort_by(|a, b| a.path_key.cmp(&b.path_key));
        Self {
            tx_id: next_id(),
            workspace_id,
            actions,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
enum PendingKind {
    Replace,
    Create,
    Remove,
}

#[derive(Debug, Serialize, Deserialize)]
struct PendingEntry {
    path: String,
    tmp: String,
    rollback: Option<String>,
    kind: PendingKind,
}

#[derive(Debug, Serialize, Deserialize)]
struct PendingMarker {
    tx_id: u64,
    workspace_root: String,
    entries: Vec<PendingEntry>,
}

/// Executes a save plan, then publishes the resulting version.
pub fn execute_save(
    workspace_root: &Path,
    plan: &SavePlan,
    payload: &[CapturedFile],
    history: &mut HistoryRepository,
) -> Result<VersionRecord> {
    execute(
        workspace_root,
        plan,
        payload,
        history,
        VersionSourceKind::Save,
        None,
    )
}

/// Executes a restore plan, then publishes the resulting version.
pub fn execute_restore(
    workspace_root: &Path,
    plan: &SavePlan,
    payload: &[CapturedFile],
    restore_source: VersionId,
    history: &mut HistoryRepository,
) -> Result<VersionRecord> {
    execute(
        workspace_root,
        plan,
        payload,
        history,
        VersionSourceKind::Restore,
        Some(restore_source),
    )
}

fn execute(
    workspace_root: &Path,
    plan: &SavePlan,
    payload: &[CapturedFile],
    history: &mut HistoryRepository,
    source_kind: VersionSourceKind,
    restore_source: Option<VersionId>,
) -> Result<VersionRecord> {
    validate_plan(workspace_root, plan, payload)?;

    // Objects are published before the workspace changes so a successful write can always be
    // recorded, and a failed write leaves only unreferenced objects for GC.
    for file in payload {
        history.store_object(&file.bytes)?;
    }

    let marker = build_marker(workspace_root, plan, history.history_dir())?;
    write_marker(history.history_dir(), &marker)?;

    let applied = (|| -> Result<()> {
        for entry in &marker.entries {
            apply_entry(workspace_root, entry, payload)?;
        }
        Ok(())
    })();

    if let Err(error) = applied {
        let _ = rollback(workspace_root, &marker);
        let _ = clear_marker(history.history_dir());
        return Err(error);
    }

    match history.publish_version(source_kind, payload, restore_source) {
        Ok(record) => {
            clear_marker(history.history_dir())?;
            Ok(record)
        }
        Err(error) => {
            let _ = rollback(workspace_root, &marker);
            let _ = clear_marker(history.history_dir());
            Err(error)
        }
    }
}

/// Rolls back an interrupted save left behind by a previous run.
pub fn recover_pending(workspace_root: &Path, history_dir: &Path) -> Result<()> {
    let marker_path = history_dir.join(MARKER_FILE);
    if !marker_path.is_file() {
        return Ok(());
    }
    let bytes = fs::read(&marker_path)?;
    let marker: PendingMarker = serde_json::from_slice(&bytes)
        .map_err(|error| SaveError::Corrupted(format!("pending marker is unreadable: {error}")))?;
    rollback(workspace_root, &marker)?;
    clear_marker(history_dir)?;
    Ok(())
}

fn validate_plan(workspace_root: &Path, plan: &SavePlan, payload: &[CapturedFile]) -> Result<()> {
    for action in &plan.actions {
        // Root Global and backup/snapshot files are never written in place.
        if !matches!(action.kind, PlanActionKind::Preserve { .. }) {
            let path = action.path_key.as_str();
            if path == "Global" {
                return Err(SaveError::Corrupted(
                    "root Global must stay excluded from modifications".to_string(),
                ));
            }
            if path.ends_with(".bak")
                || path.starts_with("_snapshots/")
                || path.contains("/_snapshots/")
            {
                return Err(SaveError::Corrupted(format!(
                    "protected file {path} cannot be replaced, created, or removed"
                )));
            }
        }
        let target = workspace_root.join(action.path_key.as_relative_path());
        match &action.kind {
            PlanActionKind::Replace {
                pre_sha256,
                post_sha256,
                ..
            } => {
                require_hash(&target, pre_sha256, "replace target")?;
                if payload
                    .iter()
                    .find(|file| file.path_key == action.path_key)
                    .is_none_or(|file| file.content_sha256 != *post_sha256)
                {
                    return Err(SaveError::Corrupted(format!(
                        "payload missing for {}",
                        action.path_key.display_path()
                    )));
                }
            }
            PlanActionKind::Create { post_sha256, .. } => {
                if target.exists() {
                    return Err(SaveError::Corrupted(format!(
                        "create target {:?} already exists",
                        target
                    )));
                }
                if payload
                    .iter()
                    .find(|file| file.path_key == action.path_key)
                    .is_none_or(|file| file.content_sha256 != *post_sha256)
                {
                    return Err(SaveError::Corrupted(format!(
                        "payload missing for {}",
                        action.path_key.display_path()
                    )));
                }
            }
            PlanActionKind::Remove { pre_sha256 } => {
                require_hash(&target, pre_sha256, "remove target")?;
            }
            PlanActionKind::Preserve { sha256 } => {
                require_hash(&target, sha256, "preserved file")?;
            }
        }
    }
    Ok(())
}

fn require_hash(path: &Path, expected: &[u8; 32], label: &str) -> Result<()> {
    if !path.is_file() {
        return Err(SaveError::Corrupted(format!(
            "{label} {:?} is missing",
            path
        )));
    }
    let bytes = fs::read(path)?;
    if content_sha256(&bytes) != *expected {
        return Err(SaveError::Corrupted(format!(
            "{label} {:?} changed on disk since it was read",
            path
        )));
    }
    Ok(())
}

fn build_marker(
    workspace_root: &Path,
    plan: &SavePlan,
    history_dir: &Path,
) -> Result<PendingMarker> {
    let pending_dir = history_dir.join("pending").join(plan.tx_id.to_string());
    let mut entries = Vec::new();

    for (index, action) in plan.actions.iter().enumerate() {
        let (kind, needs_rollback) = match action.kind {
            PlanActionKind::Replace { .. } => (PendingKind::Replace, true),
            PlanActionKind::Create { .. } => (PendingKind::Create, false),
            PlanActionKind::Remove { .. } => (PendingKind::Remove, true),
            PlanActionKind::Preserve { .. } => continue,
        };
        let target = workspace_root.join(action.path_key.as_relative_path());
        let file_name = target
            .file_name()
            .and_then(|name| name.to_str())
            .ok_or_else(|| SaveError::Corrupted(format!("invalid target path {:?}", target)))?;
        let parent = target.parent().unwrap_or(workspace_root);
        let tmp = parent.join(format!(".{file_name}.{}.tmp", plan.tx_id));
        let rollback = needs_rollback.then(|| {
            pending_dir
                .join(format!("{index}.bak"))
                .to_string_lossy()
                .to_string()
        });
        entries.push(PendingEntry {
            path: action.path_key.as_str().to_string(),
            tmp: tmp.to_string_lossy().to_string(),
            rollback,
            kind,
        });
    }

    Ok(PendingMarker {
        tx_id: plan.tx_id,
        workspace_root: workspace_root.to_string_lossy().to_string(),
        entries,
    })
}

fn write_marker(history_dir: &Path, marker: &PendingMarker) -> Result<()> {
    let rollback = marker
        .entries
        .iter()
        .find_map(|entry| entry.rollback.as_deref());
    if let Some(parent) = rollback.and_then(|path| Path::new(path).parent()) {
        fs::create_dir_all(parent)?;
    }
    let path = history_dir.join(MARKER_FILE);
    let bytes = serde_json::to_vec(marker)
        .map_err(|error| SaveError::Corrupted(format!("cannot encode pending marker: {error}")))?;
    {
        let mut file = File::create(&path)?;
        file.write_all(&bytes)?;
        file.sync_all()?;
    }
    sync_directory(history_dir)?;
    Ok(())
}

fn clear_marker(history_dir: &Path) -> Result<()> {
    let path = history_dir.join(MARKER_FILE);
    if path.is_file() {
        fs::remove_file(&path)?;
    }
    let pending_dir = history_dir.join("pending");
    if pending_dir.is_dir() {
        fs::remove_dir_all(&pending_dir)?;
    }
    sync_directory(history_dir)?;
    Ok(())
}

fn apply_entry(
    workspace_root: &Path,
    entry: &PendingEntry,
    payload: &[CapturedFile],
) -> Result<()> {
    let target = workspace_root.join(&entry.path);
    let parent = target.parent().unwrap_or(workspace_root);
    fs::create_dir_all(parent)?;

    match entry.kind {
        PendingKind::Replace => {
            backup_pre_image(&target, entry)?;
            let bytes = payload_bytes(payload, &entry.path)?;
            write_temp(&entry.tmp, &bytes)?;
            fs::rename(&entry.tmp, &target)?;
            sync_directory(parent)?;
            verify_hash(&target, &content_sha256(&bytes))?;
            Ok(())
        }
        PendingKind::Create => {
            let bytes = payload_bytes(payload, &entry.path)?;
            write_temp(&entry.tmp, &bytes)?;
            fs::rename(&entry.tmp, &target)?;
            sync_directory(parent)?;
            verify_hash(&target, &content_sha256(&bytes))?;
            Ok(())
        }
        PendingKind::Remove => {
            backup_pre_image(&target, entry)?;
            fs::remove_file(&target)?;
            sync_directory(parent)?;
            Ok(())
        }
    }
}

fn payload_bytes(payload: &[CapturedFile], path: &str) -> Result<Vec<u8>> {
    payload
        .iter()
        .find(|file| file.path_key.as_str() == path)
        .map(|file| file.bytes.clone())
        .ok_or_else(|| SaveError::Corrupted(format!("payload missing for {path}")))
}

fn verify_hash(path: &Path, expected: &[u8; 32]) -> Result<()> {
    let bytes = fs::read(path)?;
    if content_sha256(&bytes) != *expected {
        return Err(SaveError::Corrupted(format!(
            "read-back verification failed for {:?}",
            path
        )));
    }
    Ok(())
}

fn backup_pre_image(target: &Path, entry: &PendingEntry) -> Result<()> {
    if let Some(rollback) = &entry.rollback {
        fs::copy(target, rollback)?;
        sync_file(Path::new(rollback))?;
    }
    // Keep one user-visible backup next to the managed file; never overwrite an existing one.
    let backup = backup_path(target);
    if !backup.exists() {
        fs::copy(target, &backup)?;
        sync_file(&backup)?;
    }
    Ok(())
}

fn backup_path(target: &Path) -> PathBuf {
    let name = target
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("save");
    target.with_file_name(format!("{name}.bak"))
}

fn write_temp(tmp: &str, bytes: &[u8]) -> Result<()> {
    let tmp = Path::new(tmp);
    let mut file = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .open(tmp)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    Ok(())
}

fn rollback(workspace_root: &Path, marker: &PendingMarker) -> Result<()> {
    for entry in marker.entries.iter().rev() {
        let target = workspace_root.join(&entry.path);
        match entry.kind {
            PendingKind::Create => {
                if target.is_file() {
                    fs::remove_file(&target)?;
                }
            }
            PendingKind::Replace | PendingKind::Remove => {
                if let Some(rollback) = &entry.rollback {
                    let rollback = Path::new(rollback);
                    if rollback.is_file() {
                        if target.exists() {
                            fs::remove_file(&target)?;
                        }
                        fs::copy(rollback, &target)?;
                        sync_file(&target)?;
                    }
                }
            }
        }
        let tmp = Path::new(&entry.tmp);
        if tmp.is_file() {
            let _ = fs::remove_file(tmp);
        }
    }
    Ok(())
}

/// Best-effort directory flush so renames survive a crash. Directories cannot be opened as
/// files on every platform, so failure here is ignored like the previous persistence helpers.
pub fn sync_directory(path: &Path) -> Result<()> {
    #[cfg(unix)]
    if let Ok(dir) = File::open(path) {
        let _ = dir.sync_all();
    }
    #[cfg(not(unix))]
    let _ = path;
    Ok(())
}

fn sync_file(path: &Path) -> Result<()> {
    File::open(path)?.sync_all()?;
    Ok(())
}
