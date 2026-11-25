//! Shared, language-free assets-to-core catalog-rule bridge.
//!
//! This crate is the only registered location allowed to map `fefw-assets`
//! catalog data to core-owned rule values. `pipeline::convert` validates the
//! registered schema identities, preserves explicit Unknown values, and returns
//! the canonical core topology plus fingerprints. UI and CLI may consume this
//! crate only at their composition roots; `fefw-core` and `fefw-assets` never
//! depend on it.

pub mod error;
mod fingerprint;
pub mod pipeline;
pub mod save_projection;

pub use error::CatalogBridgeError;
pub use fingerprint::FINGERPRINT_SCHEMA_VERSION;
pub use pipeline::{CatalogRuleInput, CatalogRuleOutput, convert};
pub use save_projection::{
    CONVOY_PROFILE_BUILD, CONVOY_PROFILE_CODEC_VERSION, CONVOY_PROFILE_SAVE_VERSION,
    project_save_topology,
};

/// Language-free assets rule-archive schema name.
pub const ASSETS_RULE_SCHEMA_ID: &str = "fefw.assets.editor-rules";
/// Version of [`ASSETS_RULE_SCHEMA_ID`] this crate is prepared to consume.
pub const ASSETS_RULE_SCHEMA_VERSION: u32 = 1;
/// Core-owned rule-input schema name reserved by `edr/2`.
pub const CORE_RULE_SCHEMA_ID: &str = "edr.core.rules";
/// Version of [`CORE_RULE_SCHEMA_ID`] the converter must target.
pub const CORE_RULE_SCHEMA_VERSION: u32 = 1;
/// Data-root-relative path of the language-free assets rule archive.
pub const ASSETS_RULE_ARCHIVE_PATH: &str = "common/editor_rules.rkyv";

/// Opaque bridge entry point for the registered converter.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CatalogBridge;

impl CatalogBridge {
    /// Creates the bridge entry point.
    #[must_use]
    pub const fn new() -> Self {
        Self
    }

    /// Reports whether the converter is implemented in this build.
    #[must_use]
    pub const fn converter_implemented(self) -> bool {
        true
    }
}
