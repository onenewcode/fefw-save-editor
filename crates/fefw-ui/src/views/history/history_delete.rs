//! History delete confirmation model.
//!
//! Deletion is only available for committed versions that are neither the initial
//! baseline nor the current version. The confirmation captures the stable
//! `VersionId` and display number, so a version that disappeared or became
//! protected between preview and confirm is refused without mutating anything.

use crate::application::history::VersionRecord;

use super::list::{
    HistoryDeleteTarget, delete_target, delete_target_matches, version_delete_protected,
};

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
