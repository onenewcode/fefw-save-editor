//! Application directories for logs, backups, and user preferences.

use std::fs;
use std::path::PathBuf;

/// Standard directory locator for FEFW Save Editor user resources.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct AppPaths;

impl AppPaths {
    /// Returns the dedicated user data directory for FEFW Save Editor.
    /// Priority:
    /// 1. `FEFW_APP_DIR` environment variable
    /// 2. Platform-specific user data directory:
    ///    - macOS: `~/Library/Application Support/fefw-save-editor`
    ///    - Windows: `%APPDATA%/fefw-save-editor`
    ///    - Linux: `$XDG_DATA_HOME/fefw-save-editor` or `~/.local/share/fefw-save-editor`
    pub fn app_dir() -> PathBuf {
        if let Ok(dir) = std::env::var("FEFW_APP_DIR") {
            let p = PathBuf::from(dir);
            let _ = fs::create_dir_all(&p);
            return p;
        }

        if let Some(home) = std::env::var_os("HOME")
            .or_else(|| std::env::var_os("USERPROFILE"))
            .map(PathBuf::from)
        {
            #[cfg(target_os = "macos")]
            let base = home.join("Library/Application Support/fefw-save-editor");

            #[cfg(target_os = "windows")]
            let base = if let Ok(appdata) = std::env::var("APPDATA") {
                PathBuf::from(appdata).join("fefw-save-editor")
            } else {
                home.join("AppData/Roaming/fefw-save-editor")
            };

            #[cfg(not(any(target_os = "macos", target_os = "windows")))]
            let base = if let Ok(xdg) = std::env::var("XDG_DATA_HOME") {
                PathBuf::from(xdg).join("fefw-save-editor")
            } else {
                home.join(".local/share/fefw-save-editor")
            };

            let _ = fs::create_dir_all(&base);
            return base;
        }

        let fallback = PathBuf::from(".fefw-save-editor");
        let _ = fs::create_dir_all(&fallback);
        fallback
    }

    /// Path to application log directory: `<app_dir>/logs`
    pub fn logs_dir() -> PathBuf {
        let dir = Self::app_dir().join("logs");
        let _ = fs::create_dir_all(&dir);
        dir
    }

    /// Path to application log file: `<app_dir>/logs/fefw-editor.log`
    pub fn log_file() -> PathBuf {
        Self::logs_dir().join("fefw-editor.log")
    }

    /// Path to application backups directory: `<app_dir>/backups`
    pub fn backups_dir() -> PathBuf {
        if let Ok(dir) = std::env::var("FEFW_BACKUP_DIR") {
            let p = PathBuf::from(dir);
            let _ = fs::create_dir_all(&p);
            return p;
        }
        let dir = Self::app_dir().join("backups");
        let _ = fs::create_dir_all(&dir);
        dir
    }

    /// Path to user preferences config file: `<app_dir>/config.json`
    pub fn config_file() -> PathBuf {
        let dir = Self::app_dir();
        let _ = fs::create_dir_all(&dir);
        dir.join("config.json")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_app_paths_directories_exist() {
        let app_dir = AppPaths::app_dir();
        assert!(app_dir.exists());

        let logs_dir = AppPaths::logs_dir();
        assert!(logs_dir.exists());
        assert_eq!(logs_dir, app_dir.join("logs"));

        let backups_dir = AppPaths::backups_dir();
        assert!(backups_dir.exists());

        let config_file = AppPaths::config_file();
        assert_eq!(config_file, app_dir.join("config.json"));
    }
}
