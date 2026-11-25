//! Save persistence: validate a plan, write files atomically, publish a version, recover.
//!
//! Every write records a marker in the history directory before touching the workspace. A
//! crash leaves that marker behind, and the next open rolls the workspace back from the
//! pre-image copies the marker names.

use std::collections::{HashMap, HashSet};
#[cfg(unix)]
use std::fs::File;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::application::storage::history::HistoryRepository;
use crate::application::storage::history::version::{VersionId, VersionRecord, VersionSourceKind};
use crate::application::storage::workspace_reader::CapturedFile;
use fefw_core::domain::identity::{PathKey, WorkspaceId};
use fefw_core::error::{Result, SaveError};
use fefw_core::infra::hash::content_sha256;
use fefw_core::infra::id::next_id;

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
    /// Lossless workspace-relative identity (raw byte components), never a display string.
    path: PathKey,
    tmp: PathBuf,
    rollback: Option<PathBuf>,
    kind: PendingKind,
    /// Planned pre-image digest, used to re-check the target immediately before acting and
    /// to recognize content this transaction may roll back.
    #[serde(default)]
    pre_sha256: Option<[u8; 32]>,
    /// Planned post-image digest, used to recognize content this transaction wrote.
    #[serde(default)]
    post_sha256: Option<[u8; 32]>,
}

/// Pre-lossless marker layout (display strings). Kept only to finish recovery of markers
/// written by an older build; new markers never use it.
#[derive(Debug, Deserialize)]
struct LegacyPendingEntry {
    path: String,
    tmp: String,
    rollback: Option<String>,
    kind: PendingKind,
    #[serde(default)]
    pre_sha256: Option<[u8; 32]>,
    #[serde(default)]
    post_sha256: Option<[u8; 32]>,
}

#[derive(Debug, Deserialize)]
struct LegacyPendingMarker {
    tx_id: u64,
    workspace_root: String,
    entries: Vec<LegacyPendingEntry>,
}

#[derive(Debug, Serialize, Deserialize)]
struct PendingMarker {
    tx_id: u64,
    workspace_root: PathBuf,
    entries: Vec<PendingEntry>,
}

/// Typed disk outcome of one save or restore transaction.
///
/// `NotWritten` and `RolledBack` differ in whether the workspace may have been touched:
/// a rollback means the planned writes were applied and then restored from pre-images.
#[derive(Debug)]
pub enum ExecutionOutcome {
    /// No workspace file was changed.
    NotWritten(SaveError),
    /// Every planned write completed and a version was published.
    Committed {
        /// Published version metadata.
        record: VersionRecord,
    },
    /// Workspace writes were applied and then restored from the staged pre-images.
    RolledBack(SaveError),
    /// Recovery material was left behind; a later recovery must finish the transaction.
    RecoveryRequired {
        /// Combined failure reported to the caller.
        error: SaveError,
    },
}

/// Executes a save plan and returns the typed disk outcome.
pub fn execute_save_outcome(
    workspace_root: &Path,
    plan: &SavePlan,
    payload: &[CapturedFile],
    history: &mut HistoryRepository,
) -> ExecutionOutcome {
    execute(
        workspace_root,
        plan,
        payload,
        history,
        VersionSourceKind::Save,
        None,
    )
}

/// Executes a restore plan and returns the typed disk outcome.
pub fn execute_restore_outcome(
    workspace_root: &Path,
    plan: &SavePlan,
    payload: &[CapturedFile],
    restore_source: VersionId,
    history: &mut HistoryRepository,
) -> ExecutionOutcome {
    execute(
        workspace_root,
        plan,
        payload,
        history,
        VersionSourceKind::Restore,
        Some(restore_source),
    )
}

/// Executes a save plan, then publishes the resulting version.
pub fn execute_save(
    workspace_root: &Path,
    plan: &SavePlan,
    payload: &[CapturedFile],
    history: &mut HistoryRepository,
) -> Result<VersionRecord> {
    finish_outcome(execute_save_outcome(workspace_root, plan, payload, history))
}

