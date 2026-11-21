//! Managed-workspace services used by the application layer.
//!
//! Capture, recovery, atomic save, version history, export, and save discovery
//! describe the workspace on disk rather than the save-file format, so they live
//! with the application layer instead of `fefw-core`.

pub mod export;
pub mod history;
pub mod persist;
pub mod workspace_reader;
