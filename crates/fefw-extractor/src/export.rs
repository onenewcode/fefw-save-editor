//! Atomic publication of already validated language archives.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};

use fefw_core::{Result, SaveError};

use crate::diagnostics::{ExtractionReport, is_safe_path_component};

static NEXT_TEMP: AtomicU64 = AtomicU64::new(0);

pub(crate) fn write_language(
    root: &Path,
    language: &str,
    bytes: &[u8],
    report: &mut ExtractionReport,
) -> Result<()> {
    write_artifact(root, language, "catalog.rkyv", bytes, report)
}

pub(crate) fn write_common(root: &Path, bytes: &[u8], report: &mut ExtractionReport) -> Result<()> {
    write_file_in_dir(&root.join("common"), "common", "common.rkyv", bytes, report)
}

pub(crate) fn write_report(
    root: &Path,
    language: &str,
    catalog_sha256: &str,
    bytes: &[u8],
    report: &mut ExtractionReport,
) -> Result<()> {
    if catalog_sha256.len() != 64
        || !catalog_sha256
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
    {
        return Err(SaveError::Corrupted(
            "invalid catalog digest for extraction report".to_owned(),
        ));
    }
    write_artifact(
        root,
        language,
        &format!("extraction-report-{catalog_sha256}.json"),
        bytes,
        report,
    )
}

fn write_artifact(
    root: &Path,
    language: &str,
    filename: &str,
    bytes: &[u8],
    report: &mut ExtractionReport,
) -> Result<()> {
    if !is_safe_path_component(language) {
        return Err(SaveError::Corrupted("unsafe_language_code".to_owned()));
    }
    write_file_in_dir(&root.join(language), language, filename, bytes, report)
}

fn write_file_in_dir(
    directory: &Path,
    language: &str,
    filename: &str,
    bytes: &[u8],
    report: &mut ExtractionReport,
) -> Result<()> {
    match fs::symlink_metadata(directory) {
        Ok(metadata) if !metadata.is_dir() || metadata.file_type().is_symlink() => {
            return Err(SaveError::Corrupted(format!(
                "{} is not a plain directory",
                directory.display()
            )));
        }
        Ok(_) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            fs::create_dir_all(directory)?
        }
        Err(error) => return Err(error.into()),
    }
    let destination = directory.join(filename);
    match fs::symlink_metadata(&destination) {
        Ok(metadata) if !metadata.is_file() || metadata.file_type().is_symlink() => {
            return Err(SaveError::Corrupted(format!(
                "{} is not a plain file",
                destination.display()
            )));
        }
        Ok(_) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(error.into()),
    }
    let temporary = directory.join(format!(
        ".{filename}.{}.{}.tmp",
        std::process::id(),
        NEXT_TEMP.fetch_add(1, Ordering::Relaxed)
    ));
    let mut file = OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(&temporary)?;
    let outcome = (|| {
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        if fs::read(&temporary)? != bytes {
            return Err(SaveError::Corrupted(
                "catalog archive read-back mismatch".to_owned(),
            ));
        }
        fs::rename(&temporary, &destination)?;
        Ok(())
    })();
    if let Err(error) = &outcome {
        let _ = fs::remove_file(&temporary);
        report.fatal(
            "export",
            "rkyv_write_failed",
            "aborting language export",
            format!(
                "language={language}, path={}, error={error}",
                destination.display()
            ),
        );
    }
    outcome
}

#[cfg(test)]
mod tests {
    use super::*;

    fn directory() -> std::path::PathBuf {
        let path = std::env::temp_dir().join(format!(
            "fefw_export_{}_{}",
            std::process::id(),
            NEXT_TEMP.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&path).expect("create test directory");
        path
    }

    #[test]
    fn publishes_read_back_bytes_without_temporary_files() {
        let root = directory();
        let mut report = ExtractionReport::default();
        write_language(&root, "zh", b"first", &mut report).expect("first archive");
        write_language(&root, "zh", b"second", &mut report).expect("replace archive");
        assert_eq!(
            fs::read(root.join("zh/catalog.rkyv")).expect("read archive"),
            b"second"
        );
        assert_eq!(
            fs::read_dir(root.join("zh"))
                .expect("read directory")
                .count(),
            1
        );
        fs::remove_dir_all(root).expect("clean up");
    }

    #[test]
    fn rejects_reserved_and_escaping_languages_before_writing() {
        let root = directory();
        for language in ["common", "../escape", "", "a/b"] {
            assert!(
                write_language(&root, language, b"bytes", &mut ExtractionReport::default())
                    .is_err()
            );
        }
        assert_eq!(fs::read_dir(&root).expect("read directory").count(), 0);
        fs::remove_dir_all(root).expect("clean up");
    }

    #[cfg(unix)]
    #[test]
    fn rejects_linked_language_and_archive_targets() {
        let root = directory();
        let target = root.join("target");
        fs::create_dir(&target).expect("target directory");
        std::os::unix::fs::symlink(&target, root.join("en")).expect("language link");
        assert!(write_language(&root, "en", b"bytes", &mut ExtractionReport::default()).is_err());
        fs::create_dir(root.join("ja")).expect("language directory");
        let original = target.join("original");
        fs::write(&original, b"original").expect("target file");
        std::os::unix::fs::symlink(&original, root.join("ja/catalog.rkyv")).expect("archive link");
        assert!(write_language(&root, "ja", b"bytes", &mut ExtractionReport::default()).is_err());
        assert_eq!(fs::read(original).expect("original remains"), b"original");
        fs::remove_dir_all(root).expect("clean up");
    }
}
