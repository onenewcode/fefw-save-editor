//! Captured workspace representations, manifests, and baseline tokens.

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::PathBuf;
use uuid::Uuid;

use crate::app::workspace::coverage::{ExcludedObservation, VersionCoverage};
use crate::app::workspace::identity::{FileId, FolderGeneration, PathKey, SessionId, WorkspaceId};
use crate::infra::workspace_reader::entry::FileCapability;

/// A fully read, verified, and content-addressed file in a workspace capture.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct CapturedFile {
    pub file_id: FileId,
    pub path_key: PathKey,
    pub display_path: String,
    pub byte_len: u64,
    pub content_sha256: [u8; 32],
    #[serde(skip)]
    pub bytes: Vec<u8>,
    pub capability: FileCapability,
}

impl CapturedFile {
    pub fn hex_sha256(&self) -> String {
        hex_digest(&self.content_sha256)
    }
}

/// Immutable multi-file capture representing an observed on-disk folder state.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct CapturedWorkspace {
    pub capture_id: Uuid,
    pub workspace_id: WorkspaceId,
    pub root_path: PathBuf,
    pub folder_generation: FolderGeneration,
    pub coverage: VersionCoverage,
    pub files: Vec<CapturedFile>,
    pub excluded: Vec<ExcludedObservation>,
    pub unresolved_boundaries: Vec<String>,
    pub manifest_hash: [u8; 32],
}

impl CapturedWorkspace {
    pub fn hex_manifest_hash(&self) -> String {
        hex_digest(&self.manifest_hash)
    }

    /// Finds a captured file by relative path key.
    pub fn get_file_by_path(&self, path_key: &PathKey) -> Option<&CapturedFile> {
        self.files.iter().find(|f| &f.path_key == path_key)
    }

    /// Finds a captured file by FileId.
    pub fn get_file_by_id(&self, file_id: FileId) -> Option<&CapturedFile> {
        self.files.iter().find(|f| f.file_id == file_id)
    }

    /// Checks if there are any unresolved directory or permission boundaries.
    pub fn is_browse_only(&self) -> bool {
        !self.unresolved_boundaries.is_empty()
    }
}

/// Manifest entry used for deterministic canonical encoding.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Debug, Serialize, Deserialize)]
pub struct CanonicalManifestEntry {
    pub path_key: PathKey,
    pub byte_len: u64,
    pub content_sha256: [u8; 32],
}

/// Compute the deterministic canonical manifest hash over all managed files.
/// Manifest entries are sorted deterministically by PathKey.
pub fn compute_canonical_manifest_hash(files: &[CapturedFile]) -> [u8; 32] {
    let mut entries: Vec<CanonicalManifestEntry> = files
        .iter()
        .map(|f| CanonicalManifestEntry {
            path_key: f.path_key.clone(),
            byte_len: f.byte_len,
            content_sha256: f.content_sha256,
        })
        .collect();

    entries.sort_by(|a, b| a.path_key.cmp(&b.path_key));

    let mut hasher = Sha256::new();
    hasher.update(b"managed-manifest-v1\n");
    hasher.update((entries.len() as u64).to_le_bytes());

    for entry in &entries {
        for comp in entry.path_key.components() {
            hasher.update((comp.len() as u32).to_le_bytes());
            hasher.update(comp);
        }
        hasher.update(b"\0");
        hasher.update(entry.byte_len.to_le_bytes());
        hasher.update(entry.content_sha256);
    }

    hasher.finalize().into()
}

/// Token passed to the save transaction coordinator to verify baseline consistency.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct BaselineToken {
    pub workspace_id: WorkspaceId,
    pub session_id: SessionId,
    pub folder_generation: FolderGeneration,
    pub coverage_policy_id: String,
    pub coverage_policy_hash: [u8; 32],
    pub manifest_hash: [u8; 32],
    pub file_manifests: Vec<(PathKey, FileId, [u8; 32], u64)>,
}

fn hex_digest(bytes: &[u8; 32]) -> String {
    let mut s = String::with_capacity(64);
    for b in bytes {
        use std::fmt::Write;
        let _ = write!(s, "{:02x}", b);
    }
    s
}
