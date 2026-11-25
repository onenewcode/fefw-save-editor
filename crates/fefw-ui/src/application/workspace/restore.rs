//! Restore a committed version back into the workspace files.
//!
//! The adapter resolves the dirty/ownership checks and installs the reopened
//! session; this use case builds the restore plan from the committed version and
//! runs the disk transaction through the core persistence layer.

use std::path::Path;

use crate::application::history::HistoryStore;
use crate::application::history::{VersionId, VersionRecord};
use crate::application::storage::persist::{self, PlanAction, PlanActionKind, SavePlan};
use crate::application::storage::workspace_reader::{CapturedFile, FileCapability};
use crate::application::workspace::identity::{FileId, WorkspaceId};
use crate::application::workspace::session::WorkspaceSession;
use fefw_core::error::{Result, SaveError};

/// Writes every managed file of `version_id` back into `root` and publishes a
/// new committed version with the restore provenance.
///
/// # Errors
///
/// Returns a missing target, an unreadable object, or a transaction error.
pub fn restore_workspace(
    session: &mut WorkspaceSession,
    history: &mut HistoryStore,
    root: &Path,
    workspace_id: WorkspaceId,
    version_id: VersionId,
) -> Result<VersionRecord> {
    let target = history
        .get_version(version_id)?
        .ok_or_else(|| SaveError::Corrupted("Restore target version not found".to_string()))?;

    let mut actions = Vec::new();
    let mut payload_files = Vec::new();

    for entry in &target.files {
        let bytes = history.read_file_bytes(&entry.content_sha256)?;
        let current = session
            .documents
            .iter()
            .find(|document| document.entry.path_key == entry.path_key);

        let action_kind = if let Some(document) = current {
            if document.entry.content_sha256 == entry.content_sha256 {
                PlanActionKind::Preserve {
                    sha256: entry.content_sha256,
                }
            } else {
                PlanActionKind::Replace {
                    pre_sha256: document.entry.content_sha256,
                    post_sha256: entry.content_sha256,
                    byte_len: entry.byte_len,
                }
            }
        } else {
            PlanActionKind::Create {
                post_sha256: entry.content_sha256,
                byte_len: entry.byte_len,
            }
        };

        actions.push(PlanAction {
            path_key: entry.path_key.clone(),
            kind: action_kind,
        });

        payload_files.push(CapturedFile {
            file_id: current
                .map(|document| document.entry.file_id)
                .unwrap_or(FileId(1)),
            path_key: entry.path_key.clone(),
            display_path: entry.display_path.clone(),
            byte_len: entry.byte_len,
            content_sha256: entry.content_sha256,
            bytes,
            capability: FileCapability::ReadOnlyRaw,
        });
    }

    // Remove files that exist in the current workspace but were absent from the
    // target version.
    for document in &session.documents {
        if !target
            .files
            .iter()
            .any(|entry| entry.path_key == document.entry.path_key)
        {
            actions.push(PlanAction {
                path_key: document.entry.path_key.clone(),
                kind: PlanActionKind::Remove {
                    pre_sha256: document.entry.content_sha256,
                },
            });
        }
    }

    let plan = SavePlan::new(workspace_id, actions);
    persist::execute_restore(
        root,
        &plan,
        &payload_files,
        version_id,
        history.repository_mut(),
    )
}
