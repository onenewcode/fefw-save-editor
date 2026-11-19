//! Error types for the UI i18n module.

use std::path::PathBuf;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum I18nError {
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),

    #[error("YAML serialization error: {0}")]
    Yaml(#[from] serde_yaml::Error),

    #[error("Locale '{0}' not registered")]
    LocaleNotFound(String),

    #[error("invalid locale pack at {path:?}: {source}")]
    LocalePack {
        path: PathBuf,
        #[source]
        source: Box<I18nError>,
    },

    #[error("Corrupted locale asset: {0}")]
    Corrupted(String),
}

pub type Result<T> = std::result::Result<T, I18nError>;
