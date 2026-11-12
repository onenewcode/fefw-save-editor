//! Domain Layer: Pure business entities, aggregates, and game rules.

pub mod catalog;
pub mod convoy;
pub mod economy;
pub mod flag_registry;
pub mod mounts;
pub mod preset;
pub mod save_file;
pub mod support_matrix;
pub mod unit;

pub use catalog::{Catalog, FlagMeta, ItemMeta, JobMeta, SkillMeta, SupportPairMeta, UnitMeta};
pub use convoy::{CONVOY_CAPACITY, ConvoyAggregate, ConvoySlot};
pub use economy::{EconomyAggregate, GameSettings};
pub use flag_registry::{FlagEntry, FlagMap, FlagRegistryAggregate};
pub use mounts::{LEGION_CAPACITY, Legion, LegionPool, RIDE_CAPACITY, Ride, RidePool};
pub use preset::UnitPreset;
pub use save_file::SaveFile;
pub use support_matrix::{MAX_SUPPORT_POINTS, SupportEntry, SupportMatrixAggregate};
pub use unit::{CarriedItem, UnitAggregate, UnitClassEntry, UnitStats, WeaponMastery};
