//! History delete confirmation model.
//!
//! Pane registration pending WP00: this file is not yet mounted as an
//! independent pane or registered in `views/history/mod.rs`. It only models
//! the stable target and stale/protected checks for a future delete surface.

use fefw_core::infra::history::version::VersionRecord;

use super::list::{HistoryDeleteTarget, delete_target, delete_target_matches, version_delete_protected};

/// Confirmation snapshot visible in the version row.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct HistoryDeleteConfirmation {
    pub target: HistoryDeleteTarget,
    pub is_current: bool,
}

impl HistoryDeleteConfirmation {
    pub fn new(version: &VersionRecord, is_current: bool) -> Self {
        Self {
            target: delete_target(version),
            is_current,
        }
    }

    /// Refuses a confirmation after the version changed or became protected.
    #[must_use]
    pub fn is_valid_for(&self, version: &VersionRecord, is_current: bool) -> bool {
        delete_target_matches(&self.target, version)
            && !version_delete_protected(version, is_current || self.is_current)
    }
}
