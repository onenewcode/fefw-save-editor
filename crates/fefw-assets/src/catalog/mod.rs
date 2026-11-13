//! Game catalog metadata, masteries, and on-demand language resolver.

pub mod common;
pub mod model;
pub mod resolver;

pub use common::{
    DISCIPLINE_KEYS, DISCIPLINE_NAMES, Discipline, FlagCategory, GRADES, InvalidDisciplineError,
    InvalidMasteryGradeError, InvalidSkillListSlotError, ItemKind, MasteryGrade,
    ParseDisciplineError, ParseFlagCategoryError, ParseItemKindError, ParseMasteryGradeError,
    SKILL_LIST_KEYS, SKILL_LIST_NAMES, SKILL_THRESHOLDS, SkillListSlot, grade_label, grade_of,
};
pub use model::{
    ArchivedCommonCatalogArchive, ArchivedLanguageCatalogArchive, CommonCatalogArchive,
    FlagDisplayInfo, FlagDisplayRef, ItemDisplayInfo, ItemDisplayRef, JobDisplayInfo,
    JobDisplayRef, LanguageCatalogArchive, SkillDisplayInfo, SkillDisplayRef,
    SupportPairArchiveEntry, SupportPairInfo, UnitDisplayInfo, UnitDisplayRef,
};
pub use resolver::CatalogResolver;

pub fn find_data_dir() -> Option<std::path::PathBuf> {
    CatalogResolver::find_data_dir()
}
