//! Workspace session coordination, intent dispatch, and scoped discard reconstruction.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use uuid::Uuid;

use crate::app::workspace::changes::{DiscardPreview, DiscardScope, PendingChangeSet};
use crate::app::workspace::coverage::VersionCoverage;
use crate::app::workspace::document::DocumentBuffer;
use crate::app::workspace::editing::{EditIntent, EditResult};
use crate::app::workspace::identity::{
    DocumentGeneration, FileId, FolderGeneration, PathKey, SessionId, WorkspaceId,
};
use crate::error::{Result, SaveError};
use crate::infra::workspace_reader::{BaselineToken, CapturedWorkspace};

/// Composite freeze token capturing the coordinated boundary between UI drafts and core session.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompositeFreezeToken {
    pub save_attempt_id: Uuid,
    pub freeze_id: Uuid,
    pub session_id: SessionId,
    pub folder_generation: FolderGeneration,
    pub core_revision: u64,
    pub baseline_manifest_hash: [u8; 32],
    pub coverage_policy_hash: [u8; 32],
    pub draft_set_revision: u64,
    pub input_watermark: u64,
    pub apply_watermark: u64,
    pub settled_generations: Vec<(String, u64)>,
}

/// Active workspace session managing documents, edit intents, and pending changes.
pub struct WorkspaceSession {
    pub workspace_id: WorkspaceId,
    pub session_id: SessionId,
    pub folder_generation: FolderGeneration,
    pub root_path: PathBuf,
    pub coverage: VersionCoverage,
    pub documents: Vec<DocumentBuffer>,
    pub session_revision: u64,
    pub baseline_manifest_hash: [u8; 32],
}

impl WorkspaceSession {
    /// Initialize a workspace session from an immutable capture.
    pub fn from_captured(captured: CapturedWorkspace, session_id: SessionId) -> Result<Self> {
        let mut documents = Vec::new();
        let doc_gen = DocumentGeneration::initial();

        for file in &captured.files {
            let doc = DocumentBuffer::from_captured(file, doc_gen)?;
            documents.push(doc);
        }

        Ok(Self {
            workspace_id: captured.workspace_id,
            session_id,
            folder_generation: captured.folder_generation,
            root_path: captured.root_path,
            coverage: captured.coverage,
            documents,
            session_revision: 1,
            baseline_manifest_hash: captured.manifest_hash,
        })
    }

    pub fn root_path(&self) -> &Path {
        &self.root_path
    }

    pub fn get_document(&self, file_id: FileId) -> Option<&DocumentBuffer> {
        self.documents.iter().find(|d| d.entry.file_id == file_id)
    }

    pub fn get_document_mut(&mut self, file_id: FileId) -> Option<&mut DocumentBuffer> {
        self.documents
            .iter_mut()
            .find(|d| d.entry.file_id == file_id)
    }

    pub fn get_document_by_path(&self, path_key: &PathKey) -> Option<&DocumentBuffer> {
        self.documents
            .iter()
            .find(|d| &d.entry.path_key == path_key)
    }

    /// Apply a typed edit intent.
    pub fn apply_intent(&mut self, intent: EditIntent) -> Result<EditResult> {
        let file_id = intent.file_id();
        let doc = self
            .get_document_mut(file_id)
            .ok_or_else(|| SaveError::Corrupted(format!("Document {} not found", file_id)))?;

        let res = intent.apply(doc)?;
        if let EditResult::Applied { .. } = &res {
            self.session_revision += 1;
        }

        Ok(res)
    }

    /// Compute the current pending change set across all documents.
    pub fn compute_pending_changes(&self) -> PendingChangeSet {
        PendingChangeSet::compute_from_buffers(&self.documents)
    }

    /// Check if there are any pending changes.
    pub fn has_pending_changes(&self) -> bool {
        self.documents.iter().any(DocumentBuffer::has_changes)
    }

