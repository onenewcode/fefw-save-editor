//! Visual Snapshot Timeline and Rollback Controller (TASK-4.3.1).
//!
//! Automatically preserves milestone snapshots in an adjacent `_snapshots/` directory,
//! allowing 1-click historical rollbacks with zero data loss.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use serde::{Deserialize, Serialize};
use tracing::{debug, error, info};

use crate::error::{Result, SaveError};

/// Metadata record for a historical save slot snapshot.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SnapshotMeta {
    pub id: String,
    pub timestamp_secs: u64,
    pub label: String,
    pub slot_name: String,
    pub file_path: PathBuf,
    pub file_size: u64,
}

/// Directory name used to store snapshot timeline archives.
pub const SNAPSHOTS_DIR_NAME: &str = "_snapshots";

/// Resolves the directory where backups and snapshots should be written for a target save file.
/// If `FEFW_BACKUP_DIR` is set and accessible, that directory is used.
/// Otherwise, defaults to the save file's parent directory.
pub fn resolve_backup_dir(save_path: &Path) -> PathBuf {
    if let Ok(dir) = std::env::var("FEFW_BACKUP_DIR")
        && !dir.trim().is_empty()
    {
        let p = PathBuf::from(dir);
        if fs::create_dir_all(&p).is_ok() {
            return p;
        }
    }
    save_path
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .to_path_buf()
}

pub(crate) fn path_with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut os = path.as_os_str().to_os_string();
    os.push(suffix);
    PathBuf::from(os)
}

pub(crate) fn atomic_write(target: &Path, bytes: &[u8]) -> Result<()> {
    let tmp_path = path_with_suffix(target, ".tmp");
    if let Err(e) = fs::write(&tmp_path, bytes) {
        let _ = fs::remove_file(&tmp_path);
        return Err(SaveError::Io(e));
    }
    if let Err(e) = fs::rename(&tmp_path, target) {
        let _ = fs::remove_file(&tmp_path);
        return Err(SaveError::Io(e));
    }
    Ok(())
}

pub(crate) fn atomic_copy(source: &Path, target: &Path) -> Result<()> {
    let tmp_path = path_with_suffix(target, ".tmp");
    if let Err(e) = fs::copy(source, &tmp_path) {
        let _ = fs::remove_file(&tmp_path);
        return Err(SaveError::Io(e));
    }
    if let Err(e) = fs::rename(&tmp_path, target) {
        let _ = fs::remove_file(&tmp_path);
        return Err(SaveError::Io(e));
    }
    Ok(())
}

pub(crate) fn backup_once(target: &Path) -> Result<()> {
    if !target.exists() {
        return Ok(());
    }
    let backup_dir = resolve_backup_dir(target);
    let is_adjacent = backup_dir == target.parent().unwrap_or_else(|| Path::new("."));
    let bak_path = if is_adjacent {
        path_with_suffix(target, ".bak")
    } else {
        let slot_file_name = target
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("save");
        backup_dir.join(format!("{slot_file_name}.bak"))
    };

    if !bak_path.exists() {
        let tmp_path = path_with_suffix(&bak_path, ".tmp");
        if let Err(e) = fs::copy(target, &tmp_path) {
            let _ = fs::remove_file(&tmp_path);
            return Err(SaveError::Io(e));
        }
        if let Err(e) = fs::rename(&tmp_path, &bak_path) {
            let _ = fs::remove_file(&tmp_path);
            return Err(SaveError::Io(e));
        }
    }
    Ok(())
}

/// Create a new milestone snapshot of a save slot file.
///
/// # Errors
///
/// Returns an error when the source save is missing or the snapshot/metadata
/// files cannot be written.
pub fn create_snapshot(save_path: impl AsRef<Path>, label: &str) -> Result<SnapshotMeta> {
    let save_path = save_path.as_ref();
    if !save_path.exists() {
        return Err(SaveError::Io(std::io::Error::new(
            std::io::ErrorKind::NotFound,
            format!("Save file not found: {}", save_path.display()),
        )));
    }

    let backup_dir = resolve_backup_dir(save_path);
    let is_adjacent = backup_dir == save_path.parent().unwrap_or_else(|| Path::new("."));
    let snapshots_dir = if is_adjacent {
        backup_dir.join(SNAPSHOTS_DIR_NAME)
    } else {
        backup_dir.join("snapshots")
    };
    fs::create_dir_all(&snapshots_dir)?;

    let now_secs = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();

    let slot_name = save_path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("save")
        .to_string();

    let id = format!("{}_{}", slot_name, now_secs);
    let snapshot_file_name = format!("{}.snap", id);
    let target_path = snapshots_dir.join(&snapshot_file_name);

    atomic_copy(save_path, &target_path)?;
    let metadata = fs::metadata(&target_path)?;

    // Write a small companion metadata json (.meta.json)
    let meta = SnapshotMeta {
        id: id.clone(),
        timestamp_secs: now_secs,
        label: label.to_string(),
        slot_name,
        file_path: target_path.clone(),
        file_size: metadata.len(),
    };

    let meta_path = snapshots_dir.join(format!("{}.meta.json", id));
    let meta_json = serde_json::to_string_pretty(&meta).map_err(|e| {
        SaveError::Corrupted(format!("snapshot metadata serialization failed: {e}"))
    })?;
    if let Err(e) = atomic_write(&meta_path, meta_json.as_bytes()) {
        let _ = fs::remove_file(&target_path);
        return Err(e);
    }

    info!(
        id = %meta.id,
        slot = %meta.slot_name,
        size = meta.file_size,
        "created save snapshot archive"
    );

    Ok(meta)
}

