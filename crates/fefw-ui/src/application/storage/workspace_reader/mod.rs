//! Workspace reader infrastructure: directory enumeration, Global exclusion, and stability verification.

pub mod capture;
pub mod entry;
pub mod reader;

pub use capture::{
    CanonicalManifestEntry, CapturedFile, CapturedWorkspace, compute_canonical_manifest_hash,
};
pub use entry::{FileCapability, RegisteredEntry, RegisteredEntryType};
pub(crate) use reader::classify_managed_file;
pub use reader::{EnumerationResult, WorkspaceReader, WorkspaceReaderConfig};
