//! Clean native save export pipeline and atomic publishing.

use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};

use crate::application::storage::history::HistoryRepository;
use crate::application::storage::history::version::VersionId;
use crate::application::storage::persist::sync_directory;
use fefw_core::error::{Result, SaveError};
use fefw_core::infra::id::next_id;

/// Resulting export package information.
#[derive(Debug, Clone)]
pub struct ExportPackage {
    pub package_root: PathBuf,
    pub files_dir: PathBuf,
}

/// Coordinator for managing atomic exports.
pub struct ExportCoordinator;

impl ExportCoordinator {
    /// Exports a version into an atomically published directory of clean save files.
    pub fn export_version(
        history: &HistoryRepository,
        version_id: VersionId,
        destination_dir: &Path,
        display_name: &str,
    ) -> Result<ExportPackage> {
        let record = history
            .get_version(version_id)?
            .ok_or_else(|| SaveError::Corrupted(format!("Version {} not found", version_id)))?;

        let export_item_id = next_id();

        if !destination_dir.exists() {
            fs::create_dir_all(destination_dir).map_err(|error| {
                SaveError::Corrupted(format!("Failed to create destination dir: {error}"))
            })?;
            sync_directory(destination_dir)?;
        }

        let final_dir = destination_dir.join(format!("{display_name}-{export_item_id}"));
        if final_dir.exists() {
            return Err(SaveError::Corrupted(format!(
                "Export collision: destination {:?} already exists",
                final_dir
            )));
        }

        let staging_dir = destination_dir.join(format!(".{display_name}-{export_item_id}.tmp"));
        if staging_dir.exists() {
            let _ = fs::remove_dir_all(&staging_dir);
        }
        fs::create_dir_all(&staging_dir).map_err(|error| {
            SaveError::Corrupted(format!("Failed to create export staging dir: {error}"))
        })?;

        for entry in &record.files {
            let file_bytes = history.read_file_bytes(&entry.content_sha256)?;
            let target_file_path = staging_dir.join(entry.path_key.as_relative_path());

            if let Some(parent) = target_file_path.parent()
                && !parent.exists()
            {
                fs::create_dir_all(parent).map_err(|error| {
                    SaveError::Corrupted(format!("Failed to create dir: {error}"))
                })?;
                sync_directory(parent)?;
            }

            let mut file = File::create(&target_file_path).map_err(|error| {
                SaveError::Corrupted(format!("Failed to create export file: {error}"))
            })?;
            file.write_all(&file_bytes).map_err(|error| {
                SaveError::Corrupted(format!("Failed to write export file: {error}"))
            })?;
            file.sync_all().map_err(|error| {
                SaveError::Corrupted(format!("Failed to sync export file: {error}"))
            })?;
        }

        sync_directory(&staging_dir)?;
        fs::rename(&staging_dir, &final_dir).map_err(|error| {
            SaveError::Corrupted(format!("Failed to rename export package: {error}"))
        })?;
        sync_directory(destination_dir)?;

        Ok(ExportPackage {
            package_root: final_dir.clone(),
            files_dir: final_dir,
        })
    }
}
