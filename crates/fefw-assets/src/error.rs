//! Error types for the fefw-assets crate.

use thiserror::Error;

#[derive(Debug, Error)]
pub enum AssetError {
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),

    #[error("Catalog or language asset not found: {0}")]
    CatalogNotFound(String),

    #[error("Corrupted asset: {0}")]
    Corrupted(String),
}

pub type Result<T> = std::result::Result<T, AssetError>;