/// Executes a restore plan, then publishes the resulting version.
pub fn execute_restore(
    workspace_root: &Path,
    plan: &SavePlan,
    payload: &[CapturedFile],
    restore_source: VersionId,
    history: &mut HistoryRepository,
) -> Result<VersionRecord> {
    finish_outcome(execute_restore_outcome(
        workspace_root,
        plan,
        payload,
        restore_source,
        history,
    ))
}

/// Collapses a typed outcome into the historical `Result<VersionRecord>` contract.
fn finish_outcome(outcome: ExecutionOutcome) -> Result<VersionRecord> {
    match outcome {
        ExecutionOutcome::Committed { record } => Ok(record),
        ExecutionOutcome::NotWritten(error) | ExecutionOutcome::RolledBack(error) => Err(error),
        ExecutionOutcome::RecoveryRequired { error } => Err(error),
    }
}

fn execute(
    workspace_root: &Path,
    plan: &SavePlan,
    payload: &[CapturedFile],
    history: &mut HistoryRepository,
    source_kind: VersionSourceKind,
    restore_source: Option<VersionId>,
) -> ExecutionOutcome {
    if plan.workspace_id != history.workspace_id() {
        return ExecutionOutcome::NotWritten(SaveError::Corrupted(
            "save plan workspace id does not match the history repository".to_string(),
        ));
    }
    let history_dir = history.history_dir().to_path_buf();
    // A leftover marker means a previous transaction never finished. Refuse to start a new
    // one (which would overwrite its recovery material) until it is recovered.
    if history_dir.join(MARKER_FILE).exists() {
        return ExecutionOutcome::NotWritten(SaveError::Corrupted(
            "an unfinished save transaction is pending; recover it before saving again".to_string(),
        ));
    }

    if let Err(error) = validate_plan(workspace_root, plan, payload) {
        return ExecutionOutcome::NotWritten(error);
    }

    // Objects are published before the workspace changes so a successful write can always be
    // recorded, and a failed write leaves only unreferenced objects for GC.
    for file in payload {
        if let Err(error) = history.store_object(&file.bytes) {
            return ExecutionOutcome::NotWritten(error);
        }
    }

    let marker = match build_marker(workspace_root, plan, &history_dir) {
        Ok(marker) => marker,
        Err(error) => return ExecutionOutcome::NotWritten(error),
    };
    // Copy and verify every pre-image before publishing the marker, so a failed copy leaves
    // nothing to recover and the marker never names a partial pre-image.
    if let Err(error) = stage_pre_images(workspace_root, &marker) {
        let _ = fs::remove_dir_all(history_dir.join("pending"));
        return ExecutionOutcome::NotWritten(error);
    }
    if let Err(error) = write_marker(&history_dir, &marker) {
        return ExecutionOutcome::NotWritten(error);
    }

    let applied = (|| -> Result<()> {
        for entry in &marker.entries {
            apply_entry(workspace_root, entry, payload)?;
        }
        // A preserved file must still hold the planned bytes before the version is published.
        for action in &plan.actions {
            if let PlanActionKind::Preserve { sha256 } = &action.kind {
                let target = workspace_root.join(action.path_key.as_relative_path());
                require_hash(&target, sha256, "preserved file")?;
            }
        }
        Ok(())
    })();

    if let Err(error) = applied {
        return rollback_outcome(workspace_root, &history_dir, &marker, error);
    }

    match history.publish_version(source_kind, payload, restore_source, Some(plan.tx_id)) {
        Ok(record) => {
            // The version is committed. A cleanup failure must not turn a committed save
            // into an error: keep the marker so the next recovery sees the transaction
            // credential and only clears it, and report the committed result.
            if let Err(error) = clear_marker(&history_dir) {
                tracing::warn!(
                    error = %error,
                    tx_id = plan.tx_id,
                    "version committed but pending-marker cleanup failed; the next open will finish it"
                );
            }
            ExecutionOutcome::Committed { record }
        }
        Err(error) => rollback_outcome(workspace_root, &history_dir, &marker, error),
    }
}

