//! Identity models and lossless path keys for workspace architecture.

use serde::{Deserialize, Serialize};
use std::fmt;
use std::path::{Component, Path, PathBuf};
use uuid::Uuid;

use crate::error::SaveError;

/// Namespace UUID used for deterministic WorkspaceId generation (UUID v5).
pub const WORKSPACE_NAMESPACE: Uuid = Uuid::from_u128(0x7f3a8b2c_4e5d_6a1f_9b8c_3d2e1f0a4b5c);

/// Persistent workspace UUID identifying a specific save folder.
#[derive(Copy, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct WorkspaceId(pub Uuid);

impl WorkspaceId {
    pub fn new() -> Self {
        Self(Uuid::new_v4())
    }

    pub fn from_uuid(uuid: Uuid) -> Self {
        Self(uuid)
    }

    /// Derives a deterministic WorkspaceId from canonical folder path.
    pub fn from_folder_path(path: &Path) -> Self {
        let canonical = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
        Self(Uuid::new_v5(
            &WORKSPACE_NAMESPACE,
            canonical.as_os_str().as_encoded_bytes(),
        ))
    }

    pub fn parse(s: &str) -> Result<Self, uuid::Error> {
        Ok(Self(Uuid::parse_str(s)?))
    }
}

impl Default for WorkspaceId {
    fn default() -> Self {
        Self::new()
    }
}

impl fmt::Debug for WorkspaceId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "WorkspaceId({})", self.0)
    }
}

impl fmt::Display for WorkspaceId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// Ephemeral session UUID generated each time a folder is opened.
#[derive(Copy, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct SessionId(pub Uuid);

impl SessionId {
    pub fn new() -> Self {
        Self(Uuid::new_v4())
    }
}

impl Default for SessionId {
    fn default() -> Self {
        Self::new()
    }
}

impl fmt::Debug for SessionId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "SessionId({})", self.0)
    }
}

impl fmt::Display for SessionId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// Generation counter for workspace folder contents.
#[derive(
    Copy, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Debug, Default, Serialize, Deserialize,
)]
pub struct FolderGeneration(pub u64);

impl FolderGeneration {
    pub fn initial() -> Self {
        Self(1)
    }

    pub fn next(&self) -> Self {
        Self(self.0 + 1)
    }
}

/// Opaque identifier for a registered file in the workspace.
#[derive(Copy, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Debug, Serialize, Deserialize)]
pub struct FileId(pub u64);

impl fmt::Display for FileId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "file#{}", self.0)
    }
}

/// Content generation counter for a specific document.
#[derive(
    Copy, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Debug, Default, Serialize, Deserialize,
)]
pub struct DocumentGeneration(pub u64);

impl DocumentGeneration {
    pub fn initial() -> Self {
        Self(1)
    }

    pub fn next(&self) -> Self {
        Self(self.0 + 1)
    }
}

/// Generation counter for a scan or capture task.
#[derive(
    Copy, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Debug, Default, Serialize, Deserialize,
)]
pub struct ScanGeneration(pub u64);

impl ScanGeneration {
    pub fn initial() -> Self {
        Self(1)
    }

    pub fn next(&self) -> Self {
        Self(self.0 + 1)
    }
}

/// Stable record identity within a document generation (e.g. character unit, convoy slot).
#[derive(Copy, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Debug, Serialize, Deserialize)]
pub struct OpaqueRecordId(pub u64);

impl fmt::Display for OpaqueRecordId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "rec#{}", self.0)
    }
}

/// Stable field identifier within a domain record.
#[derive(Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Debug, Serialize, Deserialize)]
pub struct FieldId(pub String);

impl FieldId {
    pub fn new(id: impl Into<String>) -> Self {
        Self(id.into())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for FieldId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// Lossless relative path component sequence.
/// Guarantees:
/// - Relative path only (no root, prefix or UNC)
/// - No empty components, no `.` or `..`
/// - Preserves raw component bytes across platforms
#[derive(Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct PathKey {
    components: Vec<Vec<u8>>,
}

impl PathKey {
    /// Creates a `PathKey` from a relative path relative to a workspace root.
    pub fn from_relative_path(path: &Path) -> Result<Self, SaveError> {
        let mut components = Vec::new();
        for comp in path.components() {
            match comp {
                Component::Normal(os_str) => {
                    let bytes = {
                        #[cfg(unix)]
                        {
                            use std::os::unix::ffi::OsStrExt;
                            os_str.as_bytes().to_vec()
                        }
                        #[cfg(not(unix))]
                        {
                            os_str.to_string_lossy().as_bytes().to_vec()
                        }
                    };
                    if bytes.is_empty() || bytes.contains(&0) {
                        return Err(SaveError::Corrupted(format!(
                            "Invalid path component contains empty or NUL byte: {:?}",
                            path
                        )));
                    }
                    components.push(bytes);
                }
                Component::CurDir => continue,
                Component::ParentDir => {
                    return Err(SaveError::Corrupted(format!(
                        "PathKey refuses ParentDir '..' component: {:?}",
                        path
                    )));
                }
                Component::RootDir | Component::Prefix(_) => {
                    return Err(SaveError::Corrupted(format!(
                        "PathKey refuses absolute or prefix path: {:?}",
                        path
                    )));
                }
            }
        }

        if components.is_empty() {
            return Err(SaveError::Corrupted(
                "PathKey refuses empty path".to_string(),
            ));
        }

        Ok(Self { components })
    }

