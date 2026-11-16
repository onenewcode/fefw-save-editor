//! Game entity catalog dictionaries and binary asset resolution.

pub mod catalog;
pub mod error;
pub mod locator;

pub use catalog::{
    CatalogResolver, Discipline, FlagCategory, ItemKind, JobChoice, MasteryGrade, SkillListSlot,
    UnitChoice, find_data_dir,
};
pub use error::{AssetError, Result};
pub use locator::AssetLocator;