/// Rolls back a failed apply and reports whether the workspace was left recoverable.
fn rollback_outcome(
    workspace_root: &Path,
    history_dir: &Path,
    marker: &PendingMarker,
    error: SaveError,
) -> ExecutionOutcome {
    match rollback(workspace_root, marker) {
        Ok(()) => {
            let _ = clear_marker(history_dir);
            ExecutionOutcome::RolledBack(error)
        }
        Err(rollback_error) => ExecutionOutcome::RecoveryRequired {
            error: SaveError::Corrupted(format!(
                "save failed: {error}; rollback also failed: {rollback_error}"
            )),
        },
    }
}

/// Rolls back an interrupted save left behind by a previous run.
///
/// A marker whose transaction already published a version is committed, not interrupted:
/// only its cleanup is finished. Any other marker is rolled back. The marker must name the
/// workspace being opened, so one workspace's marker can never rewrite another's files.
pub fn recover_pending(workspace_root: &Path, history: &HistoryRepository) -> Result<()> {
    let history_dir = history.history_dir();
    let marker_path = history_dir.join(MARKER_FILE);
    if !marker_path.is_file() {
        return Ok(());
    }
    let bytes = fs::read(&marker_path)?;
    let marker = parse_marker(&bytes)?;

    let recorded = marker.workspace_root.clone();
    let same_root = recorded == workspace_root
        || matches!(
            (recorded.canonicalize(), workspace_root.canonicalize()),
            (Ok(recorded), Ok(expected)) if recorded == expected
        );
    if !same_root {
        return Err(SaveError::Corrupted(format!(
            "pending marker belongs to workspace {:?}, not {:?}",
            recorded, workspace_root
        )));
    }

    if history.version_for_tx(marker.tx_id)?.is_some() {
        // The save committed before the crash; keep the written bytes and finish cleanup.
        clear_marker(history_dir)?;
        return Ok(());
    }

    rollback(workspace_root, &marker)?;
    clear_marker(history_dir)?;
    Ok(())
}

/// Parses a marker, falling back to the pre-lossless layout for markers written by an older
/// build. An unreadable legacy path is reported without deleting the recovery material.
fn parse_marker(bytes: &[u8]) -> Result<PendingMarker> {
    if let Ok(marker) = serde_json::from_slice::<PendingMarker>(bytes) {
        return Ok(marker);
    }
    let legacy: LegacyPendingMarker = serde_json::from_slice(bytes)
        .map_err(|error| SaveError::Corrupted(format!("pending marker is unreadable: {error}")))?;
    let mut entries = Vec::with_capacity(legacy.entries.len());
    for entry in legacy.entries {
        let path = PathKey::from_relative_path(Path::new(&entry.path)).map_err(|error| {
            SaveError::Corrupted(format!(
                "legacy pending marker has an unreadable path {:?}: {error}; keeping recovery material",
                entry.path
            ))
        })?;
        entries.push(PendingEntry {
            path,
            tmp: PathBuf::from(entry.tmp),
            rollback: entry.rollback.map(PathBuf::from),
            kind: entry.kind,
            pre_sha256: entry.pre_sha256,
            post_sha256: entry.post_sha256,
        });
    }
    Ok(PendingMarker {
        tx_id: legacy.tx_id,
        workspace_root: PathBuf::from(legacy.workspace_root),
        entries,
    })
}

