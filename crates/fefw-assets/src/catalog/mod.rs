//! Game catalog metadata, masteries, and on-demand language resolver.

pub mod common;
pub mod model;
pub mod resolver;

pub use common::{
    DISCIPLINE_NAMES, GRADES, SKILL_LIST_NAMES, SKILL_THRESHOLDS, grade_label, grade_of,
};
pub use model::{
    ArchivedLanguageCatalogArchive, FlagDisplayInfo, ItemDisplayInfo, JobDisplayInfo,
    LanguageCatalogArchive, SkillDisplayInfo, SupportPairInfo, UnitDisplayInfo,
};
pub use resolver::CatalogResolver;

pub fn find_data_dir() -> Option<std::path::PathBuf> {
    CatalogResolver::find_data_dir()
}
