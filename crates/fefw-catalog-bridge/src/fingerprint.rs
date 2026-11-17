//! Reserved fingerprint support for the assets-to-core converter.
//!
//! The canonical field order and the core-owned fingerprint type are frozen by
//! the converter contract, and `pipeline::convert` already emits a
//! `CatalogFingerprint` over that order. This module holds only the schema
//! version constant; the hashing itself lives in the pipeline.

/// Schema version reserved for the canonical bridge fingerprint encoding.
pub const FINGERPRINT_SCHEMA_VERSION: u32 = 1;
