//! Coverage policy and exclusion evidence definitions.

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::app::workspace::identity::PathKey;

pub const MANAGED_FILES_V1_POLICY_ID: &str = "managed-files-v1";
pub const MANAGED_FILES_V1_DESCRIPTION: &str =
    "Managed files coverage v1: Recursively includes all regular files except exact root 'Global'.";

/// Policy defining which files in a save folder belong to the managed set.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct CoveragePolicy {
    pub policy_id: String,
    pub description: String,
}

impl Default for CoveragePolicy {
    fn default() -> Self {
        Self::managed_files_v1()
    }
}

impl CoveragePolicy {
    /// The standard managed-files-v1 policy.
    pub fn managed_files_v1() -> Self {
        Self {
            policy_id: MANAGED_FILES_V1_POLICY_ID.to_string(),
            description: MANAGED_FILES_V1_DESCRIPTION.to_string(),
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

    /// Check if a given relative path key is excluded under this policy.
    /// Under managed-files-v1, only the exact root item "Global" is excluded.
    pub fn is_excluded(&self, path_key: &PathKey) -> bool {
        if self.policy_id == MANAGED_FILES_V1_POLICY_ID {
            path_key.is_exact_root_name("Global")
        } else {
            false
        }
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
    fn test_coverage_policy_managed_files_v1_rules() {
        let policy = CoveragePolicy::managed_files_v1();

        let root_global = PathKey::from_relative_path(Path::new("Global")).unwrap();
        assert!(policy.is_excluded(&root_global));

        let sub_global = PathKey::from_relative_path(Path::new("subdir/Global")).unwrap();
        assert!(!policy.is_excluded(&sub_global));

        let lowercase_global = PathKey::from_relative_path(Path::new("global")).unwrap();
        assert!(!policy.is_excluded(&lowercase_global));

        let global_bak = PathKey::from_relative_path(Path::new("Global.bak")).unwrap();
        assert!(!policy.is_excluded(&global_bak));

        let auto = PathKey::from_relative_path(Path::new("Auto")).unwrap();
        assert!(!policy.is_excluded(&auto));
    }
}
