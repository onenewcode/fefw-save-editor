//! Version records and comparison models.

use serde::{Deserialize, Serialize};
use std::fmt;
use std::num::ParseIntError;

use fefw_core::domain::identity::{PathKey, WorkspaceId};
use fefw_core::infra::id::next_id;

/// Unique immutable version identity.
#[derive(Copy, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct VersionId(pub u64);

impl VersionId {
    pub fn new() -> Self {
        Self(next_id())
    }

    pub fn parse(s: &str) -> Result<Self, ParseIntError> {
        Ok(Self(s.parse()?))
    }
}

impl Default for VersionId {
    fn default() -> Self {
        Self::new()
    }
}

impl fmt::Debug for VersionId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "VersionId({})", self.0)
    }
}

impl fmt::Display for VersionId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// Provenance kind of a version.
#[derive(Copy, Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum VersionSourceKind {
    InitialBaseline,
    Save,
    Restore,
}

impl VersionSourceKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::InitialBaseline => "InitialBaseline",
            Self::Save => "Save",
            Self::Restore => "Restore",
        }
    }

    pub fn parse_str(s: &str) -> Option<Self> {
        match s {
            "InitialBaseline" => Some(Self::InitialBaseline),
            "Save" => Some(Self::Save),
            "Restore" => Some(Self::Restore),
            _ => None,
        }
    }
}

/// One managed file recorded in a version, embedded in the version record itself.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct VersionFileEntry {
    pub path_key: PathKey,
    pub display_path: String,
    pub content_sha256: [u8; 32],
    pub byte_len: u64,
}

/// Immutable record of a committed workspace folder version.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct VersionRecord {
    pub version_id: VersionId,
    pub workspace_id: WorkspaceId,
    pub display_number: u32,
    pub source_kind: VersionSourceKind,
    pub created_at: u64,
    pub manifest_hash: [u8; 32],
    pub previous_version_id: Option<VersionId>,
    pub restore_source_version_id: Option<VersionId>,
    /// Transaction id of the save/restore that produced this version, when it came from one.
    /// Recovery uses it to tell a committed transaction from an interrupted one.
    #[serde(default)]
    pub tx_id: Option<u64>,
    pub files: Vec<VersionFileEntry>,
}

impl VersionRecord {
    /// Finds the recorded file entry for a path.
    pub fn file(&self, path_key: &PathKey) -> Option<&VersionFileEntry> {
        self.files.iter().find(|f| &f.path_key == path_key)
    }
}

/// Difference status of a file between two versions.
#[derive(Copy, Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum FileDiffStatus {
    Added,
    Modified,
    Removed,
    Unchanged,
    Excluded,
}

/// Comparison entry for a single path in two versions.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct VersionComparisonEntry {
    pub path_key: PathKey,
    pub display_path: String,
    pub status: FileDiffStatus,
    pub left_sha256: Option<[u8; 32]>,
    pub right_sha256: Option<[u8; 32]>,
    pub left_len: Option<u64>,
    pub right_len: Option<u64>,
}

/// Two-version comparison structure. Both versions must belong to the same WorkspaceId!
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct VersionComparison {
    pub left_version: VersionRecord,
    pub right_version: VersionRecord,
    pub entries: Vec<VersionComparisonEntry>,
}
