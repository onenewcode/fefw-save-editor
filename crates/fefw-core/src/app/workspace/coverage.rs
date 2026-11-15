//! Coverage policy and exclusion evidence definitions.

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::app::workspace::identity::PathKey;

pub const MANAGED_FILES_V2_POLICY_ID: &str = "managed-files-v2";
pub const MANAGED_FILES_V2_DESCRIPTION: &str = "Managed files coverage v2: Recursively includes regular files except exact root 'Global' and case-insensitive '.bak' entries at any depth.";

/// Policy defining which files in a save folder belong to the managed set.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct CoveragePolicy {
    pub policy_id: String,
    pub description: String,
}

impl Default for CoveragePolicy {
    fn default() -> Self {
        Self::managed_files_v2()
    }
}

impl CoveragePolicy {
    /// The standard managed-files-v2 policy.
    pub fn managed_files_v2() -> Self {
        Self {
            policy_id: MANAGED_FILES_V2_POLICY_ID.to_string(),
            description: MANAGED_FILES_V2_DESCRIPTION.to_string(),
        }
    }

    /// Compute canonical SHA-256 digest of this policy.
    pub fn policy_hash(&self) -> [u8; 32] {
        let mut hasher = Sha256::new();
        hasher.update(self.policy_id.as_bytes());
        hasher.update(b":");
        hasher.update(self.description.as_bytes());
        hasher.finalize().into()
    }

    /// Return the policy reason that excludes a relative path, if any.
    pub fn exclusion_reason(&self, path_key: &PathKey) -> Option<&'static str> {
        if self.policy_id != MANAGED_FILES_V2_POLICY_ID {
            return None;
        }
        if path_key.is_exact_root_name("Global") {
            return Some("Exact root 'Global' exclusion");
        }
        let file_name = path_key.components().last()?;
        let backup_suffix = b".bak";
        if file_name.len() >= backup_suffix.len()
            && file_name[file_name.len() - backup_suffix.len()..]
                .eq_ignore_ascii_case(backup_suffix)
        {
            return Some("Case-insensitive '.bak' backup exclusion");
        }
        None
    }

    /// Check if a given relative path key is excluded under this policy.
    pub fn is_excluded(&self, path_key: &PathKey) -> bool {
        self.exclusion_reason(path_key).is_some()
    }
}

/// Metadata-only observation for an excluded item (such as root Global).
/// No content reading, hashing, decoding, or byte replication is ever performed.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct ExcludedObservation {
    pub path_key: PathKey,
    pub display_path: String,
    pub policy_reason: String,
    pub exists: bool,
    pub file_type: Option<String>,
    pub byte_len: Option<u64>,
    pub modified_timestamp: Option<u64>,
    pub metadata_error: Option<String>,
    pub observed_at: u64,
}

/// Coverage evidence capturing which files were managed vs. excluded.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct VersionCoverage {
    pub policy_id: String,
    pub policy_hash: [u8; 32],
    pub exclusion_rule_description: String,
    pub excluded_observations: Vec<ExcludedObservation>,
    pub managed_file_count: usize,
    pub excluded_item_count: usize,
    pub unresolved_boundaries: Vec<String>,
    pub observed_at_start: u64,
    pub observed_at_end: u64,
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn test_coverage_policy_managed_files_v2_rules() {
        let policy = CoveragePolicy::managed_files_v2();

        let root_global = PathKey::from_relative_path(Path::new("Global")).unwrap();
        assert!(policy.is_excluded(&root_global));

        let sub_global = PathKey::from_relative_path(Path::new("subdir/Global")).unwrap();
        assert!(!policy.is_excluded(&sub_global));

        let lowercase_global = PathKey::from_relative_path(Path::new("global")).unwrap();
        assert!(!policy.is_excluded(&lowercase_global));

        let global_bak = PathKey::from_relative_path(Path::new("Global.bak")).unwrap();
        assert!(policy.is_excluded(&global_bak));

        let uppercase_bak = PathKey::from_relative_path(Path::new("Auto.BAK")).unwrap();
        assert!(policy.is_excluded(&uppercase_bak));

        let nested_bak = PathKey::from_relative_path(Path::new("nested/Chapter.Bak")).unwrap();
        assert!(policy.is_excluded(&nested_bak));

        let bak_directory = PathKey::from_relative_path(Path::new("history.bak")).unwrap();
        assert!(policy.is_excluded(&bak_directory));

        let auto = PathKey::from_relative_path(Path::new("Auto")).unwrap();
        assert!(!policy.is_excluded(&auto));
    }
}
