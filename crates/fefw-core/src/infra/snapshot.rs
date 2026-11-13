//! Shared persistence helpers: Atomic writing, safe copying, and single-file backups.

use std::fs;
use std::io::{self, ErrorKind, Write};
use std::path::{Path, PathBuf};

use crate::error::{Result, SaveError};

/// Resolves the directory where backups should be written for a target save file.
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
    let (tmp_path, mut file) = unique_temp_file(target)?;
    if let Err(e) = file.write_all(bytes).and_then(|_| file.flush()) {
        let _ = fs::remove_file(&tmp_path);
        return Err(SaveError::Io(e));
    }
    drop(file);
    if let Err(e) = fs::rename(&tmp_path, target) {
        let _ = fs::remove_file(&tmp_path);
        return Err(SaveError::Io(e));
    }
    Ok(())
}

/// Copies `source` into `target` through a unique sibling temporary file and rename.
///
/// Used by the application storage layer for rollback pre-images; no directory sync
/// is performed.
pub fn atomic_copy(source: &Path, target: &Path) -> Result<()> {
    let (tmp_path, mut file) = unique_temp_file(target)?;
    let copy_result = fs::File::open(source).and_then(|mut source_file| {
        io::copy(&mut source_file, &mut file)?;
        file.flush()
    });
    if let Err(e) = copy_result {
        let _ = fs::remove_file(&tmp_path);
        return Err(SaveError::Io(e));
    }
    drop(file);
    if let Err(e) = fs::rename(&tmp_path, target) {
        let _ = fs::remove_file(&tmp_path);
        return Err(SaveError::Io(e));
    }
    Ok(())
}

/// Result of a one-time backup: the path actually written (or targeted) and whether
/// this call created it, so callers can log the real location.
pub(crate) struct BackupOutcome {
    pub(crate) path: PathBuf,
    pub(crate) created: bool,
}

pub(crate) fn backup_once(target: &Path) -> Result<BackupOutcome> {
    if !target.exists() {
        return Ok(BackupOutcome {
            path: PathBuf::new(),
            created: false,
        });
    }
    let backup_dir = resolve_backup_dir(target);
    backup_into(target, &backup_dir)
}

/// Back a target up once into an explicit backup directory (no environment lookup).
fn backup_into(target: &Path, backup_dir: &Path) -> Result<BackupOutcome> {
    let bak_path = compute_backup_path(target, backup_dir)?;
    let created = if !bak_path.exists() {
        atomic_copy(target, &bak_path)?;
        true
    } else {
        false
    };
    Ok(BackupOutcome {
        path: bak_path,
        created,
    })
}

/// Resolve the backup path for `target` under `backup_dir`.
///
/// Adjacent backups stay `<file>.bak`. When an external backup directory is used, the
/// backup lives under a per-source-directory subdirectory keyed by the normalized parent
/// path, so two slots that share a file name (for example `A/Auto` and `B/Auto`) no
/// longer collide on a single flat `<name>.bak`.
fn compute_backup_path(target: &Path, backup_dir: &Path) -> Result<PathBuf> {
    let parent = target.parent().unwrap_or_else(|| Path::new("."));
    if backup_dir == parent {
        return Ok(path_with_suffix(target, ".bak"));
    }
    let canonical_parent = parent
        .canonicalize()
        .unwrap_or_else(|_| parent.to_path_buf());
    let dir_key = format!(
        "{:08x}",
        crate::infra::hash::id_hash(&canonical_parent.to_string_lossy())
    );
    let slot_dir = backup_dir.join(dir_key);
    fs::create_dir_all(&slot_dir).map_err(SaveError::Io)?;
    let file_name = target.file_name().ok_or_else(|| {
        SaveError::Io(io::Error::new(
            ErrorKind::InvalidInput,
            "backup target has no file name",
        ))
    })?;
    let mut leaf = file_name.to_os_string();
    leaf.push(".bak");
    Ok(slot_dir.join(leaf))
}

