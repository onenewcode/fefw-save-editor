//! User preferences and session persistence for FEFW Save Editor.

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use tracing::{debug, error};

use crate::paths::AppPaths;

/// Structured result of persisting `config.json`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConfigSaveOutcome {
    Saved,
    Failed { message: String },
}

impl ConfigSaveOutcome {
    #[must_use]
    pub const fn is_saved(&self) -> bool {
        matches!(self, Self::Saved)
    }

    #[must_use]
    pub fn error_message(&self) -> Option<&str> {
        match self {
            Self::Saved => None,
            Self::Failed { message } => Some(message.as_str()),
        }
    }
}

/// Persistent user configuration for FEFW Save Editor.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct AppConfig {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_game_folder: Option<PathBuf>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub recent_folders: Vec<PathBuf>,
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
    pub fn save(&self) -> ConfigSaveOutcome {
        self.save_to(&AppPaths::config_file())
    }

    /// Save configuration atomically to an explicit path.
    pub(crate) fn save_to(&self, path: &Path) -> ConfigSaveOutcome {
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
            && let Err(e) = fs::create_dir_all(parent)
        {
            error!(error = %e, path = %parent.display(), "failed to create config parent directory");
            return ConfigSaveOutcome::Failed {
                message: e.to_string(),
            };
        }
        let tmp_path = path.with_extension("tmp");
        match serde_json::to_string_pretty(self) {
            Ok(json) => {
                if let Err(e) = fs::write(&tmp_path, json) {
                    error!(error = %e, path = %tmp_path.display(), "failed to write temporary config file");
                    let _ = fs::remove_file(&tmp_path);
                    return ConfigSaveOutcome::Failed {
                        message: e.to_string(),
                    };
                }
                if let Err(e) = fs::rename(&tmp_path, path) {
                    error!(error = %e, path = %path.display(), "failed to rename config file");
                    let _ = fs::remove_file(&tmp_path);
                    return ConfigSaveOutcome::Failed {
                        message: e.to_string(),
                    };
                }
                debug!(path = %path.display(), "saved user configuration atomically");
                ConfigSaveOutcome::Saved
            }
            Err(e) => {
                error!(error = %e, "failed to serialize config JSON");
                ConfigSaveOutcome::Failed {
                    message: e.to_string(),
                }
            }
        }
    }

    /// Remember the most recently opened game folder.
    pub fn set_last_game_folder(&mut self, folder: impl AsRef<Path>) -> ConfigSaveOutcome {
        let path = folder.as_ref().to_path_buf();
        self.last_game_folder = Some(path.clone());
        self.recent_folders.retain(|existing| existing != &path);
        self.recent_folders.insert(0, path);
        self.recent_folders.truncate(5);
        self.save()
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
            recent_folders: vec![PathBuf::from("/tmp/fefw_test_game_folder")],
            current_language: Some("zh-CN".to_string()),
            theme_mode: Some("Light".to_string()),
        };
        assert_eq!(cfg.save_to(&path), ConfigSaveOutcome::Saved);

        let loaded = AppConfig::load_from(&path);
        assert_eq!(loaded.last_game_folder, cfg.last_game_folder);
        assert_eq!(loaded.recent_folders, cfg.recent_folders);
        assert_eq!(loaded.current_language, cfg.current_language);
        assert_eq!(loaded.theme_mode, cfg.theme_mode);
    }
}
