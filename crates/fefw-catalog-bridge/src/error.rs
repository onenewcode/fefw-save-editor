//! Typed failures returned by the assets-to-core converter.

use thiserror::Error;

/// Failure at the catalog bridge boundary.
#[derive(Clone, Debug, Error, PartialEq, Eq)]
pub enum CatalogBridgeError {
    /// The legacy W0 entry point is retained for compatibility.
    #[error("catalog bridge conversion is not implemented in the W0 skeleton")]
    NotImplemented,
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
    /// A source capability requested a write without game-validated evidence.
    #[error("catalog item 0x{item_hash:08X} has write access without game-validated evidence")]
    CapabilityEvidenceMismatch { item_hash: u32 },
}
