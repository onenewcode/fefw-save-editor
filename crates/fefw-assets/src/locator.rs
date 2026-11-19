//! Dynamic asset locator for cross-platform runtime and development resources.

use std::env;
use std::ffi::OsString;
use std::io;
use std::path::Path;
use std::path::PathBuf;

use crate::error::{AssetError, Result};

/// Locates runtime asset directories across execution environments.
pub struct AssetLocator;

impl AssetLocator {
    /// Resolve the root path of the catalog data directory (`data/`).
    ///
    /// Resolution order:
    /// 1. `FEFW_DATA_DIR` environment variable.
    /// 2. Executable bundle resource paths (`Contents/Resources/data` or `./data`).
    /// 3. Cargo manifest, current-directory, and parent workspace development paths.
    /// 4. Platform-standard application data directories.
    ///
    /// # Errors
    ///
    /// Returns [`AssetError::CatalogNotFound`] when no data directory can be found,
    /// or [`AssetError::Io`] when the `FEFW_DATA_DIR` override cannot be canonicalized
    /// or does not name a directory.
    pub fn resolve_data_dir() -> Result<PathBuf> {
        const ENV_VAR: &str = "FEFW_DATA_DIR";

        Self::resolve_from_override(env::var_os(ENV_VAR))
    }

    fn resolve_from_override(override_value: Option<OsString>) -> Result<PathBuf> {
        const DATA_DIR: &str = "data";

        if let Some(env_path) = override_value {
            return explicit_dir(&PathBuf::from(env_path));
        }

        if let Ok(mut exe_dir) = env::current_exe() {
            exe_dir.pop();
            for candidate in [
                exe_dir.join("../Resources").join(DATA_DIR),
                exe_dir.join(DATA_DIR),
            ] {
                if let Some(path) = existing_dir(candidate) {
                    return Ok(path);
                }
            }
        }

        if let Ok(manifest_dir) = env::var("CARGO_MANIFEST_DIR") {
            let manifest_dir = PathBuf::from(manifest_dir);
            for candidate in [
                manifest_dir.join(DATA_DIR),
                manifest_dir.join("../fefw-assets").join(DATA_DIR),
                manifest_dir.join("crates/fefw-assets").join(DATA_DIR),
            ] {
                if let Some(path) = existing_dir(candidate) {
                    return Ok(path);
                }
            }
        }

        if let Ok(current_dir) = env::current_dir() {
            let mut probe = Some(current_dir.as_path());
            while let Some(directory) = probe {
                for candidate in [
                    directory.join("crates/fefw-assets").join(DATA_DIR),
                    directory.join("../fefw-assets").join(DATA_DIR),
                    directory.join(DATA_DIR),
                ] {
                    if let Some(path) = existing_dir(candidate) {
                        return Ok(path);
                    }
                }
                probe = directory.parent();
            }
        }

        if let Some(home) = env::var_os("HOME")
            .or_else(|| env::var_os("USERPROFILE"))
            .map(PathBuf::from)
        {
            let xdg_data_home = env::var_os("XDG_DATA_HOME")
                .map(PathBuf::from)
                .unwrap_or_else(|| home.join(".local").join("share"));
            for candidate in [
                home.join("Library")
                    .join("Application Support")
                    .join("fefw")
                    .join(DATA_DIR),
                xdg_data_home.join("fefw").join(DATA_DIR),
            ] {
                if let Some(path) = existing_dir(candidate) {
                    return Ok(path);
                }
            }
        }

        if let Some(path) = existing_dir(PathBuf::from("/usr/share/fefw").join(DATA_DIR)) {
            return Ok(path);
        }

        for var in ["APPDATA", "LOCALAPPDATA"] {
            if let Some(appdata) = env::var_os(var)
                && let Some(path) = existing_dir(PathBuf::from(appdata).join("fefw").join(DATA_DIR))
            {
                return Ok(path);
            }
        }

        Err(AssetError::CatalogNotFound(format!(
            "failed to locate FEFW catalog data directory '{DATA_DIR}'; \
             ensure '{DATA_DIR}/' is packaged with the application or set FEFW_DATA_DIR"
        )))
    }
}

fn explicit_dir(path: &Path) -> Result<PathBuf> {
    let canonical = path.canonicalize().map_err(|error| {
        AssetError::Io(io::Error::new(
            error.kind(),
            format!("FEFW_DATA_DIR={}: {error}", path.display()),
        ))
    })?;
    if !canonical.is_dir() {
        return Err(AssetError::Io(io::Error::new(
            io::ErrorKind::NotADirectory,
            format!("FEFW_DATA_DIR={} is not a directory", path.display()),
        )));
    }
    Ok(canonical)
}

