//! Dynamic workspace reader with recursive enumeration and multi-round stability verification.

use sha2::{Digest, Sha256};
use std::collections::{HashMap, VecDeque};
use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::application::storage::workspace_reader::capture::{
    CapturedFile, CapturedWorkspace, compute_canonical_manifest_hash,
};
use crate::application::storage::workspace_reader::entry::{
    FileCapability, RegisteredEntry, RegisteredEntryType,
};
use fefw_core::domain::coverage::{CoveragePolicy, ExcludedObservation, VersionCoverage};
use fefw_core::domain::identity::{FileId, FolderGeneration, PathKey, WorkspaceId};
use fefw_core::error::SaveError;
use fefw_core::infra::container::SaveContainer;
use fefw_core::infra::id::next_id;

/// Configuration options for the workspace reader.
#[derive(Clone, Debug)]
pub struct WorkspaceReaderConfig {
    pub max_retries: usize,
    pub chunk_size: usize,
}

impl Default for WorkspaceReaderConfig {
    fn default() -> Self {
        Self {
            max_retries: 2,
            chunk_size: 64 * 1024, // 64 KiB
        }
    }
}

/// Enumeration result holding registered entries, excluded observations, and unresolved boundaries.
#[derive(Clone, Debug)]
pub struct EnumerationResult {
    pub entries: Vec<RegisteredEntry>,
    pub excluded: Vec<ExcludedObservation>,
    pub unresolved_boundaries: Vec<String>,
}

/// Workspace reader implementing the managed-files protocol.
pub struct WorkspaceReader {
    config: WorkspaceReaderConfig,
}

impl WorkspaceReader {
    pub fn new(config: WorkspaceReaderConfig) -> Self {
        Self { config }
    }

    pub fn with_default_config() -> Self {
        Self::new(WorkspaceReaderConfig::default())
    }

