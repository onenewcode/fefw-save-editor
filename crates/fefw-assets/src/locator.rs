//! Dynamic Asset Locator for cross-platform runtime and development data resolution.

use std::env;
use std::path::PathBuf;

use crate::error::{AssetError, Result};

/// Locates the `data/` assets directory across different execution environments.
pub struct AssetLocator;

impl AssetLocator {
    /// Resolve the root path of the catalog data directory (`data/`).
    ///
    /// Resolution order:
    /// 1. `FEFW_DATA_DIR` environment variable (highest priority for CI, tests, and overrides).
    /// 2. Executable-relative path (for release bundles: macOS `../Resources/data`, Windows/Linux `./data`).
    /// 3. Working directory and parent search (for development: `crates/fefw-assets/data` or `./data`).
    pub fn resolve_data_dir() -> Result<PathBuf> {
        // 1. Environment variable override
        if let Ok(env_path) = env::var("FEFW_DATA_DIR") {
            let p = PathBuf::from(env_path);
            if p.is_dir() {
                return Ok(p);
            }
        }

        // 2. Cargo manifest directory (reliable during cargo test / dev runs)
        if let Ok(manifest_dir) = env::var("CARGO_MANIFEST_DIR") {
            let p = PathBuf::from(manifest_dir);
            if p.join("data/common").is_dir() {
                let candidate = p.join("data");
                return Ok(candidate.canonicalize().unwrap_or(candidate));
            }
            let sibling_data = p.join("../fefw-assets/data");
            if sibling_data.join("common").is_dir() {
                return Ok(sibling_data.canonicalize().unwrap_or(sibling_data));
            }
            let root_data = p.join("crates/fefw-assets/data");
            if root_data.join("common").is_dir() {
                return Ok(root_data.canonicalize().unwrap_or(root_data));
            }
        }

        // 3. Release bundle / executable directory
        if let Ok(mut exe_path) = env::current_exe() {
            exe_path.pop(); // Remove binary name

            // macOS App Bundle: Contents/MacOS/../Resources/data
            let bundle_res = exe_path.join("../Resources/data");
            if bundle_res.is_dir() {
                return Ok(bundle_res.canonicalize().unwrap_or(bundle_res));
            }

            // Windows / Linux standalone: ./data next to binary
            let local_data = exe_path.join("data");
            if local_data.is_dir() {
                return Ok(local_data.canonicalize().unwrap_or(local_data));
            }
        }

        // 3. Workspace development paths
        let cur = env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
        let mut probe = cur.as_path();
        loop {
            let candidate = probe.join("crates/fefw-assets/data");
            if candidate.is_dir() {
                return Ok(candidate.canonicalize().unwrap_or(candidate));
            }

            let direct_candidate = probe.join("data");
            if direct_candidate.join("common").is_dir() {
                return Ok(direct_candidate.canonicalize().unwrap_or(direct_candidate));
            }

            match probe.parent() {
                Some(parent) => probe = parent,
                None => break,
            }
        }

        Err(AssetError::Corrupted(
            "Failed to locate FEFW catalog data directory. Ensure 'data/' is packaged with the application."
                .to_string(),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_asset_locator_resolves_in_workspace() {
        let res = AssetLocator::resolve_data_dir();
        assert!(
            res.is_ok(),
            "Expected AssetLocator to find data directory in workspace: {:?}",
            res.err()
        );
        let dir = res.unwrap();
        assert!(
            dir.join("common").is_dir(),
            "Expected data/common to exist in resolved dir: {:?}",
            dir
        );
    }
}
