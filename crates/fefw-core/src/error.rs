//! Error types for fefw-core.

use thiserror::Error;

#[derive(Error, Debug)]
pub enum SaveError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    #[error("Invalid magic number: expected 0x{expected:08X}, found 0x{found:08X}")]
    InvalidMagic { expected: u32, found: u32 },

    #[error(
        "Header FNV-1a32 checksum mismatch: expected 0x{expected:08X}, computed 0x{computed:08X}"
    )]
    HeaderChecksumMismatch { expected: u32, computed: u32 },

    #[error(
        "Payload FNV-1 32 checksum mismatch: expected 0x{expected:08X}, computed 0x{computed:08X}"
    )]
    PayloadChecksumMismatch { expected: u32, computed: u32 },

    #[error("Zstd decompression error: {0}")]
    DecompressionError(String),

    #[error("Zstd compression error: {0}")]
    CompressionError(String),

    #[error("Save payload too short: length {0} < minimum required {1}")]
    PayloadTooShort(usize, usize),

    #[error("Invalid block pointer offset {0} outside bounds {1}")]
    InvalidPointer(usize, usize),

    #[error("Block not found: {0}")]
    BlockNotFound(String),

    #[error("Unit not found: 0x{0:08X}")]
    UnitNotFound(u32),

    #[error("Character already exists in this save file: 0x{0:08X}")]
    DuplicateCharacter(u32),

    #[error("Corrupted structure: {0}")]
    Corrupted(String),
}

pub type Result<T> = std::result::Result<T, SaveError>;

pub(crate) fn json_error(context: impl std::fmt::Display, error: serde_json::Error) -> SaveError {
    SaveError::Corrupted(format!("{context}: {error}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_json_error_preserves_context_and_message() {
        let error = serde_json::from_str::<u32>("not json")
            .map_err(|source| json_error("JSON parse", source))
            .expect_err("invalid JSON");
        assert!(matches!(error, SaveError::Corrupted(_)));
        assert!(
            error
                .to_string()
                .starts_with("Corrupted structure: JSON parse: ")
        );
    }
}