    /// Enumerate all entries in root recursively under the coverage policy.
    /// Excluded `Global` and `.bak` entries are classified before content operations.
    pub fn enumerate_entries(
        &self,
        root: &Path,
        policy: &CoveragePolicy,
    ) -> Result<EnumerationResult, SaveError> {
        let mut entries = Vec::new();
        let mut excluded = Vec::new();
        let mut unresolved_boundaries = Vec::new();

        let mut queue: VecDeque<PathBuf> = VecDeque::new();
        queue.push_back(root.to_path_buf());

        let mut next_file_id: u64 = 1;

        while let Some(current_dir) = queue.pop_front() {
            let read_dir = match fs::read_dir(&current_dir) {
                Ok(rd) => rd,
                Err(err) => {
                    let rel = current_dir.strip_prefix(root).unwrap_or(&current_dir);
                    unresolved_boundaries.push(format!(
                        "Cannot read directory {:?}: {}",
                        rel.display(),
                        err
                    ));
                    continue;
                }
            };

            for entry_res in read_dir {
                let entry = match entry_res {
                    Ok(e) => e,
                    Err(err) => {
                        unresolved_boundaries.push(format!("Error reading dir entry: {}", err));
                        continue;
                    }
                };

                let entry_path = entry.path();
                let rel_path = match entry_path.strip_prefix(root) {
                    Ok(p) => p,
                    Err(_) => continue,
                };

                let path_key = match PathKey::from_relative_path(rel_path) {
                    Ok(pk) => pk,
                    Err(err) => {
                        unresolved_boundaries.push(format!(
                            "Invalid path key for {:?}: {}",
                            rel_path.display(),
                            err
                        ));
                        continue;
                    }
                };

                // Check policy exclusion BEFORE any content operations
                if let Some(policy_reason) = policy.exclusion_reason(&path_key) {
                    let meta = fs::symlink_metadata(&entry_path).ok();
                    let (exists, file_type, byte_len, modified, err_msg) = if let Some(m) = meta {
                        let ft = if m.is_dir() {
                            Some("directory".to_string())
                        } else if m.is_file() {
                            Some("regular_file".to_string())
                        } else if m.is_symlink() {
                            Some("symlink".to_string())
                        } else {
                            Some("special".to_string())
                        };
                        let mtime = m
                            .modified()
                            .ok()
                            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                            .map(|d| d.as_secs());
                        (true, ft, Some(m.len()), mtime, None)
                    } else {
                        (
                            false,
                            None,
                            None,
                            None,
                            Some("Metadata unavailable".to_string()),
                        )
                    };

                    excluded.push(ExcludedObservation {
                        path_key: path_key.clone(),
                        display_path: path_key.display_path(),
                        policy_reason: policy_reason.to_string(),
                        exists,
                        file_type,
                        byte_len,
                        modified_timestamp: modified,
                        metadata_error: err_msg,
                        observed_at: SystemTime::now()
                            .duration_since(UNIX_EPOCH)
                            .map(|d| d.as_secs())
                            .unwrap_or(0),
                    });

                    // CRITICAL: If the excluded item is a directory, DO NOT traverse its subtree!
                    continue;
                }

                // Query metadata without following symlinks
                let metadata = match fs::symlink_metadata(&entry_path) {
                    Ok(m) => m,
                    Err(err) => {
                        unresolved_boundaries.push(format!(
                            "Cannot read metadata for {:?}: {}",
                            rel_path.display(),
                            err
                        ));
                        continue;
                    }
                };

                if metadata.is_dir() {
                    queue.push_back(entry_path);
                } else if metadata.is_symlink() {
                    unresolved_boundaries.push(format!(
                        "Symlink or reparse point detected at {:?}",
                        rel_path.display()
                    ));
                    entries.push(RegisteredEntry {
                        file_id: FileId(next_file_id),
                        path_key: path_key.clone(),
                        display_path: path_key.display_path(),
                        entry_type: RegisteredEntryType::Symlink("symlink".to_string()),
                        byte_len: Some(metadata.len()),
                        modified: None,
                        capability: FileCapability::ReadOnlyRaw,
                    });
                    next_file_id += 1;
                } else if metadata.is_file() {
                    let mtime = metadata
                        .modified()
                        .ok()
                        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                        .map(|d| d.as_secs());

                    let display = path_key.display_path();
                    let capability = if display.ends_with(".bak")
                        || display.contains("_snapshots/")
                        || display.contains(".tmp")
                    {
                        FileCapability::ProtectedAuxiliary
                    } else {
                        FileCapability::ReadOnlyRaw // will be refined upon reading bytes
                    };

                    entries.push(RegisteredEntry {
                        file_id: FileId(next_file_id),
                        path_key: path_key.clone(),
                        display_path: display,
                        entry_type: RegisteredEntryType::ManagedRegularFile,
                        byte_len: Some(metadata.len()),
                        modified: mtime,
                        capability,
                    });
                    next_file_id += 1;
                } else {
                    unresolved_boundaries.push(format!(
                        "Special node (FIFO/socket/device) at {:?}",
                        rel_path.display()
                    ));
                }
            }
        }

        // Sort entries deterministically by PathKey
        entries.sort_by(|a, b| a.path_key.cmp(&b.path_key));

        Ok(EnumerationResult {
            entries,
            excluded,
            unresolved_boundaries,
        })
    }

    /// Read raw file bytes and compute SHA-256 and capability.
    pub fn read_managed_file(
        &self,
        full_path: &Path,
        file_id: FileId,
        path_key: PathKey,
    ) -> Result<CapturedFile, SaveError> {
        let mut bytes = Vec::new();
        let (byte_len, content_sha256) = self.read_hashed(full_path, |chunk| {
            bytes.extend_from_slice(chunk);
        })?;
        let display_path = path_key.display_path();
        let capability = classify_managed_file(&path_key, &bytes, Some(full_path.to_path_buf()));

        Ok(CapturedFile {
            file_id,
            path_key,
            display_path,
            byte_len,
            content_sha256,
            bytes,
            capability,
        })
    }

