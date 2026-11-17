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

pub(crate) fn atomic_copy(source: &Path, target: &Path) -> Result<()> {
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
        atomic_copy(target, &bak_path)?;
    }
    Ok(())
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
}
