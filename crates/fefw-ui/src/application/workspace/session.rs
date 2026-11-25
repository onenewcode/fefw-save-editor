//! Workspace session coordination, intent dispatch, and scoped discard reconstruction.

use std::path::{Path, PathBuf};

use crate::application::storage::workspace_reader::CapturedWorkspace;
use crate::application::workspace::changes::{DiscardPreview, DiscardScope, PendingChangeSet};
use crate::application::workspace::coverage::VersionCoverage;
use crate::application::workspace::document::DocumentBuffer;
use crate::application::workspace::editing::{
    BoundEditError, BoundEditIntent, DocumentBinding, EditBindingError, EditIntent, EditResult,
};
use crate::application::workspace::identity::{
    DocumentGeneration, FileId, FolderGeneration, SessionId, WorkspaceId,
};
use crate::application::workspace::read_model::WorkspaceBinding;
use fefw_core::error::{Result, SaveError};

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

    /// Captures the identities an adapter must echo back for a guarded operation.
    ///
    /// The binding is produced by the owning session so adapters cannot construct or
    /// forge one from partial field access.
    #[must_use]
    pub fn binding(&self) -> WorkspaceBinding {
        WorkspaceBinding::from_session(self)
    }

    pub fn get_document(&self, file_id: FileId) -> Option<&DocumentBuffer> {
        self.documents.iter().find(|d| d.entry.file_id == file_id)
    }

    pub fn get_document_mut(&mut self, file_id: FileId) -> Option<&mut DocumentBuffer> {
        self.documents
            .iter_mut()
            .find(|d| d.entry.file_id == file_id)
    }

    /// Apply an intent synchronously against the current session.
    ///
    /// This is the legacy compatibility entry point. It preserves the existing
    /// success and no-op behavior, returns domain/codec failures unchanged, and
    /// converts target-resolution failures into [`SaveError::Corrupted`]. New
    /// synchronous callers should use [`Self::try_apply_intent`] to retain
    /// typed errors; deferred or worker-produced edits must call
    /// [`EditIntent::bind`] when the intent is resolved and later use
    /// [`Self::apply_bound_intent`].
    ///
    /// # Errors
    ///
    /// Returns [`SaveError::Corrupted`] when [`Self::try_apply_intent`] returns
    /// [`BoundEditError::Resolve`] because the intent's target cannot be bound.
    /// Returns [`BoundEditError::Edit`] unchanged for domain and codec failures.
    ///
    /// [`BoundEditError::Binding`] is not produced by this synchronous path. It
    /// is produced only by [`Self::apply_bound_intent`] when an externally
    /// retained [`BoundEditIntent`] is stale. The defensive `Binding` match arm
    /// is retained for completeness.
    pub fn apply_intent(&mut self, intent: EditIntent) -> Result<EditResult> {
        self.try_apply_intent(intent).map_err(|error| match error {
            BoundEditError::Resolve(binding) => SaveError::Corrupted(binding.to_string()),
            BoundEditError::Binding { reason, .. } => SaveError::Corrupted(reason.to_string()),
            BoundEditError::Edit(edit) => edit,
        })
    }

    /// Apply a synchronous intent while preserving typed resolution and edit failures.
    ///
    /// Like [`Self::apply_intent`], this captures a binding immediately and
    /// cannot infer whether a delayed caller created the intent under an older
    /// session. Deferred work must retain a [`BoundEditIntent`] and call
    /// [`Self::apply_bound_intent`].
    ///
    /// This method does not yield `&mut self` between binding capture and
    /// application. In the current synchronous implementation it can return
    /// [`BoundEditError::Resolve`] or [`BoundEditError::Edit`], but not
    /// [`BoundEditError::Binding`]. The latter remains part of the return type
    /// because [`Self::apply_bound_intent`] produces it for previously captured
    /// bindings, and callers should handle the complete `BoundEditError` surface.
    ///
    /// # Errors
    ///
    /// Returns [`BoundEditError::Resolve`] when the intent's target document
    /// cannot be captured. Returns [`BoundEditError::Edit`] when domain or codec
    /// application fails. [`BoundEditError::Binding`] is not produced by the
    /// current synchronous method because no other access to the session can
    /// occur between capture and validation.
    pub fn try_apply_intent(
        &mut self,
        intent: EditIntent,
    ) -> std::result::Result<EditResult, BoundEditError> {
        let bound = intent.bind(self)?;
        self.apply_bound_intent(bound)
    }

    /// Apply an intent after its document identity has been validated.
    fn apply_intent_unbound(&mut self, intent: EditIntent) -> Result<EditResult> {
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

    /// Capture the identity and revision of an existing document for a later edit.
    ///
    /// # Errors
    ///
    /// Returns [`EditBindingError::MissingDocument`] when `file_id` is not present
    /// in this session.
    pub fn document_binding(
        &self,
        file_id: FileId,
    ) -> std::result::Result<DocumentBinding, EditBindingError> {
        let document = self
            .get_document(file_id)
            .ok_or(EditBindingError::MissingDocument { file_id })?;
        Ok(DocumentBinding::from_observed(
            self.workspace_id,
            self.session_id,
            self.folder_generation,
            file_id,
            document.entry.document_generation,
            document.revision,
        ))
    }

    /// Apply an edit only if its workspace, session, document generation, and
    /// document revision still match the values used to resolve it.
    ///
    /// # Errors
    ///
    /// Returns [`BoundEditError::Binding`] with the complete captured
    /// [`DocumentBinding`] when any identity or revision check fails, including
    /// a removed target document or an intent/binding file mismatch.
    /// Returns [`BoundEditError::Edit`] when domain or codec application fails.
    /// This method does not return [`BoundEditError::Resolve`], which is produced
    /// before a binding exists.
    pub fn apply_bound_intent(
        &mut self,
        bound: BoundEditIntent,
    ) -> std::result::Result<EditResult, BoundEditError> {
        let binding = bound.binding();
        if let Err(reason) = self.validate_bound_intent(&bound) {
            return Err(BoundEditError::Binding { binding, reason });
        }

        let (intent, _) = bound.into_parts();
        Ok(self.apply_intent_unbound(intent)?)
    }

    /// Validate every identity and revision component captured for an edit.
    fn validate_bound_intent(
        &self,
        bound: &BoundEditIntent,
    ) -> std::result::Result<(), EditBindingError> {
        let binding = bound.binding();
        if binding.workspace_id() != self.workspace_id {
            return Err(EditBindingError::WorkspaceChanged {
                expected: binding.workspace_id(),
                actual: self.workspace_id,
            });
        }
        if binding.session_id() != self.session_id {
            return Err(EditBindingError::SessionChanged {
                expected: binding.session_id(),
                actual: self.session_id,
            });
        }
        if binding.folder_generation() != self.folder_generation {
            return Err(EditBindingError::FolderGenerationChanged {
                expected: binding.folder_generation(),
                actual: self.folder_generation,
            });
        }
        if bound.intent().file_id() != binding.file_id() {
            return Err(EditBindingError::IntentFileMismatch {
                intent_file_id: bound.intent().file_id(),
                binding_file_id: binding.file_id(),
            });
        }
        let document =
            self.get_document(binding.file_id())
                .ok_or(EditBindingError::MissingDocument {
                    file_id: binding.file_id(),
                })?;
        if document.entry.document_generation != binding.document_generation() {
            return Err(EditBindingError::DocumentGenerationChanged {
                file_id: binding.file_id(),
                expected: binding.document_generation(),
                actual: document.entry.document_generation,
            });
        }
        if document.revision != binding.document_revision() {
            return Err(EditBindingError::DocumentRevisionChanged {
                file_id: binding.file_id(),
                expected: binding.document_revision(),
                actual: document.revision,
            });
        }

        Ok(())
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
}

impl EditIntent {
    /// Capture the document identity required to apply this intent later.
    ///
    /// # Errors
    ///
    /// Returns [`EditBindingError::MissingDocument`] when the intent targets a
    /// document that is not present in `session`. Domain validation happens only
    /// when the bound intent is later applied.
    pub fn bind(
        &self,
        session: &WorkspaceSession,
    ) -> std::result::Result<BoundEditIntent, EditBindingError> {
        let file_id = self.file_id();
        let binding = session.document_binding(file_id)?;
        Ok(BoundEditIntent::new(self.clone(), binding))
    }
}
