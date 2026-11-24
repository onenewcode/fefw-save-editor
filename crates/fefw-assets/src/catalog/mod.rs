//! Game catalog metadata, masteries, and on-demand language resolver.

pub mod capabilities;
pub mod common;
pub mod model;
pub mod resolver;

pub use capabilities::{
    AssetsCatalogFingerprint, CATALOG_CAPABILITY_SCHEMA_VERSION, CatalogCapabilityError,
    CatalogCapabilityReason, CatalogCapabilitySnapshot, CatalogItemCapability, CatalogStackability,
    CatalogWriteAccess,
};
pub use common::{
    CatalogRuleEvidence, DISCIPLINE_KEYS, DISCIPLINE_NAMES, Discipline, FlagCategory, GRADES,
    InvalidDisciplineError, InvalidMasteryGradeError, InvalidSkillListSlotError, ItemKind,
    MasteryGrade, ParseDisciplineError, ParseFlagCategoryError, ParseItemKindError,
    ParseMasteryGradeError, SKILL_LIST_KEYS, SKILL_LIST_NAMES, SKILL_THRESHOLDS, SkillListSlot,
    grade_label, grade_of,
};
pub use model::{
    ArchivedCommonCatalogArchive, ArchivedLanguageCatalogArchive, COMMON_CATALOG_FORMAT_VERSION,
    CommonCatalogArchive, FlagDisplayInfo, FlagDisplayRef, ItemDisplayInfo, ItemDisplayRef,
    JobChoice, JobDisplayInfo, JobDisplayRef, LanguageCatalogArchive, SkillDisplayInfo,
    SkillDisplayRef, SupportPairArchiveEntry, SupportPairInfo, UnitChoice, UnitDisplayInfo,
    UnitDisplayRef,
};
pub use resolver::CatalogResolver;

pub fn find_data_dir() -> Option<std::path::PathBuf> {
    CatalogResolver::find_data_dir()
}