fn existing_dir(path: PathBuf) -> Option<PathBuf> {
    // Automatic discovery must skip an empty `data/` (or one holding only unrelated
    // files) that would otherwise shadow a later valid candidate. Require the root to
    // actually look like a catalog: at least one language subdirectory with a
    // `catalog.rkyv`. Explicit `FEFW_DATA_DIR` overrides stay permissive so the
    // resolver can report a missing requested language against the configured root.
    if path.is_dir() && is_catalog_root(&path) {
        Some(path.canonicalize().unwrap_or(path))
    } else {
        None
    }
}

/// A catalog root holds at least one non-`common` subdirectory with `catalog.rkyv`.
fn is_catalog_root(path: &Path) -> bool {
    let Ok(entries) = std::fs::read_dir(path) else {
        return false;
    };
    entries.flatten().any(|entry| {
        let entry_path = entry.path();
        if !entry_path.is_dir() {
            return false;
        }
        if entry.file_name().to_str() == Some("common") {
            return false;
        }
        entry_path.join("catalog.rkyv").is_file()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::sync::atomic::{AtomicU64, Ordering};

    #[test]
    fn test_asset_locator_resolves_data_in_workspace() {
        let result = AssetLocator::resolve_from_override(None);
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

    #[test]
    fn test_explicit_dir_uses_override_without_fallback() {
        let temp_dir = TestPath::new("override");

        let resolved = AssetLocator::resolve_from_override(Some(
            temp_dir.path().to_path_buf().into_os_string(),
        ))
        .expect("resolve override directory");
        let expected = temp_dir
            .path()
            .canonicalize()
            .expect("canonicalize override directory");
        assert_eq!(resolved, expected);
    }

    #[test]
    fn test_explicit_dir_reports_unusable_override() {
        let temp_dir = TestPath::new("missing_override");
        let missing_dir = temp_dir.path().join("missing");

        let resolved =
            AssetLocator::resolve_from_override(Some(missing_dir.clone().into_os_string()));
        assert!(
            matches!(&resolved, Err(AssetError::Io(error)) if error.kind() == io::ErrorKind::NotFound && error.to_string().contains(missing_dir.to_string_lossy().as_ref())),
            "unexpected result: {resolved:?}"
        );
    }

    #[test]
    fn test_explicit_dir_does_not_fall_back_to_discovery() {
        let temp_dir = TestPath::new("no_fallback");
        let missing_dir = temp_dir.path().join("missing");

        let error = AssetLocator::resolve_from_override(Some(missing_dir.clone().into_os_string()));
        assert!(
            matches!(&error, Err(AssetError::Io(io_error)) if io_error.kind() == io::ErrorKind::NotFound),
            "invalid override must fail instead of falling back to discovery: {error:?}"
        );
    }

    #[test]
    fn test_explicit_dir_rejects_file_override() {
        let temp_dir = TestPath::new("file_override");
        let file_path = temp_dir.path().join("not-a-directory");
        fs::write(&file_path, b"catalog").expect("write override file");

        let resolved =
            AssetLocator::resolve_from_override(Some(file_path.clone().into_os_string()));
        assert!(
            matches!(&resolved, Err(AssetError::Io(error)) if error.kind() == io::ErrorKind::NotADirectory),
            "unexpected result: {resolved:?}"
        );
    }

    #[test]
    fn test_existing_dir_skips_empty_directory() {
        let temp_dir = TestPath::new("empty_auto");
        assert!(
            existing_dir(temp_dir.path().to_path_buf()).is_none(),
            "an empty directory must not be selected as the catalog root"
        );
    }

    #[test]
    fn test_existing_dir_accepts_directory_with_language_catalog() {
        let temp_dir = TestPath::new("valid_auto");
        let lang = temp_dir.path().join("en");
        fs::create_dir_all(&lang).expect("create language directory");
        fs::write(lang.join("catalog.rkyv"), b"placeholder").expect("write catalog");
        let resolved = existing_dir(temp_dir.path().to_path_buf()).expect("valid catalog root");
        assert_eq!(
            resolved,
            temp_dir.path().canonicalize().expect("canonicalize")
        );
    }

    #[test]
    fn test_existing_dir_requires_a_language_catalog_not_only_common() {
        let temp_dir = TestPath::new("only_common");
        let common = temp_dir.path().join("common");
        fs::create_dir_all(&common).expect("create common directory");
        fs::write(common.join("common.rkyv"), b"x").expect("write common archive");
        assert!(
            existing_dir(temp_dir.path().to_path_buf()).is_none(),
            "a common-only directory is not a usable automatic catalog root"
        );
    }

    struct TestPath(PathBuf);

    impl TestPath {
        fn new(name: &str) -> Self {
            let path = env::temp_dir().join(format!(
                "fefw_assets_locator_{name}_{}_{}",
                std::process::id(),
                NEXT_TEST_ID.fetch_add(1, Ordering::Relaxed)
            ));
            let _ = fs::remove_dir_all(&path);
            fs::create_dir_all(&path).expect("create test directory");
            Self(path)
        }

        fn path(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for TestPath {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    static NEXT_TEST_ID: AtomicU64 = AtomicU64::new(0);
}
