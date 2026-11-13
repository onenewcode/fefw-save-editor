//! Application Layer: CQRS Commands, Queries, Memento Undo/Redo, Visual Diff, and Search.

pub mod batch;
pub mod commands;
pub mod diff;
pub mod memento;
pub mod search;

pub use batch::{BatchPropagator, SlotMatrixRow};
pub use commands::{
    Command, MaxAllConvoyCommand, RepairConvoyCommand, ReplaceConvoySlotCommand,
    SetConvoySlotQtyCommand, SetFlagCommand, SetGameSettingsCommand, SetGoldCommand,
    SetUnitClassCommand, SetUnitHpCommand, SetUnitLevelExpCommand, SetUnitMasteryCommand,
    SetUnitStatsCommand,
};
pub use diff::{DiffEntry, SaveDiff};
pub use memento::UndoRedoManager;
pub use search::{SearchEngine, SearchResult, SearchResultType};
