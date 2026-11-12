//! Error types for the fefw-assets crate.

use thiserror::Error;

#[derive(Debug, Error)]
pub enum AssetError {
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),

    #[error("YAML serialization error: {0}")]
    Yaml(#[from] serde_yaml::Error),

    #[error("JSON serialization error: {0}")]
    Json(#[from] serde_json::Error),

    #[error("Locale '{0}' not registered")]
    LocaleNotFound(String),

    #[error("Corrupted asset: {0}")]
    Corrupted(String),
}

pub type Result<T> = std::result::Result<T, AssetError>;