fn validate_plan(workspace_root: &Path, plan: &SavePlan, payload: &[CapturedFile]) -> Result<()> {
    // Content addressing: every payload file must match its own declared digest and length,
    // and each path may appear at most once. This rejects a caller that pairs one file's
    // digest with another file's bytes.
    let mut payload_by_path: HashMap<String, &CapturedFile> = HashMap::with_capacity(payload.len());
    for file in payload {
        let path = file.path_key.as_str();
        let actual_hash = content_sha256(&file.bytes);
        if actual_hash != file.content_sha256 {
            return Err(SaveError::Corrupted(format!(
                "payload digest for {path} does not match its bytes"
            )));
        }
        let actual_len = file.bytes.len() as u64;
        if actual_len != file.byte_len {
            return Err(SaveError::Corrupted(format!(
                "payload length for {path} does not match its bytes ({actual_len} != {})",
                file.byte_len
            )));
        }
        if payload_by_path.insert(path.clone(), file).is_some() {
            return Err(SaveError::Corrupted(format!(
                "duplicate payload entry for {path}"
            )));
        }
    }

    let mut action_paths: HashSet<String> = HashSet::with_capacity(plan.actions.len());
    for action in &plan.actions {
        let path = action.path_key.as_str();
        // Root Global and backup/snapshot files are never written in place.
        if !matches!(action.kind, PlanActionKind::Preserve { .. }) {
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
        action_paths.insert(path.clone());
        let target = workspace_root.join(action.path_key.as_relative_path());
        match &action.kind {
            PlanActionKind::Replace {
                pre_sha256,
                post_sha256,
                byte_len,
            } => {
                require_hash(&target, pre_sha256, "replace target")?;
                let bytes = require_payload(&payload_by_path, path.as_str())?;
                check_payload_image(bytes, path.as_str(), post_sha256, *byte_len)?;
            }
            PlanActionKind::Create {
                post_sha256,
                byte_len,
            } => {
                if target.exists() {
                    return Err(SaveError::Corrupted(format!(
                        "create target {:?} already exists",
                        target
                    )));
                }
                let bytes = require_payload(&payload_by_path, path.as_str())?;
                check_payload_image(bytes, path.as_str(), post_sha256, *byte_len)?;
            }
            PlanActionKind::Remove { pre_sha256 } => {
                require_hash(&target, pre_sha256, "remove target")?;
                if payload_by_path.contains_key(path.as_str()) {
                    return Err(SaveError::Corrupted(format!(
                        "payload present for removed file {path}"
                    )));
                }
            }
            PlanActionKind::Preserve { sha256 } => {
                require_hash(&target, sha256, "preserved file")?;
                let bytes = require_payload(&payload_by_path, path.as_str())?;
                if content_sha256(bytes) != *sha256 {
                    return Err(SaveError::Corrupted(format!(
                        "payload for preserved file {path} does not match its on-disk bytes"
                    )));
                }
            }
        }
    }

    // Any payload with no matching plan action is an extra payload.
    for file in payload {
        if !action_paths.contains(&file.path_key.as_str()) {
            return Err(SaveError::Corrupted(format!(
                "payload entry for {} has no plan action",
                file.path_key.display_path()
            )));
        }
    }
    Ok(())
}

fn require_payload<'a>(
    payload: &'a HashMap<String, &'a CapturedFile>,
    path: &str,
) -> Result<&'a [u8]> {
    payload
        .get(path)
        .map(|file| file.bytes.as_slice())
        .ok_or_else(|| SaveError::Corrupted(format!("payload missing for {path}")))
}

fn check_payload_image(
    bytes: &[u8],
    path: &str,
    expected_hash: &[u8; 32],
    expected_len: u64,
) -> Result<()> {
    if content_sha256(bytes) != *expected_hash {
        return Err(SaveError::Corrupted(format!(
            "payload digest for {path} does not match the planned post image"
        )));
    }
    if bytes.len() as u64 != expected_len {
        return Err(SaveError::Corrupted(format!(
            "payload length for {path} does not match the planned post image"
        )));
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
        let (kind, needs_rollback, pre_sha256, post_sha256) = match action.kind {
            PlanActionKind::Replace {
                pre_sha256,
                post_sha256,
                ..
            } => (
                PendingKind::Replace,
                true,
                Some(pre_sha256),
                Some(post_sha256),
            ),
            PlanActionKind::Create { post_sha256, .. } => {
                (PendingKind::Create, false, None, Some(post_sha256))
            }
            PlanActionKind::Remove { pre_sha256 } => {
                (PendingKind::Remove, true, Some(pre_sha256), None)
            }
            PlanActionKind::Preserve { .. } => continue,
        };
        let target = workspace_root.join(action.path_key.as_relative_path());
        let file_name = target
            .file_name()
            .ok_or_else(|| SaveError::Corrupted(format!("invalid target path {:?}", target)))?;
        let parent = target.parent().unwrap_or(workspace_root);
        // Build the temporary name from the raw file name, never a lossy display string.
        let mut tmp_name = std::ffi::OsString::from(".");
        tmp_name.push(file_name);
        tmp_name.push(format!(".{}.tmp", plan.tx_id));
        let tmp = parent.join(tmp_name);
        let rollback = needs_rollback.then(|| pending_dir.join(format!("{index}.bak")));
        entries.push(PendingEntry {
            path: action.path_key.clone(),
            tmp,
            rollback,
            kind,
            pre_sha256,
            post_sha256,
        });
    }

    Ok(PendingMarker {
        tx_id: plan.tx_id,
        workspace_root: workspace_root.to_path_buf(),
        entries,
    })
}

