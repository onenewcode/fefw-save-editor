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
    pub last_save_file: Option<PathBuf>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub current_language: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub theme_mode: Option<String>,
}

impl AppConfig {
    /// Load user configuration from `<app_dir>/config.json`.
    pub fn load() -> Self {
        let path = AppPaths::config_file();
        if path.exists() {
            match fs::read_to_string(&path) {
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
        let path = AppPaths::config_file();
        let tmp_path = path.with_extension("tmp");
        match serde_json::to_string_pretty(self) {
            Ok(json) => {
                if let Err(e) = fs::write(&tmp_path, json) {
                    error!(error = %e, path = %tmp_path.display(), "failed to write temporary config file");
                    let _ = fs::remove_file(&tmp_path);
                    return;
                }
                if let Err(e) = fs::rename(&tmp_path, &path) {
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

    /// Remember the most recently opened save file and its parent folder.
    pub fn set_last_save_file(&mut self, file: impl AsRef<Path>) {
        let file_path = file.as_ref().to_path_buf();
        if let Some(parent) = file_path.parent() {
            self.last_game_folder = Some(parent.to_path_buf());
        }
        self.last_save_file = Some(file_path);
        self.save();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_app_config_roundtrip() {
        let mut cfg = AppConfig::default();
        cfg.set_last_game_folder("/tmp/fefw_test_game_folder");
        assert_eq!(
            cfg.last_game_folder,
            Some(PathBuf::from("/tmp/fefw_test_game_folder"))
        );

        cfg.set_last_save_file("/tmp/fefw_test_game_folder/Auto");
        assert_eq!(
            cfg.last_save_file,
            Some(PathBuf::from("/tmp/fefw_test_game_folder/Auto"))
        );
        assert_eq!(
            cfg.last_game_folder,
            Some(PathBuf::from("/tmp/fefw_test_game_folder"))
        );
    }
}