    /// Construct directly from byte components.
    pub fn from_raw_components(components: Vec<Vec<u8>>) -> Result<Self, SaveError> {
        if components.is_empty() {
            return Err(SaveError::Corrupted(
                "PathKey refuses empty components".to_string(),
            ));
        }
        for comp in &components {
            if comp.is_empty() || comp.contains(&0) || comp == b"." || comp == b".." {
                return Err(SaveError::Corrupted(
                    "Invalid raw component in PathKey".to_string(),
                ));
            }
        }
        Ok(Self { components })
    }

    /// Access the raw components.
    pub fn components(&self) -> &[Vec<u8>] {
        &self.components
    }

    /// Check if this path key is a single component matching an exact name.
    pub fn is_exact_root_name(&self, name: &str) -> bool {
        if self.components.len() != 1 {
            return false;
        }
        self.components[0] == name.as_bytes()
    }

    /// Clean display path using forward slashes.
    pub fn display_path(&self) -> String {
        let parts: Vec<String> = self
            .components
            .iter()
            .map(|c| String::from_utf8_lossy(c).to_string())
            .collect();
        parts.join("/")
    }

    /// Return display path string.
    pub fn as_str(&self) -> String {
        self.display_path()
    }

    /// Converts the components into a relative `PathBuf`.
    pub fn as_relative_path(&self) -> PathBuf {
        let mut rel = PathBuf::new();
        for comp in &self.components {
            #[cfg(unix)]
            {
                use std::ffi::OsStr;
                use std::os::unix::ffi::OsStrExt;
                rel.push(OsStr::from_bytes(comp));
            }
            #[cfg(not(unix))]
            {
                let s = String::from_utf8_lossy(comp);
                rel.push(s.as_ref());
            }
        }
        rel
    }

    /// Safely joins with the given workspace root directory.
    pub fn to_path_buf(&self, root: &Path) -> Result<PathBuf, SaveError> {
        let mut full = root.to_path_buf();
        for comp in &self.components {
            #[cfg(unix)]
            {
                use std::ffi::OsStr;
                use std::os::unix::ffi::OsStrExt;
                full.push(OsStr::from_bytes(comp));
            }
            #[cfg(not(unix))]
            {
                let s = String::from_utf8_lossy(comp);
                full.push(s.as_ref());
            }
        }
        Ok(full)
    }
}

impl fmt::Debug for PathKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "PathKey({})", self.display_path())
    }
}

impl fmt::Display for PathKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.display_path())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_path_key_valid() {
        let key = PathKey::from_relative_path(Path::new("Chapter_1/data.bin")).unwrap();
        assert_eq!(key.display_path(), "Chapter_1/data.bin");
        assert_eq!(key.components().len(), 2);
    }

    #[test]
    fn test_path_key_rejects_parent_dir() {
        assert!(PathKey::from_relative_path(Path::new("../secret")).is_err());
        assert!(PathKey::from_relative_path(Path::new("foo/../../bar")).is_err());
    }

    #[test]
    fn test_path_key_rejects_absolute() {
        assert!(PathKey::from_relative_path(Path::new("/etc/passwd")).is_err());
    }

    #[test]
    fn test_path_key_exact_root_name() {
        let global = PathKey::from_relative_path(Path::new("Global")).unwrap();
        assert!(global.is_exact_root_name("Global"));
        assert!(!global.is_exact_root_name("global"));

        let sub_global = PathKey::from_relative_path(Path::new("subdir/Global")).unwrap();
        assert!(!sub_global.is_exact_root_name("Global"));

        let global_bak = PathKey::from_relative_path(Path::new("Global.bak")).unwrap();
        assert!(!global_bak.is_exact_root_name("Global"));
    }
}