/// Copies every planned pre-image into the pending directory and verifies its digest before
/// the marker is published, so the marker never names a partial pre-image.
fn stage_pre_images(workspace_root: &Path, marker: &PendingMarker) -> Result<()> {
    for entry in &marker.entries {
        let Some(rollback) = &entry.rollback else {
            continue;
        };
        let target = workspace_root.join(entry.path.as_relative_path());
        let rollback_path = rollback.as_path();
        if let Some(parent) = rollback_path.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::copy(&target, rollback_path)?;
        sync_file(rollback_path)?;
        if let Some(expected) = entry.pre_sha256 {
            let copied = fs::read(rollback_path)?;
            if content_sha256(&copied) != expected {
                return Err(SaveError::Corrupted(format!(
                    "pre-image copy {:?} does not match the planned pre-image",
                    rollback_path
                )));
            }
        }
    }
    Ok(())
}

fn write_marker(history_dir: &Path, marker: &PendingMarker) -> Result<()> {
    let rollback = marker
        .entries
        .iter()
        .find_map(|entry| entry.rollback.as_deref());
    if let Some(parent) = rollback.and_then(|path| path.parent()) {
        fs::create_dir_all(parent)?;
    }
    let path = history_dir.join(MARKER_FILE);
    let tmp = history_dir.join(format!(".{MARKER_FILE}.{}.tmp", std::process::id()));
    let bytes = serde_json::to_vec(marker)
        .map_err(|error| SaveError::Corrupted(format!("cannot encode pending marker: {error}")))?;
    let written = (|| -> Result<()> {
        let mut file = OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .open(&tmp)?;
        file.write_all(&bytes)?;
        file.sync_all()?;
        Ok(())
    })();
    if let Err(error) = written {
        let _ = fs::remove_file(&tmp);
        return Err(error);
    }
    if let Err(error) = fs::rename(&tmp, &path) {
        let _ = fs::remove_file(&tmp);
        return Err(SaveError::Io(error));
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
    let target = workspace_root.join(entry.path.as_relative_path());
    let parent = target.parent().unwrap_or(workspace_root);
    fs::create_dir_all(parent)?;

    match entry.kind {
        PendingKind::Replace => {
            // Re-check immediately before touching the target: the plan was validated
            // earlier, and an external writer may have changed the file since.
            require_target_hash(&target, entry.pre_sha256, "replace target")?;
            backup_pre_image(&target, entry)?;
            let bytes = payload_bytes(payload, &entry.path)?;
            write_temp(&entry.tmp, &bytes)?;
            require_target_hash(&target, entry.pre_sha256, "replace target")?;
            fs::rename(&entry.tmp, &target)?;
            sync_directory(parent)?;
            verify_hash(&target, &content_sha256(&bytes))?;
            Ok(())
        }
        PendingKind::Create => {
            let bytes = payload_bytes(payload, &entry.path)?;
            write_temp(&entry.tmp, &bytes)?;
            // Atomic no-clobber publish: hard_link fails if the target appeared after the
            // pre-check, instead of silently replacing it.
            match fs::hard_link(&entry.tmp, &target) {
                Ok(()) => {
                    fs::remove_file(&entry.tmp)?;
                }
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
                    let _ = fs::remove_file(&entry.tmp);
                    return Err(SaveError::Corrupted(format!(
                        "create target {:?} appeared after the plan was validated",
                        target
                    )));
                }
                Err(error) => {
                    let _ = fs::remove_file(&entry.tmp);
                    return Err(SaveError::Io(error));
                }
            }
            sync_directory(parent)?;
            verify_hash(&target, &content_sha256(&bytes))?;
            Ok(())
        }
        PendingKind::Remove => {
            require_target_hash(&target, entry.pre_sha256, "remove target")?;
            backup_pre_image(&target, entry)?;
            require_target_hash(&target, entry.pre_sha256, "remove target")?;
            fs::remove_file(&target)?;
            sync_directory(parent)?;
            Ok(())
        }
    }
}

