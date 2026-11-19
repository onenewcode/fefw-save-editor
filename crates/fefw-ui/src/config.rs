//! User preferences and session persistence for FEFW Save Editor.

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use tracing::{debug, error};

use crate::paths::AppPaths;

/// Persistent user configuration for FEFW Save Editor.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct AppConfig {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_game_folder: Option<PathBuf>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub current_language: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub theme_mode: Option<String>,
}

impl AppConfig {
    /// Load user configuration from `<app_dir>/config.json`.
    pub fn load() -> Self {
        Self::load_from(&AppPaths::config_file())
    }

    /// Load configuration from an explicit path (used by tests and injected callers).
    pub(crate) fn load_from(path: &Path) -> Self {
        if path.exists() {
            match fs::read_to_string(path) {
                Ok(content) => match serde_json::from_str::<AppConfig>(&content) {
                    Ok(cfg) => {
                        debug!(path = %path.display(), "loaded user configuration");
                        return cfg;
                    }
                    Err(e) => {
                        error!(error = %e, path = %path.display(), "failed to parse config JSON");
                    }
                },
                Err(e) => {
                    error!(error = %e, path = %path.display(), "failed to read config file");
                }
            }
        }
        Self::default()
    }

    /// Save user configuration atomically to `<app_dir>/config.json`.
    pub fn save(&self) {
        self.save_to(&AppPaths::config_file());
    }

    /// Save configuration atomically to an explicit path.
    pub(crate) fn save_to(&self, path: &Path) {
        let tmp_path = path.with_extension("tmp");
        match serde_json::to_string_pretty(self) {
            Ok(json) => {
                if let Err(e) = fs::write(&tmp_path, json) {
                    error!(error = %e, path = %tmp_path.display(), "failed to write temporary config file");
                    let _ = fs::remove_file(&tmp_path);
                    return;
                }
                if let Err(e) = fs::rename(&tmp_path, path) {
                    error!(error = %e, path = %path.display(), "failed to rename config file");
                    let _ = fs::remove_file(&tmp_path);
                    return;
                }
                debug!(path = %path.display(), "saved user configuration atomically");
            }
            Err(e) => {
                error!(error = %e, "failed to serialize config JSON");
            }
        }
    }

    /// Remember the most recently opened game folder.
    pub fn set_last_game_folder(&mut self, folder: impl AsRef<Path>) {
        self.last_game_folder = Some(folder.as_ref().to_path_buf());
        self.save();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_app_config_roundtrip() {
        // Write into a disposable directory and read back through the production decode
        // path; never touch the real user config under the platform default app dir.
        let dir = tempfile::tempdir().expect("temp config directory");
        let path = dir.path().join("config.json");

        let cfg = AppConfig {
            last_game_folder: Some(PathBuf::from("/tmp/fefw_test_game_folder")),
            current_language: Some("zh-CN".to_string()),
            theme_mode: Some("Light".to_string()),
        };
        cfg.save_to(&path);

        let loaded = AppConfig::load_from(&path);
        assert_eq!(loaded.last_game_folder, cfg.last_game_folder);
        assert_eq!(loaded.current_language, cfg.current_language);
        assert_eq!(loaded.theme_mode, cfg.theme_mode);
    }
}
