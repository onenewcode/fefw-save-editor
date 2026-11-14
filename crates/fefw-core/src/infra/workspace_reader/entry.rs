//! Registered directory entries and capability definitions.

use serde::{Deserialize, Serialize};

use crate::app::workspace::identity::{FileId, PathKey};

/// Type of entry discovered during recursive directory enumeration.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum RegisteredEntryType {
    /// Normal regular file included in the managed set.
    ManagedRegularFile,
    /// Root item matching exact "Global" exclusion rule.
    ExcludedRootGlobal,
    /// Directory that could not be fully enumerated.
    UnresolvedDirectory(String),
    /// Non-standard file node (FIFO, socket, device).
    SpecialNode(String),
    /// Non-excluded symlink or junction.
    Symlink(String),
}

/// Semantic domain editing and persistence capability of an entry.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum FileCapability {
    /// Valid FEFW container, editable via domain aggregates and commands.
    DomainEditable,
    /// Preserved byte-exact, readable, but without semantic domain fields.
    ReadOnlyRaw,
    /// Original auxiliary file (e.g. .bak or snapshot) protected from in-place write.
    ProtectedAuxiliary,
    /// Byte-exact file with unknown header/format.
    UnknownFormat,
    /// Attempted decoding failed; raw bytes are fully preserved.
    DecodingFailed(String),
    /// Excluded by coverage policy (e.g. root Global).
    Excluded,
}

impl FileCapability {
    pub fn is_domain_editable(&self) -> bool {
        matches!(self, FileCapability::DomainEditable)
    }

    pub fn is_protected(&self) -> bool {
        matches!(self, FileCapability::ProtectedAuxiliary)
    }
}

/// A discovered and registered file or directory entry in the workspace.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct RegisteredEntry {
    pub file_id: FileId,
    pub path_key: PathKey,
    pub display_path: String,
    pub entry_type: RegisteredEntryType,
    pub byte_len: Option<u64>,
    pub modified: Option<u64>,
    pub capability: FileCapability,
}
