//! # FEFW Core Engine (`fefw-core`)
//!
//! Next-generation save editing and AST parsing engine for Fire Emblem: Fortune's Weave.

pub mod app;
pub mod domain;
pub mod error;
pub mod infra;

pub use app::{
    BatchPropagator, Command, DiffEntry, SaveDiff, SearchEngine, SearchResult, SearchResultType,
    SetGameSettingsCommand, SetGoldCommand, SetUnitLevelExpCommand, SetUnitStatsCommand,
    UndoRedoManager,
};
pub use domain::{
    ConvoyAggregate, ConvoySlot, Difficulty, EconomyAggregate, FlagEntry, FlagMap,
    FlagRegistryAggregate, GameMode, GameSettings, Legion, LegionPool, Ride, RidePool, SaveFile,
    SupportEntry, SupportMatrixAggregate, UnitAggregate, UnitClassEntry, UnitPreset, UnitStats,
    WeaponMastery,
};
pub use error::{Result, SaveError};