    /// Preview what would be discarded by a specific scope.
    pub fn preview_discard(&self, scope: DiscardScope) -> DiscardPreview {
        let current_changes = self.compute_pending_changes();
        let mut discarded = Vec::new();

        for diff in &current_changes.diffs {
            let matches = match &scope {
                DiscardScope::Workspace => true,
                DiscardScope::Document { file_id } => diff.file_id == *file_id,
                DiscardScope::Record { file_id, record_id } => {
                    diff.file_id == *file_id && diff.record_id == Some(*record_id)
                }
                DiscardScope::Field {
                    file_id,
                    field_id,
                    record_id,
                } => {
                    diff.file_id == *file_id
                        && (diff.field_id == *field_id || field_id.as_str() == "unit.record")
                        && diff.record_id == *record_id
                }
            };

            if matches {
                discarded.push(diff.clone());
            }
        }

        let remaining = current_changes.len().saturating_sub(discarded.len());

        DiscardPreview {
            session_id: self.session_id,
            folder_generation: self.folder_generation,
            session_revision: self.session_revision,
            document_revisions: self
                .documents
                .iter()
                .map(|doc| {
                    (
                        doc.entry.file_id,
                        doc.entry.document_generation,
                        doc.revision,
                    )
                })
                .collect(),
            scope,
            discarded_diffs: discarded,
            remaining_diff_count: remaining,
        }
    }

    /// Discard changes within a specific scope and reconstruct the working state.
    pub fn discard_pending(&mut self, scope: DiscardScope) -> Result<PendingChangeSet> {
        let preview = self.preview_discard(scope);
        self.apply_discard(&preview)
    }

    /// Apply a confirmed scope only while its preview still describes the current state.
    ///
    /// # Errors
    ///
    /// Rejects stale previews, missing targets, or invalid candidate reconstructions.
    /// No working document or revision changes unless every candidate validates.
    pub fn apply_discard(&mut self, preview: &DiscardPreview) -> Result<PendingChangeSet> {
        if preview.session_revision != self.session_revision
            || *preview != self.preview_discard(preview.scope.clone())
        {
            return Err(SaveError::Corrupted("discard preview is stale".to_string()));
        }
        super::discard::validate_scope(self, &preview.scope)?;
        if preview.discarded_diffs.is_empty() {
            return Ok(self.compute_pending_changes());
        }
        let mut candidates = Vec::new();
        for (index, document) in self.documents.iter().enumerate() {
            if !preview
                .discarded_diffs
                .iter()
                .any(|diff| diff.file_id == document.entry.file_id)
            {
                continue;
            }
            let mut candidate = document.clone();
            super::discard::restore_scope(&mut candidate, &preview.scope)?;
            super::discard::validate_candidate(&candidate)?;
            candidate.reconcile_unchanged_records();
            candidate.revision = document.revision.next();
            candidates.push((index, candidate));
        }
        for (index, candidate) in candidates {
            self.documents[index] = candidate;
        }
        self.session_revision += 1;
        Ok(self.compute_pending_changes())
    }

    /// Generate baseline token for save transaction validation.
    pub fn baseline_token(&self) -> BaselineToken {
        let mut file_manifests = Vec::new();
        for doc in &self.documents {
            file_manifests.push((
                doc.entry.path_key.clone(),
                doc.entry.file_id,
                doc.entry.content_sha256,
                doc.entry.byte_len,
            ));
        }

        BaselineToken {
            workspace_id: self.workspace_id,
            session_id: self.session_id,
            folder_generation: self.folder_generation,
            coverage_policy_id: self.coverage.policy_id.clone(),
            coverage_policy_hash: self.coverage.policy_hash,
            manifest_hash: self.baseline_manifest_hash,
            file_manifests,
        }
    }

    /// Try to produce a composite freeze token locking UI drafts and core session.
    pub fn try_freeze(
        &self,
        save_attempt_id: Uuid,
        draft_set_revision: u64,
        input_watermark: u64,
        apply_watermark: u64,
        settled_generations: Vec<(String, u64)>,
        baseline_manifest_hash: [u8; 32],
    ) -> CompositeFreezeToken {
        let manifest_hash = if baseline_manifest_hash == [0u8; 32] {
            self.baseline_manifest_hash
        } else {
            baseline_manifest_hash
        };
        CompositeFreezeToken {
            save_attempt_id,
            freeze_id: Uuid::new_v4(),
            session_id: self.session_id,
            folder_generation: self.folder_generation,
            core_revision: self.session_revision,
            baseline_manifest_hash: manifest_hash,
            coverage_policy_hash: self.coverage.policy_hash,
            draft_set_revision,
            input_watermark,
            apply_watermark,
            settled_generations,
        }
    }
}
