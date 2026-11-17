//! Typed failures returned by the assets-to-core converter.

use fefw_core::error::SaveError;
use thiserror::Error;

/// Failure at the catalog bridge boundary.
///
/// Save-file failures keep their [`SaveError`] source so callers can tell "the save could
/// not be read" apart from "the catalog rules were rejected".
#[derive(Debug, Error)]
pub enum CatalogBridgeError {
    /// The input archive does not carry the registered schema identifier.
    #[error("catalog schema id mismatch: expected {expected}, got {actual}")]
    SchemaId {
        expected: &'static str,
        actual: String,
    },
    /// The input archive carries an unsupported schema version.
    #[error("catalog schema version mismatch: expected {expected}, got {actual}")]
    SchemaVersion { expected: u32, actual: u32 },
    /// The requested core rule schema is not the registered target.
    #[error("core schema id mismatch: expected {expected}, got {actual}")]
    CoreSchemaId {
        expected: &'static str,
        actual: String,
    },
    /// The requested core rule schema version is not the registered target.
    #[error("core schema version mismatch: expected {expected}, got {actual}")]
    CoreSchemaVersion { expected: u32, actual: u32 },
    /// A required fingerprint does not match the converted topology.
    #[error("catalog fingerprint mismatch: expected {expected}, got {actual}")]
    FingerprintMismatch { expected: String, actual: String },
    /// Two source records claim the same canonical item identity.
    #[error("catalog item 0x{item_hash:08X} is duplicated")]
    DuplicateItem { item_hash: u32 },
    /// A source stack home is malformed or outside the fixed-home range.
    #[error(
        "catalog item 0x{item_hash:08X} has invalid home ordinal {ordinal}, slot {slot}, expected {expected_slot}"
    )]
    InvalidHome {
        item_hash: u32,
        ordinal: u16,
        slot: u16,
        expected_slot: u16,
    },
    /// Two source records claim the same fixed stack home.
    #[error("catalog stack home ordinal {ordinal}, slot {slot} is duplicated")]
    DuplicateHome { ordinal: u16, slot: u16 },
    /// A source stack capacity is outside the profile range.
    #[error("catalog item 0x{item_hash:08X} has invalid capacity {capacity}, max {max}")]
    InvalidCapacity {
        item_hash: u32,
        capacity: u16,
        max: u16,
    },
    /// The save convoy could not be read for rule projection.
    #[error("could not read the save convoy for rule projection: {source}")]
    SaveConvoy {
        /// The save-file failure that stopped the projection.
        #[source]
        source: SaveError,
    },
    /// A save unit record could not be read for rule projection.
    #[error("could not read save unit {index} for rule projection: {source}")]
    SaveUnit {
        /// Zero-based index of the unit record that failed.
        index: usize,
        /// The save-file failure that stopped the projection.
        #[source]
        source: SaveError,
    },
}
