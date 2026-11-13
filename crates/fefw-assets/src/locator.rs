//! Dynamic asset locator for cross-platform runtime and development resources.

use std::env;
use std::path::{Path, PathBuf};

use crate::error::{AssetError, Result};

/// Locates runtime asset directories across execution environments.
pub struct AssetLocator;

impl AssetLocator {
    /// Resolve the root path of the catalog data directory (`data/`).
    ///
    /// Resolution order:
    /// 1. `FEFW_DATA_DIR` environment variable.
    /// 2. `CARGO_MANIFEST_DIR` candidates for Cargo test and development runs.
    /// 3. Executable-relative `../Resources/data` or `./data`.
    /// 4. Current-directory and parent search for workspace development paths.
    /// 5. Platform-standard application data directories.
    ///
    /// # Errors
    ///
    /// Returns [`AssetError::Corrupted`] when no `data/` directory can be found.
    /// [`crate::CatalogResolver`] loads `common.rkyv` when present.
    pub fn resolve_data_dir() -> Result<PathBuf> {
        Self::resolve_resource_dir("FEFW_DATA_DIR", "data", "catalog data", Path::is_dir)
    }

    fn resolve_resource_dir(
        env_var: &str,
        dir_name: &str,
        description: &str,
        is_valid: impl Fn(&Path) -> bool,
    ) -> Result<PathBuf> {
        let accept = |path: PathBuf| -> Option<PathBuf> {
            if is_valid(&path) {
                Some(path.canonicalize().unwrap_or(path))
            } else {
                None
            }
        };

        // 1. Explicit environment override.
        if let Ok(env_path) = env::var(env_var)
            && let Some(path) = accept(PathBuf::from(env_path))
        {
            return Ok(path);
        }

        // 2. Cargo manifest directory, reliable during tests and `cargo run`.
        if let Ok(manifest_dir) = env::var("CARGO_MANIFEST_DIR") {
            let manifest_dir = PathBuf::from(manifest_dir);
            let candidates = [
                manifest_dir.join(dir_name),
                manifest_dir.join("../fefw-assets").join(dir_name),
                manifest_dir.join("crates/fefw-assets").join(dir_name),
            ];
            for candidate in candidates {
                if let Some(path) = accept(candidate) {
                    return Ok(path);
                }
            }
        }

        // 3. Release bundle or executable-relative resources.
        if let Ok(mut exe_path) = env::current_exe() {
            exe_path.pop();
            let candidates = [
                exe_path.join("../Resources").join(dir_name),
                exe_path.join(dir_name),
            ];
            for candidate in candidates {
                if let Some(path) = accept(candidate) {
                    return Ok(path);
                }
            }
        }

        // 4. Workspace development paths.
        let current_dir = env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
        let mut probe = current_dir.as_path();
        loop {
            let candidates = [
                probe.join("crates/fefw-assets").join(dir_name),
                probe.join("../fefw-assets").join(dir_name),
                probe.join(dir_name),
            ];
            for candidate in candidates {
                if let Some(path) = accept(candidate) {
                    return Ok(path);
                }
            }

            match probe.parent() {
                Some(parent) => probe = parent,
                None => break,
            }
        }

        // 5. Platform-standard application data directories.
        if let Some(home) = env::var_os("HOME")
            .or_else(|| env::var_os("USERPROFILE"))
            .map(PathBuf::from)
        {
            let candidates = [
                home.join("Library")
                    .join("Application Support")
                    .join("fefw")
                    .join(dir_name),
                env::var_os("XDG_DATA_HOME")
                    .map_or_else(|| home.join(".local").join("share"), PathBuf::from)
                    .join("fefw")
                    .join(dir_name),
            ];
            for candidate in candidates {
                if let Some(path) = accept(candidate) {
                    return Ok(path);
                }
            }
        }

        if let Some(path) = accept(PathBuf::from("/usr/share/fefw").join(dir_name)) {
            return Ok(path);
        }

        for var in ["APPDATA", "LOCALAPPDATA"] {
            if let Ok(appdata) = env::var(var)
                && let Some(path) = accept(PathBuf::from(appdata).join("fefw").join(dir_name))
            {
                return Ok(path);
            }
        }

        Err(AssetError::Corrupted(format!(
            "failed to locate FEFW {description} directory '{dir_name}'; \
             ensure '{dir_name}/' is packaged with the application or set {env_var}"
        )))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_asset_locator_resolves_data_in_workspace() {
        let result = AssetLocator::resolve_data_dir();
        assert!(
            result.is_ok(),
            "expected data directory discovery to succeed: {:?}",
            result.err()
        );
        let dir = result.expect("data directory should resolve");
        assert!(
            dir.join("common").is_dir(),
            "expected data/common in {}",
            dir.display()
        );
    }
}