fn unique_temp_file(target: &Path) -> Result<(PathBuf, fs::File)> {
    for sequence in 0..u16::MAX {
        let suffix = format!(".{}.{}.tmp", std::process::id(), sequence);
        let path = path_with_suffix(target, &suffix);
        match fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
        {
            Ok(file) => return Ok((path, file)),
            Err(error) if error.kind() == ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(SaveError::Io(error)),
        }
    }
    Err(SaveError::Io(io::Error::other(
        "could not reserve a unique temporary path",
    )))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_atomic_write_and_copy() {
        let temp_dir =
            std::env::temp_dir().join(format!("fefw_atomic_test_{}", std::process::id()));
        fs::create_dir_all(&temp_dir).expect("create temp dir");
        let save_path = temp_dir.join("Chapter_01");

        atomic_write(&save_path, b"ORIGINAL_SAVE_PAYLOAD").expect("exercise atomic write");
        assert_eq!(
            fs::read(&save_path).expect("read save"),
            b"ORIGINAL_SAVE_PAYLOAD"
        );

        let copy_path = temp_dir.join("Chapter_01_copy");
        atomic_copy(&save_path, &copy_path).expect("atomic copy");
        assert_eq!(
            fs::read(&copy_path).expect("read copy"),
            b"ORIGINAL_SAVE_PAYLOAD"
        );

        backup_once(&save_path).expect("backup once");
        let bak_path = path_with_suffix(&save_path, ".bak");
        assert!(bak_path.exists());
        assert_eq!(
            fs::read(&bak_path).expect("read bak"),
            b"ORIGINAL_SAVE_PAYLOAD"
        );

        let _ = fs::remove_dir_all(temp_dir);
    }

    #[test]
    fn test_atomic_write_uses_unique_temporary_and_cleans_up() {
        let temp_dir = std::env::temp_dir().join(format!(
            "fefw_snapshot_metadata_test_{}",
            std::process::id()
        ));
        fs::create_dir_all(&temp_dir).expect("create temp dir");
        let save_path = temp_dir.join("Chapter_01");
        fs::write(&save_path, b"ORIGINAL_SAVE_PAYLOAD").expect("write save");

        atomic_write(&save_path, b"ORIGINAL_SAVE_PAYLOAD").expect("exercise atomic write");
        assert_eq!(
            fs::read(&save_path).expect("read save"),
            b"ORIGINAL_SAVE_PAYLOAD"
        );
        assert!(
            fs::read_dir(&temp_dir)
                .expect("read temp dir")
                .all(|entry| !entry
                    .expect("entry")
                    .file_name()
                    .to_string_lossy()
                    .ends_with(".tmp"))
        );

        let _ = fs::remove_dir_all(temp_dir);
    }

    #[test]
    fn test_external_backup_isolates_same_named_slots() {
        let base = std::env::temp_dir().join(format!(
            "fefw_snapshot_external_backup_{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&base);
        let backups = base.join("backups");
        let dir_a = base.join("A");
        let dir_b = base.join("B");
        for dir in [&dir_a, &dir_b, &backups] {
            fs::create_dir_all(dir).expect("create directory");
        }
        fs::write(dir_a.join("Auto"), b"A-round-1").expect("write A");
        fs::write(dir_b.join("Auto"), b"B-round-1").expect("write B");

        let a1 = backup_into(&dir_a.join("Auto"), &backups).expect("backup A");
        let b1 = backup_into(&dir_b.join("Auto"), &backups).expect("backup B");
        assert_ne!(a1.path, b1.path, "same-named slots must not share a backup");
        assert_eq!(a1.path.file_name().unwrap(), "Auto.bak");
        assert_eq!(b1.path.file_name().unwrap(), "Auto.bak");
        assert_eq!(fs::read(&a1.path).expect("read A bak"), b"A-round-1");
        assert_eq!(fs::read(&b1.path).expect("read B bak"), b"B-round-1");

        fs::write(dir_a.join("Auto"), b"A-round-2").expect("rewrite A");
        fs::write(dir_b.join("Auto"), b"B-round-2").expect("rewrite B");
        let a2 = backup_into(&dir_a.join("Auto"), &backups).expect("backup A again");
        let b2 = backup_into(&dir_b.join("Auto"), &backups).expect("backup B again");
        assert!(
            !a2.created && !b2.created,
            "one-time backup must not overwrite"
        );
        assert_eq!(fs::read(&a2.path).expect("read A bak"), b"A-round-1");
        assert_eq!(fs::read(&b2.path).expect("read B bak"), b"B-round-1");

        let _ = fs::remove_dir_all(&base);
    }
}