    /// Streams a file once; verification can discard chunks instead of retaining and decoding it.
    fn read_hashed(
        &self,
        path: &Path,
        mut on_chunk: impl FnMut(&[u8]),
    ) -> Result<(u64, [u8; 32]), SaveError> {
        let mut file = File::open(path)?;
        let mut hasher = Sha256::new();
        let mut byte_len = 0;
        let mut buffer = vec![0; self.config.chunk_size.max(1)];
        loop {
            let count = file.read(&mut buffer)?;
            if count == 0 {
                break;
            }
            let chunk = &buffer[..count];
            hasher.update(chunk);
            byte_len += count as u64;
            on_chunk(chunk);
        }
        Ok((byte_len, hasher.finalize().into()))
    }

    /// Performs multi-round stable capture of the workspace folder.
    pub fn capture_workspace(
        &self,
        root: &Path,
        workspace_id: WorkspaceId,
        folder_generation: FolderGeneration,
        policy: &CoveragePolicy,
    ) -> Result<CapturedWorkspace, SaveError> {
        if !root.is_dir() {
            return Err(SaveError::Io(io::Error::new(
                io::ErrorKind::NotFound,
                format!("Workspace root directory does not exist: {:?}", root),
            )));
        }

        let start_time = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);

        let mut retries = 0;
        loop {
            // E0: initial enumeration
            let enum_e0 = self.enumerate_entries(root, policy)?;

            // R1: read managed files
            let mut captured_files = Vec::new();
            for entry in &enum_e0.entries {
                if entry.entry_type == RegisteredEntryType::ManagedRegularFile {
                    let full_path = entry.path_key.to_path_buf(root)?;
                    let cf =
                        self.read_managed_file(&full_path, entry.file_id, entry.path_key.clone())?;
                    captured_files.push(cf);
                }
            }

            // E1: intermediate enumeration to detect added/deleted/changed files
            let enum_e1 = self.enumerate_entries(root, policy)?;
            if !Self::manifests_match(&enum_e0.entries, &enum_e1.entries) {
                if retries < self.config.max_retries {
                    retries += 1;
                    continue;
                } else {
                    return Err(SaveError::Corrupted(
                        "UnstableSource: Directory changed during reading window (E0 != E1)"
                            .to_string(),
                    ));
                }
            }

            // R2: content re-verification (re-hash check)
            let mut hash_mismatch = false;
            for cf in &captured_files {
                let full_path = cf.path_key.to_path_buf(root)?;
                let (byte_len, content_sha256) = self.read_hashed(&full_path, |_| {})?;
                if content_sha256 != cf.content_sha256 || byte_len != cf.byte_len {
                    hash_mismatch = true;
                    break;
                }
            }

            if hash_mismatch {
                if retries < self.config.max_retries {
                    retries += 1;
                    continue;
                } else {
                    return Err(SaveError::Corrupted(
                        "UnstableSource: File contents changed during reading window (R1 != R2)"
                            .to_string(),
                    ));
                }
            }

            // E2: final enumeration check
            let enum_e2 = self.enumerate_entries(root, policy)?;
            if !Self::manifests_match(&enum_e0.entries, &enum_e2.entries) {
                if retries < self.config.max_retries {
                    retries += 1;
                    continue;
                } else {
                    return Err(SaveError::Corrupted(
                        "UnstableSource: Directory changed during reading window (E0 != E2)"
                            .to_string(),
                    ));
                }
            }

            let end_time = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_secs())
                .unwrap_or(0);

            let manifest_hash = compute_canonical_manifest_hash(&captured_files);

            let coverage = VersionCoverage {
                policy_id: policy.policy_id.clone(),
                exclusion_rule_description: policy.description.clone(),
                excluded_observations: enum_e0.excluded.clone(),
                managed_file_count: captured_files.len(),
                excluded_item_count: enum_e0.excluded.len(),
                unresolved_boundaries: enum_e0.unresolved_boundaries.clone(),
                observed_at_start: start_time,
                observed_at_end: end_time,
            };

