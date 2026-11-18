//! History view state: version list, comparison, restore preview, and export.

use std::path::PathBuf;

use fefw_core::infra::history::version::{VersionComparison, VersionId, VersionRecord};

/// History view sub-mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum HistorySubMode {
    #[default]
    List,
    Compare,
    RestorePreview,
    Export,
}

/// State tracking the version list and the active comparison or export target.
#[derive(Debug, Default)]
pub struct HistoryViewState {
    pub sub_mode: HistorySubMode,
    pub versions: Vec<VersionRecord>,
    pub selected_version_id: Option<VersionId>,
    pub compare_version_id: Option<VersionId>,
    pub active_comparison: Option<VersionComparison>,
    pub export_target_dir: Option<PathBuf>,
    pub catalog_revision: u64,
}
