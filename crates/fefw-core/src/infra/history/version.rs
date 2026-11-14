//! Version records, state lifecycles, and comparison models.

use serde::{Deserialize, Serialize};
use std::fmt;
use uuid::Uuid;

use crate::app::workspace::identity::{PathKey, WorkspaceId};

/// Unique immutable version identity.
#[derive(Copy, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct VersionId(pub Uuid);

impl VersionId {
    pub fn new() -> Self {
        Self(Uuid::new_v4())
    }

    pub fn parse(s: &str) -> Result<Self, uuid::Error> {
        Ok(Self(Uuid::parse_str(s)?))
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
    ExternalObservation,
    Restore,
}

impl VersionSourceKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::InitialBaseline => "InitialBaseline",
            Self::Save => "Save",
            Self::ExternalObservation => "ExternalObservation",
            Self::Restore => "Restore",
        }
    }

    pub fn parse_str(s: &str) -> Option<Self> {
        match s {
            "InitialBaseline" => Some(Self::InitialBaseline),
            "Save" => Some(Self::Save),
            "ExternalObservation" => Some(Self::ExternalObservation),
            "Restore" => Some(Self::Restore),
            _ => None,
        }
    }
}

/// Lifecycle visibility state of a version.
#[derive(Copy, Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum VersionState {
    Active,
    Trash,
    Purged,
}

impl VersionState {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Active => "Active",
            Self::Trash => "Trash",
            Self::Purged => "Purged",
        }
    }

    pub fn parse_str(s: &str) -> Option<Self> {
        match s {
            "Active" => Some(Self::Active),
            "Trash" => Some(Self::Trash),
            "Purged" => Some(Self::Purged),
            _ => None,
        }
    }

    pub fn is_active(&self) -> bool {
        matches!(self, Self::Active)
    }

    pub fn is_trash(&self) -> bool {
        matches!(self, Self::Trash)
    }

    pub fn is_purged(&self) -> bool {
        matches!(self, Self::Purged)
    }
}

/// Immutable record of a committed workspace folder version.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct VersionRecord {
    pub version_id: VersionId,
    pub workspace_uuid: WorkspaceId,
    pub tx_id: Uuid,
    pub display_number: u32,
    pub source_kind: VersionSourceKind,
    pub created_at: u64,
    pub manifest_hash: [u8; 32],
    pub coverage_policy_id: String,
    pub coverage_policy_hash: [u8; 32],
    pub previous_version_id: Option<VersionId>,
    pub restore_source_version_id: Option<VersionId>,
    pub state: VersionState,
    pub note: Option<String>,
    pub annotation_revision: u32,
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

/// Restore path result representing source availability for a path.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum RestorePathResult {
    Present {
        path_key: PathKey,
        content_sha256: [u8; 32],
        byte_len: u64,
    },
    Absent {
        path_key: PathKey,
    },
    NotCaptured {
        path_key: PathKey,
        reason: String,
    },
    ContentUnavailable {
        path_key: PathKey,
        error: String,
    },
}
