//! Domain Layer: Pure business entities, aggregates, and game rules.

pub mod convoy;
pub mod convoy_topology;
pub mod coverage;
pub mod economy;
pub mod flag_registry;
pub mod identity;
pub mod mounts;
pub mod preset;
pub mod save_file;
pub mod support_matrix;
pub mod unit;

pub use convoy::{CONVOY_CAPACITY, ConvoyAggregate, ConvoySlot};
pub use convoy_topology::{
    ActionCapability, CapabilityAccess, CapabilityReason, CatalogFingerprint, ConvoyLayoutState,
    ConvoyTopology, EditAction, FormatFamily, FormatProfile, PayloadPath, REGULAR_SLOTS_131072,
    STACK_CAPACITY_131072, STACK_SLOTS_131072, ScopeCapability, ScopeId, StackHome, Stackability,
    StackabilityUnknownReason, TOTAL_SLOTS_131072, TopologyError,
};
pub use coverage::{
    CoveragePolicy, ExcludedObservation, MANAGED_FILES_V2_DESCRIPTION, MANAGED_FILES_V2_POLICY_ID,
    VersionCoverage,
};
pub use economy::{Difficulty, EconomyAggregate, GameMode, GameSettings};
pub use flag_registry::{FlagEntry, FlagMap, FlagRegistryAggregate};
pub use identity::{
    DocumentGeneration, FieldId, FileId, FolderGeneration, OpaqueRecordId, PathKey, ScanGeneration,
    SessionId, WorkspaceId,
};
pub use mounts::{LEGION_CAPACITY, Legion, LegionPool, RIDE_CAPACITY, Ride, RidePool};
pub use preset::UnitPreset;
pub use save_file::SaveFile;
pub use support_matrix::{MAX_SUPPORT_POINTS, SupportEntry, SupportMatrixAggregate};
pub use unit::{CarriedItem, UnitAggregate, UnitClassEntry, UnitStats, WeaponMastery};
