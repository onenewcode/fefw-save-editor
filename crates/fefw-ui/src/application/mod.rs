//! Application layer for the desktop editor: save-file commands, the workspace
//! session, read models, and the application-owned save transaction.
//!
//! Only the UI crate links this module: it needs a session, intents, and a
//! save transaction, while `fefw-cli` stays a thin adapter over `fefw-core`.

pub mod commands;
pub mod history;
pub mod ids;
pub mod storage;
pub mod workspace;

pub use commands::{
    ReplaceConvoySlotCommand, SetFlagCommand, SetGameSettingsCommand, SetGoldCommand,
    SetKarmaCommand, SetRenownCommand, SetSupportPairPointsCommand, SetUnitClassCommand,
    SetUnitHpCommand, SetUnitLevelExpCommand, SetUnitMasteryCommand, SetUnitStatsCommand,
};
