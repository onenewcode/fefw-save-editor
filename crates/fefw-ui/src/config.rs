//! User preferences and session persistence for FEFW Save Editor.

use std::fs;
use std::path::{Path, PathBuf};

use nsh_core::desktop::WindowPlacement;
use serde::{Deserialize, Serialize};
use tracing::{debug, error};

/// Preferred roster width before the user resizes its native divider.
pub const DEFAULT_ROSTER_WIDTH: f32 = 220.0;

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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub window_placement: Option<WindowPlacement>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub roster_width: Option<f32>,
}

impl AppConfig {
    /// Restores a finite roster width within the supported desktop split range.
    pub fn roster_width(&self) -> f32 {
        self.roster_width
            .filter(|width| width.is_finite())
            .unwrap_or(DEFAULT_ROSTER_WIDTH)
            .clamp(
                crate::theme::layout::ROSTER_MIN_WIDTH,
                crate::theme::layout::ROSTER_MAX_WIDTH,
            )
    }

    /// Load configuration from an explicit path (used by tests and injected callers).
    pub fn load_from(path: &Path) -> Self {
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

    /// Save configuration atomically to an explicit path.
    pub fn save_to(&self, path: &Path) -> Result<(), String> {
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
            && let Err(e) = fs::create_dir_all(parent)
        {
            error!(error = %e, path = %parent.display(), "failed to create config parent directory");
            return Err(e.to_string());
        }
        let tmp_path = path.with_extension("tmp");
        match serde_json::to_string_pretty(self) {
            Ok(json) => {
                if let Err(e) = fs::write(&tmp_path, json) {
                    error!(error = %e, path = %tmp_path.display(), "failed to write temporary config file");
                    let _ = fs::remove_file(&tmp_path);
                    return Err(e.to_string());
                }
                if let Err(e) = fs::rename(&tmp_path, path) {
                    error!(error = %e, path = %path.display(), "failed to rename config file");
                    let _ = fs::remove_file(&tmp_path);
                    return Err(e.to_string());
                }
                debug!(path = %path.display(), "saved user configuration atomically");
                Ok(())
            }
            Err(e) => {
                error!(error = %e, "failed to serialize config JSON");
                Err(e.to_string())
            }
        }
    }

    /// Updates recent folders without resolving a directory or writing configuration.
    pub fn remember_game_folder(&mut self, folder: PathBuf) {
        self.last_game_folder = Some(folder.clone());
        self.recent_folders.retain(|existing| existing != &folder);
        self.recent_folders.insert(0, folder);
        self.recent_folders.truncate(5);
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
            window_placement: None,
            roster_width: Some(300.0),
        };
        assert!(cfg.save_to(&path).is_ok());

        let loaded = AppConfig::load_from(&path);
        assert_eq!(loaded.last_game_folder, cfg.last_game_folder);
        assert_eq!(loaded.recent_folders, cfg.recent_folders);
        assert_eq!(loaded.current_language, cfg.current_language);
        assert_eq!(loaded.theme_mode, cfg.theme_mode);
        assert_eq!(loaded.roster_width(), 300.0);
    }

    #[test]
    fn roster_width_preserves_legacy_defaults_and_rejects_invalid_geometry() {
        let legacy: AppConfig = serde_json::from_str("{}").expect("legacy preferences");
        assert_eq!(legacy.roster_width(), DEFAULT_ROSTER_WIDTH);
        for (stored, expected) in [
            (f32::NAN, DEFAULT_ROSTER_WIDTH),
            (100.0, crate::theme::layout::ROSTER_MIN_WIDTH),
            (900.0, crate::theme::layout::ROSTER_MAX_WIDTH),
        ] {
            assert_eq!(
                AppConfig {
                    roster_width: Some(stored),
                    ..AppConfig::default()
                }
                .roster_width(),
                expected
            );
        }
    }
}
