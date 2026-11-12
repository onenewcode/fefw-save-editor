//! # FEFW Core Engine (`fefw-core`)
//!
//! Next-generation save editing and AST parsing engine for Fire Emblem: Fortune's Weave.

pub mod app;
pub mod domain;
pub mod error;
pub mod infra;

pub use app::*;
pub use domain::*;
pub use error::{Result, SaveError};
