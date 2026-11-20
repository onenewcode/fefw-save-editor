//! Application layer for the desktop editor: guarded edits, the live workspace
//! application, read models, and the application-owned save transaction.
//!
//! Only the UI crate links this module: it needs a workspace, intents, and a
//! save transaction, while `fefw-cli` stays a thin adapter over `fefw-core`.

pub mod history;
pub mod ids;
pub mod storage;
pub mod workspace;