/// Re-checks a target against the planned pre-image immediately before an apply step.
fn require_target_hash(path: &Path, expected: Option<[u8; 32]>, label: &str) -> Result<()> {
    let Some(expected) = expected else {
        return Ok(());
    };
    let bytes = fs::read(path).map_err(|error| {
        SaveError::Corrupted(format!("{label} {:?} is unreadable: {error}", path))
    })?;
    if content_sha256(&bytes) != expected {
        return Err(SaveError::Corrupted(format!(
            "{label} {:?} changed after the plan was validated",
            path
        )));
    }
    Ok(())
}

fn payload_bytes(payload: &[CapturedFile], path: &PathKey) -> Result<Vec<u8>> {
    payload
        .iter()
        .find(|file| &file.path_key == path)
        .map(|file| file.bytes.clone())
        .ok_or_else(|| SaveError::Corrupted(format!("payload missing for {}", path.display_path())))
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
        sync_file(rollback)?;
        // A partial or raced copy must not become the recovery source.
        if let Some(expected) = entry.pre_sha256 {
            let copied = fs::read(rollback)?;
            if content_sha256(&copied) != expected {
                return Err(SaveError::Corrupted(format!(
                    "pre-image copy {:?} does not match the planned pre-image",
                    rollback
                )));
            }
        }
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

fn write_temp(tmp: &Path, bytes: &[u8]) -> Result<()> {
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
        let target = workspace_root.join(entry.path.as_relative_path());
        match entry.kind {
            PendingKind::Create => {
                if target.is_file() {
                    if let Some(post) = entry.post_sha256 {
                        let current = content_sha256(&fs::read(&target)?);
                        if current != post {
                            return Err(SaveError::Corrupted(format!(
                                "rollback conflict: {:?} changed after this transaction created it",
                                target
                            )));
                        }
                    }
                    fs::remove_file(&target)?;
                }
            }
            PendingKind::Replace | PendingKind::Remove => {
                if let Some(rollback) = &entry.rollback {
                    let rollback = rollback.as_path();
                    if rollback.is_file() {
                        let legacy = entry.pre_sha256.is_none() && entry.post_sha256.is_none();
                        if target.exists() && !legacy {
                            let current = content_sha256(&fs::read(&target)?);
                            if entry.pre_sha256 == Some(current) {
                                // Already back at the pre-image; leave it.
                            } else if entry.post_sha256 == Some(current) {
                                fefw_core::infra::snapshot::atomic_copy(rollback, &target)?;
                            } else {
                                return Err(SaveError::Corrupted(format!(
                                    "rollback conflict: {:?} holds content this transaction did not write",
                                    target
                                )));
                            }
                        } else {
                            fefw_core::infra::snapshot::atomic_copy(rollback, &target)?;
                        }
                    }
                }
            }
        }
        let tmp = entry.tmp.as_path();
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

/// Flushes `path` to stable storage.
///
/// The handle is opened for writing on purpose: `File::sync_all` reaches
/// `FlushFileBuffers` on Windows, which rejects a read-only handle with
/// `ACCESS_DENIED`, while a POSIX `fsync` accepts one. Every caller syncs a file this module
/// just created (a pre-image copy, a rollback, a backup), so write access is always available.
fn sync_file(path: &Path) -> Result<()> {
    OpenOptions::new().write(true).open(path)?.sync_all()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::storage::workspace_reader::FileCapability;
    use fefw_core::domain::identity::{FileId, PathKey};
    use tempfile::tempdir;

    fn captured(name: &str, bytes: &[u8]) -> CapturedFile {
        let path_key = PathKey::from_relative_path(Path::new(name)).unwrap();
        CapturedFile {
            file_id: FileId(1),
            path_key: path_key.clone(),
            display_path: path_key.display_path(),
            byte_len: bytes.len() as u64,
            content_sha256: content_sha256(bytes),
            bytes: bytes.to_vec(),
            capability: FileCapability::ReadOnlyRaw,
        }
    }

    fn entry(
        root: &Path,
        name: &str,
        kind: PendingKind,
        pre: Option<[u8; 32]>,
        post: Option<[u8; 32]>,
    ) -> PendingEntry {
        PendingEntry {
            path: PathKey::from_relative_path(Path::new(name)).unwrap(),
            tmp: root.join(format!(".{name}.1.tmp")),
            rollback: Some(root.join("pending").join("1").join("0.bak")),
            kind,
            pre_sha256: pre,
            post_sha256: post,
        }
    }

    #[test]
    fn replace_rechecks_the_target_before_writing() {
        let temp = tempdir().unwrap();
        let root = temp.path().join("ws");
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("Auto"), b"EXTERNAL").unwrap();
        let payload = captured("Auto", b"NEW");
        let entry = entry(
            &root,
            "Auto",
            PendingKind::Replace,
            Some(content_sha256(b"PRE")),
            Some(content_sha256(b"NEW")),
        );

        let error = apply_entry(&root, &entry, std::slice::from_ref(&payload)).unwrap_err();
        assert!(
            error
                .to_string()
                .contains("changed after the plan was validated"),
            "{error}"
        );
        assert_eq!(fs::read(root.join("Auto")).unwrap(), b"EXTERNAL");
    }

    #[test]
    fn create_does_not_clobber_a_target_that_appeared_late() {
        let temp = tempdir().unwrap();
        let root = temp.path().join("ws");
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("New"), b"EXTERNAL").unwrap();
        let payload = captured("New", b"NEW");
        let entry = entry(
            &root,
            "New",
            PendingKind::Create,
            None,
            Some(content_sha256(b"NEW")),
        );

        let error = apply_entry(&root, &entry, std::slice::from_ref(&payload)).unwrap_err();
        assert!(
            error
                .to_string()
                .contains("appeared after the plan was validated"),
            "{error}"
        );
        assert_eq!(fs::read(root.join("New")).unwrap(), b"EXTERNAL");
        assert!(
            !Path::new(&entry.tmp).exists(),
            "temporary file must be removed"
        );
    }

    #[test]
    fn rollback_refuses_third_party_content() {
        let temp = tempdir().unwrap();
        let root = temp.path().join("ws");
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("Auto"), b"THIRD").unwrap();
        let entry = entry(
            &root,
            "Auto",
            PendingKind::Replace,
            Some(content_sha256(b"PRE")),
            Some(content_sha256(b"POST")),
        );
        fs::create_dir_all(entry.rollback.as_deref().unwrap().parent().unwrap()).unwrap();
        fs::write(entry.rollback.as_deref().unwrap(), b"PRE").unwrap();
        let marker = PendingMarker {
            tx_id: 1,
            workspace_root: root.to_path_buf(),
            entries: vec![entry],
        };

        let error = rollback(&root, &marker).unwrap_err();
        assert!(error.to_string().contains("rollback conflict"), "{error}");
        assert_eq!(fs::read(root.join("Auto")).unwrap(), b"THIRD");
    }

    #[test]
    fn rollback_restores_the_planned_post_image() {
        let temp = tempdir().unwrap();
        let root = temp.path().join("ws");
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("Auto"), b"POST").unwrap();
        let entry = entry(
            &root,
            "Auto",
            PendingKind::Replace,
            Some(content_sha256(b"PRE")),
            Some(content_sha256(b"POST")),
        );
        fs::create_dir_all(entry.rollback.as_deref().unwrap().parent().unwrap()).unwrap();
        fs::write(entry.rollback.as_deref().unwrap(), b"PRE").unwrap();
        let marker = PendingMarker {
            tx_id: 1,
            workspace_root: root.to_path_buf(),
            entries: vec![entry],
        };

        rollback(&root, &marker).unwrap();
        assert_eq!(fs::read(root.join("Auto")).unwrap(), b"PRE");
    }
    #[test]
    fn pre_images_are_staged_and_verified_before_apply() {
        let temp = tempdir().unwrap();
        let root = temp.path().join("ws");
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("Auto"), b"PRE").unwrap();
        let entry = entry(
            &root,
            "Auto",
            PendingKind::Replace,
            Some(content_sha256(b"PRE")),
            Some(content_sha256(b"POST")),
        );
        let rollback_path = entry.rollback.clone().unwrap();
        let marker = PendingMarker {
            tx_id: 1,
            workspace_root: root.to_path_buf(),
            entries: vec![entry],
        };

        stage_pre_images(&root, &marker).unwrap();
        assert_eq!(fs::read(&rollback_path).unwrap(), b"PRE");
    }

    #[test]
    fn execute_refuses_to_start_when_a_marker_exists() {
        let temp = tempdir().unwrap();
        let root = temp.path().join("ws");
        fs::create_dir_all(&root).unwrap();
        let history_dir = temp.path().join("history");
        let workspace = fefw_core::domain::identity::WorkspaceId::new();
        let mut history =
            crate::application::storage::history::HistoryRepository::open(&history_dir, workspace)
                .unwrap();
        fs::write(history_dir.join(MARKER_FILE), b"{}").unwrap();

        let plan = SavePlan::new(workspace, vec![]);
        let error = execute_save(&root, &plan, &[], &mut history).unwrap_err();
        assert!(
            error.to_string().contains("unfinished save transaction"),
            "{error}"
        );
    }
    #[test]
    fn marker_roundtrip_preserves_raw_path_components() {
        let key = PathKey::from_raw_components(vec![b"foo".to_vec(), vec![0x80, 0x81]]).unwrap();
        let entry = PendingEntry {
            path: key.clone(),
            tmp: PathBuf::from("/tmp/.x.tmp"),
            rollback: None,
            kind: PendingKind::Create,
            pre_sha256: None,
            post_sha256: Some([0u8; 32]),
        };
        let marker = PendingMarker {
            tx_id: 1,
            workspace_root: PathBuf::from("/ws"),
            entries: vec![entry],
        };
        let bytes = serde_json::to_vec(&marker).unwrap();
        let parsed = parse_marker(&bytes).unwrap();
        assert_eq!(parsed.entries[0].path.components(), key.components());
    }

    #[test]
    fn build_marker_keeps_raw_names_in_path_and_temp() {
        let root = Path::new("/tmp/ws");
        let key = PathKey::from_raw_components(vec![vec![b'a', 0x80]]).unwrap();
        let plan = SavePlan::new(
            WorkspaceId::new(),
            vec![PlanAction {
                path_key: key.clone(),
                kind: PlanActionKind::Create {
                    post_sha256: [0u8; 32],
                    byte_len: 1,
                },
            }],
        );
        let marker = build_marker(root, &plan, Path::new("/tmp/hist")).unwrap();
        let entry = &marker.entries[0];
        assert_eq!(entry.path.components(), key.components());
        #[cfg(unix)]
        {
            use std::os::unix::ffi::OsStrExt;
            let name = entry.tmp.file_name().unwrap().as_bytes();
            assert!(
                name.windows(2).any(|window| window == [b'a', 0x80]),
                "temporary name must keep the raw file name bytes"
            );
        }
    }
}
