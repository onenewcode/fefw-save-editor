//! Dynamic locator for UI locale resource files.

use std::env;
use std::path::PathBuf;

use super::error::{I18nError, Result};

pub struct UiLocaleLocator;

impl UiLocaleLocator {
    pub fn resolve_locales_dir() -> Result<PathBuf> {
        let accept = |path: PathBuf| -> Option<PathBuf> {
            if path.is_dir() {
                Some(path.canonicalize().unwrap_or(path))
            } else {
                None
            }
        };

        // 1. Explicit environment override
        if let Ok(env_path) = env::var("FEFW_LOCALES_DIR")
            && let Some(path) = accept(PathBuf::from(env_path))
        {
            return Ok(path);
        }

        // 2. Cargo manifest directory (test & cargo run)
        if let Ok(manifest_dir) = env::var("CARGO_MANIFEST_DIR") {
            let manifest_dir = PathBuf::from(manifest_dir);
            let candidates = [
                manifest_dir.join("locales"),
                manifest_dir.join("crates/fefw-ui/locales"),
                manifest_dir.join("../fefw-ui/locales"),
            ];
            for candidate in candidates {
                if let Some(path) = accept(candidate) {
                    return Ok(path);
                }
            }
        }

        // 3. Executable-relative resources
        if let Ok(mut exe_path) = env::current_exe() {
            exe_path.pop();
            let candidates = [
                exe_path.join("../Resources/locales"),
                exe_path.join("locales"),
            ];
            for candidate in candidates {
                if let Some(path) = accept(candidate) {
                    return Ok(path);
                }
            }
        }

        // 4. Workspace development probe
        let current_dir = env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
        let mut probe = current_dir.as_path();
        loop {
            let candidates = [probe.join("crates/fefw-ui/locales"), probe.join("locales")];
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

        // 5. Platform-standard application data directories
        if let Some(home) = env::var_os("HOME")
            .or_else(|| env::var_os("USERPROFILE"))
            .map(PathBuf::from)
        {
            let candidates = [
                home.join("Library/Application Support/fefw/locales"),
                env::var_os("XDG_DATA_HOME")
                    .map_or_else(|| home.join(".local/share"), PathBuf::from)
                    .join("fefw/locales"),
            ];
            for candidate in candidates {
                if let Some(path) = accept(candidate) {
                    return Ok(path);
                }
            }
        }

        Err(I18nError::Corrupted(
            "failed to locate FEFW UI locale directory 'locales'; ensure 'locales/' is packaged or set FEFW_LOCALES_DIR".to_string()
        ))
    }
}
