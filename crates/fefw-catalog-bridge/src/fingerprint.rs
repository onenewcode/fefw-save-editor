//! Reserved fingerprint support for the assets-to-core converter.
//!
//! The canonical field order and core-owned fingerprint type are frozen in the
//! W0 contract, but the implementation is owned by WP02 after the core rule
//! input and assets rule archive exist. This module intentionally contains no
//! mapping or hashing logic yet.

/// Schema version reserved for the canonical bridge fingerprint encoding.
pub const FINGERPRINT_SCHEMA_VERSION: u32 = 1;
