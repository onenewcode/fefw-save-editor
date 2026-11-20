//! Restore a committed version back into the workspace files.
//!
//! The adapter resolves dirty/ownership checks. This use case writes the committed version,
//! publishes the restore, and replaces the live documents with clean copies of its payload.

use crate::application::history::HistoryStore;
use crate::application::history::{VersionId, VersionRecord};
use crate::application::storage::persist::{self, PlanAction, PlanActionKind, SavePlan};
use crate::application::storage::workspace_reader::{
    CapturedFile, classify_managed_file, compute_canonical_manifest_hash,
};
use crate::application::workspace::{
    DocumentBuffer, DocumentGeneration, FileId, SessionId, WorkspaceApplication,
};
use fefw_core::domain::identity::PathKey;
use fefw_core::error::{Result, SaveError};

impl WorkspaceApplication {
    /// Writes every managed file of `version_id` back and starts a clean session.
    ///
    /// The live application receives a new session identity and clean baselines. It is built
    /// from transaction-owned bytes after write verification, so it does not rescan or reopen
    /// the folder and history database.
    ///
    /// # Errors
    ///
    /// Returns a missing target, an unreadable object, or a transaction error.
    pub(crate) fn restore_version(
        &mut self,
        history: &mut HistoryStore,
        version_id: VersionId,
    ) -> Result<VersionRecord> {
        let target = history
            .get_version(version_id)?
            .ok_or_else(|| SaveError::Corrupted("Restore target version not found".to_string()))?;

        let mut actions = Vec::new();
        let mut payload_files = Vec::new();
        let mut next_file_id = self
            .documents()
            .iter()
            .map(|document| document.entry().file_id.0)
            .max()
            .unwrap_or(0)
            .checked_add(1)
            .ok_or_else(|| SaveError::Corrupted("file id space is exhausted".to_string()))?;

        for entry in &target.files {
            let bytes = history.read_file_bytes(&entry.content_sha256)?;
            let current = self
                .documents()
                .iter()
                .find(|document| document.entry().path_key == entry.path_key);

            let action_kind = if let Some(document) = current {
                if document.entry().content_sha256 == entry.content_sha256 {
                    PlanActionKind::Preserve {
                        sha256: entry.content_sha256,
                    }
                } else {
                    PlanActionKind::Replace {
                        pre_sha256: document.entry().content_sha256,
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

            let file_id = current.map_or_else(
                || {
                    let file_id = FileId(next_file_id);
                    next_file_id += 1;
                    file_id
                },
                |document| document.entry().file_id,
            );
            let capability = classify_managed_file(
                &entry.path_key,
                &bytes,
                Some(path_for(&self.root_path, &entry.path_key)),
            );
            payload_files.push(CapturedFile {
                file_id,
                path_key: entry.path_key.clone(),
                display_path: entry.display_path.clone(),
                byte_len: entry.byte_len,
                content_sha256: entry.content_sha256,
                bytes,
                capability,
            });
        }

        // Remove files that exist in the current workspace but were absent from the
        // target version.
        for document in self.documents() {
            if !target
                .files
                .iter()
                .any(|entry| entry.path_key == document.entry().path_key)
            {
                actions.push(PlanAction {
                    path_key: document.entry().path_key.clone(),
                    kind: PlanActionKind::Remove {
                        pre_sha256: document.entry().content_sha256,
                    },
                });
            }
        }

        let plan = SavePlan::new(self.workspace_id, actions);
        let maximum_generation = self
            .documents()
            .iter()
            .map(|document| document.entry().document_generation.0)
            .max()
            .unwrap_or(0);
        let generation =
            DocumentGeneration(maximum_generation.checked_add(1).ok_or_else(|| {
                SaveError::Corrupted("document generation is exhausted".to_string())
            })?);
        let documents = payload_files
            .iter()
            .map(|file| DocumentBuffer::from_captured(file, generation))
            .collect::<Result<Vec<_>>>()?;
        let record = persist::execute_restore(
            &self.root_path,
            &plan,
            &payload_files,
            version_id,
            history.repository_mut(),
        )?;

        replace_session(
            self,
            documents,
            compute_canonical_manifest_hash(&payload_files),
        );
        Ok(record)
    }
}

fn replace_session(
    workspace: &mut WorkspaceApplication,
    documents: Vec<DocumentBuffer>,
    baseline_manifest_hash: [u8; 32],
) {
    workspace.session_id = SessionId::new();
    workspace.coverage.managed_file_count = documents.len();
    workspace.documents = documents;
    workspace.session_revision = 1;
    workspace.baseline_manifest_hash = baseline_manifest_hash;
}

fn path_for(root: &std::path::Path, path_key: &PathKey) -> std::path::PathBuf {
    root.join(path_key.as_relative_path())
}
