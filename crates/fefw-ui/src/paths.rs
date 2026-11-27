//! The application's directory layout, resolved without creating directories.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

/// One root and every path the desktop editor derives from it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppPaths {
    root: PathBuf,
}

impl AppPaths {
    pub fn discover() -> Self {
        Self::new(resolve(|name| std::env::var_os(name)))
    }

    pub fn new(root: PathBuf) -> Self {
        Self { root }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn into_root(self) -> PathBuf {
        self.root
    }

    pub fn config_file(&self) -> PathBuf {
        self.root.join("config.json")
    }

    pub fn history_dir(&self) -> PathBuf {
        self.root.join("history")
    }

    pub fn log_file(&self) -> PathBuf {
        self.root.join("logs/fefw-editor.log")
    }
}

fn resolve(environment: impl Fn(&str) -> Option<OsString>) -> PathBuf {
    let directory = |name: &str| {
        environment(name)
            .filter(|value| !value.is_empty())
            .map(PathBuf::from)
    };
    let platform_directory = |name: &str| directory(name).filter(|path| path.is_absolute());
    directory("FEFW_APP_DIR").unwrap_or_else(|| {
        #[cfg(target_os = "windows")]
        if let Some(appdata) = platform_directory("APPDATA") {
            return appdata.join("fefw-save-editor");
        }
        #[cfg(not(any(target_os = "macos", target_os = "windows")))]
        if let Some(data) = platform_directory("XDG_DATA_HOME") {
            return data.join("fefw-save-editor");
        }
        let home = platform_directory("HOME").or_else(|| platform_directory("USERPROFILE"));
        if let Some(home) = home {
            #[cfg(target_os = "macos")]
            return home.join("Library/Application Support/fefw-save-editor");
            #[cfg(target_os = "windows")]
            return home.join("AppData/Roaming/fefw-save-editor");
            #[cfg(not(any(target_os = "macos", target_os = "windows")))]
            return home.join(".local/share/fefw-save-editor");
        }
        PathBuf::from(".fefw-save-editor")
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_override_needs_no_home_or_filesystem_side_effects() {
        let directory = tempfile::tempdir().expect("temporary parent");
        #[cfg(unix)]
        let root = {
            use std::os::unix::ffi::OsStringExt;
            directory.path().join(OsString::from_vec(vec![b'e', 0xff]))
        };
        #[cfg(not(unix))]
        let root = directory.path().join("editor");
        assert_eq!(
            resolve(|key| (key == "FEFW_APP_DIR").then(|| root.clone().into_os_string())),
            root
        );
        assert!(!root.exists());
    }

    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    #[test]
    fn xdg_needs_no_home_and_ignores_relative_or_empty_directories() {
        let directory = tempfile::tempdir().expect("temporary parent");
        let root = directory.path();
        assert_eq!(
            resolve(|key| (key == "XDG_DATA_HOME").then(|| root.into())),
            root.join("fefw-save-editor")
        );
        assert_eq!(
            resolve(|key| match key {
                "FEFW_APP_DIR" => Some("".into()),
                "XDG_DATA_HOME" => Some("relative".into()),
                "HOME" => Some(root.into()),
                _ => None,
            }),
            root.join(".local/share/fefw-save-editor")
        );
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn roaming_appdata_does_not_require_a_home_directory() {
        let directory = tempfile::tempdir().expect("temporary parent");
        let root = directory.path();
        assert_eq!(
            resolve(|key| (key == "APPDATA").then(|| root.into())),
            root.join("fefw-save-editor")
        );
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn home_selects_the_application_support_directory() {
        let directory = tempfile::tempdir().expect("temporary parent");
        let home = directory.path();
        assert_eq!(
            resolve(|key| (key == "HOME").then(|| home.into())),
            home.join("Library/Application Support/fefw-save-editor")
        );
    }
}