/// List all snapshots available for the given save file.
///
/// # Errors
///
/// Returns an error when the snapshots directory cannot be read.
pub fn list_snapshots(save_path: impl AsRef<Path>) -> Result<Vec<SnapshotMeta>> {
    let save_path = save_path.as_ref();
    let backup_dir = resolve_backup_dir(save_path);
    let is_adjacent = backup_dir == save_path.parent().unwrap_or_else(|| Path::new("."));
    let snapshots_dir = if is_adjacent {
        backup_dir.join(SNAPSHOTS_DIR_NAME)
    } else {
        backup_dir.join("snapshots")
    };

    if !snapshots_dir.exists() {
        return Ok(Vec::new());
    }

    let slot_name = save_path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("save");

    let mut results = Vec::new();
    for entry in fs::read_dir(snapshots_dir)? {
        let entry = entry?;
        let p = entry.path();
        if p.extension().and_then(|e| e.to_str()) != Some("json") {
            continue;
        }
        let content = match fs::read_to_string(&p) {
            Ok(c) => c,
            Err(_) => continue,
        };
        if let Some(meta) = serde_json::from_str::<SnapshotMeta>(&content)
            .ok()
            .filter(|m| m.slot_name == slot_name && m.file_path.exists())
        {
            results.push(meta);
        }
    }

    results.sort_by_key(|s| std::cmp::Reverse(s.timestamp_secs));
    debug!(
        slot = slot_name,
        count = results.len(),
        "listed historical snapshots"
    );
    Ok(results)
}

/// Restore a milestone snapshot over a target save slot.
///
/// # Errors
///
/// Returns an error when the snapshot or target cannot be read or written.
pub fn restore_snapshot(snapshot: &SnapshotMeta, target_save_path: impl AsRef<Path>) -> Result<()> {
    if !snapshot.file_path.exists() {
        error!(
            snapshot_path = %snapshot.file_path.display(),
            "cannot restore snapshot: file does not exist"
        );
        return Err(SaveError::Io(std::io::Error::new(
            std::io::ErrorKind::NotFound,
            format!("Snapshot file not found: {}", snapshot.file_path.display()),
        )));
    }

    let target = target_save_path.as_ref();
    backup_once(target)?;
    atomic_copy(&snapshot.file_path, target)?;
    info!(
        id = %snapshot.id,
        target = %target.display(),
        "restored milestone snapshot to target save slot"
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_snapshot_lifecycle() {
        let temp_dir =
            std::env::temp_dir().join(format!("fefw_snapshot_test_{}", std::process::id()));
        fs::create_dir_all(&temp_dir).unwrap();
        let save_path = temp_dir.join("Chapter_01");
        fs::write(&save_path, b"ORIGINAL_SAVE_PAYLOAD").unwrap();

        // 1. Create snapshot
        let meta = create_snapshot(&save_path, "Before Boss Fight").expect("create snapshot");
        assert_eq!(meta.label, "Before Boss Fight");
        assert!(meta.file_path.exists());

        // 2. List snapshots
        let list = list_snapshots(&save_path).expect("list");
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].id, meta.id);

        // 3. Mutate save and rollback
        fs::write(&save_path, b"CORRUPTED_OVERWRITTEN_SAVE").unwrap();
        restore_snapshot(&meta, &save_path).expect("restore");
        assert_eq!(fs::read(&save_path).unwrap(), b"ORIGINAL_SAVE_PAYLOAD");
        assert_eq!(
            fs::read(path_with_suffix(&save_path, ".bak")).unwrap(),
            b"CORRUPTED_OVERWRITTEN_SAVE"
        );

        let _ = fs::remove_dir_all(temp_dir);
    }
}