            return Ok(CapturedWorkspace {
                capture_id: next_id(),
                workspace_id,
                root_path: root.to_path_buf(),
                folder_generation,
                coverage,
                files: captured_files,
                excluded: enum_e0.excluded,
                unresolved_boundaries: enum_e0.unresolved_boundaries,
                manifest_hash,
            });
        }
    }

    fn manifests_match(a: &[RegisteredEntry], b: &[RegisteredEntry]) -> bool {
        if a.len() != b.len() {
            return false;
        }
        let a_map: HashMap<&PathKey, Option<u64>> =
            a.iter().map(|e| (&e.path_key, e.byte_len)).collect();
        for e in b {
            if a_map.get(&e.path_key) != Some(&e.byte_len) {
                return false;
            }
        }
        true
    }
}

/// Classifies bytes already verified as part of a managed workspace.
pub(crate) fn classify_managed_file(
    path_key: &PathKey,
    bytes: &[u8],
    source: Option<PathBuf>,
) -> FileCapability {
    let display_path = path_key.display_path();
    if display_path.ends_with(".bak")
        || display_path.contains("_snapshots/")
        || display_path.contains(".tmp")
    {
        return FileCapability::ProtectedAuxiliary;
    }
    match SaveContainer::from_bytes(bytes.to_vec(), source) {
        Ok(_) => FileCapability::DomainEditable,
        Err(SaveError::InvalidMagic { .. }) => FileCapability::UnknownFormat,
        Err(error) => FileCapability::DecodingFailed(error.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs::File;
    use std::io::Write;

    #[test]
    fn test_workspace_reader_global_exclusion() {
        let temp_dir = tempfile::tempdir().unwrap();
        let root = temp_dir.path();

        // 1. Root Global (should be excluded without reading)
        let global_path = root.join("Global");
        {
            let mut f = File::create(&global_path).unwrap();
            f.write_all(b"SECRET_GLOBAL_BYTES").unwrap();
        }

        // 2. Normal Auto file (managed)
        let auto_path = root.join("Auto");
        {
            let mut f = File::create(&auto_path).unwrap();
            f.write_all(b"VALID_AUTO_BYTES").unwrap();
        }

        // 3. Subdir Global (managed, NOT excluded)
        let subdir = root.join("subdir");
        fs::create_dir(&subdir).unwrap();
        let sub_global = subdir.join("Global");
        {
            let mut f = File::create(&sub_global).unwrap();
            f.write_all(b"SUBDIR_GLOBAL_BYTES").unwrap();
        }

        // 4. Dotfile (managed) and backup file (excluded)
        let dot_file = root.join(".hidden");
        {
            let mut f = File::create(&dot_file).unwrap();
            f.write_all(b"DOTFILE_BYTES").unwrap();
        }
        let bak_file = root.join("Auto.bak");
        {
            let mut f = File::create(&bak_file).unwrap();
            f.write_all(b"BAK_BYTES").unwrap();
        }

        let reader = WorkspaceReader::with_default_config();
        let policy = CoveragePolicy::managed_files_v2();

        let captured = reader
            .capture_workspace(
                root,
                WorkspaceId::new(),
                FolderGeneration::initial(),
                &policy,
            )
            .unwrap();

        // Check exclusions: root Global and backup file never enter the managed set.
        assert_eq!(captured.excluded.len(), 2);
        let excluded_paths: Vec<_> = captured
            .excluded
            .iter()
            .map(|item| item.display_path.as_str())
            .collect();
        assert!(excluded_paths.contains(&"Global"));
        assert!(excluded_paths.contains(&"Auto.bak"));

        // Check managed files: Auto, subdir/Global, .hidden (3 files)
        assert_eq!(captured.files.len(), 3);
        let paths: Vec<String> = captured
            .files
            .iter()
            .map(|f| f.display_path.clone())
            .collect();
        assert!(paths.contains(&"Auto".to_string()));
        assert!(paths.contains(&"subdir/Global".to_string()));
        assert!(paths.contains(&".hidden".to_string()));
        assert!(!paths.contains(&"Auto.bak".to_string()));

        // Confirm exclusions are not in captured files.
        assert!(!paths.contains(&"Global".to_string()));
    }
}
