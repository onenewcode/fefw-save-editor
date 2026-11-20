//! Live workspace state and application composition.
//!
//! The application owns the only live workspace state. Editing, numeric
//! operations, pending changes, read models, save and restore add their
//! behavior in the owning modules rather than through parallel wrappers here.

use std::path::{Path, PathBuf};

use crate::application::storage::workspace_reader::CapturedWorkspace;
use crate::application::workspace::{
    DocumentBuffer, DocumentGeneration, FileCapability, FileId, FolderGeneration, SessionId,
    VersionCoverage, WorkspaceId,
};
use fefw_core::domain::SaveFile;
use fefw_core::domain::convoy_topology::ConvoyTopology;
use fefw_core::error::SaveError;

/// Live workspace state and the only adapter-facing edit application.
pub struct WorkspaceApplication {
    pub(super) workspace_id: WorkspaceId,
    pub(super) session_id: SessionId,
    pub(super) folder_generation: FolderGeneration,
    pub(super) root_path: PathBuf,
    pub(super) coverage: VersionCoverage,
    pub(super) documents: Vec<DocumentBuffer>,
    pub(super) session_revision: u64,
    pub(super) baseline_manifest_hash: [u8; 32],
    pub(super) topology: Option<ConvoyTopology>,
    catalog_identities: super::CatalogIdentityPolicy,
}

impl WorkspaceApplication {
    /// Builds the application-owned workspace from an immutable capture.
    pub fn from_captured(
        captured: CapturedWorkspace,
        session_id: SessionId,
    ) -> std::result::Result<Self, SaveError> {
        let mut documents = Vec::new();
        let document_generation = DocumentGeneration::initial();
        for file in &captured.files {
            documents.push(DocumentBuffer::from_captured(file, document_generation)?);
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
            topology: None,
            catalog_identities: super::CatalogIdentityPolicy::default(),
        })
    }

    pub(crate) fn root_path(&self) -> &Path {
        &self.root_path
    }

    /// Supplies an immutable, core-owned topology and catalog-rule projection.
    ///
    /// Composition roots may obtain this value from the registered catalog bridge.
    /// The application accepts only the canonical core topology and never imports
    /// assets or bridge types.
    #[must_use]
    pub fn with_topology(mut self, topology: ConvoyTopology) -> Self {
        self.topology = Some(topology);
        self
    }

    /// Supplies the source-backed identities allowed for new inventory and skill values.
    #[must_use]
    pub fn with_catalog_identities(mut self, identities: super::CatalogIdentityPolicy) -> Self {
        self.catalog_identities = identities;
        self
    }

    /// Replaces one document generation in an integration fixture.
    #[doc(hidden)]
    pub fn set_document_generation_for_test(
        &mut self,
        file_id: FileId,
        generation: DocumentGeneration,
    ) -> bool {
        let Some(document) = self
            .documents
            .iter_mut()
            .find(|document| document.entry.file_id == file_id)
        else {
            return false;
        };
        document.entry.document_generation = generation;
        true
    }

    /// Replaces one document capability in an integration fixture.
    #[doc(hidden)]
    pub fn set_document_capability_for_test(
        &mut self,
        file_id: FileId,
        capability: FileCapability,
    ) -> bool {
        let Some(document) = self
            .documents
            .iter_mut()
            .find(|document| document.entry.file_id == file_id)
        else {
            return false;
        };
        document.entry.capability = capability;
        true
    }

    /// Rebuilds fixture identities with a new folder generation.
    #[doc(hidden)]
    pub fn set_folder_generation_for_test(&mut self, generation: FolderGeneration) {
        self.folder_generation = generation;
    }

    /// Replaces one working save through fixture candidate validation.
    #[doc(hidden)]
    pub fn replace_working_save_for_test(
        &mut self,
        file_id: FileId,
        save: SaveFile,
    ) -> std::result::Result<(), SaveError> {
        let (index, revision) = {
            let document = self
                .document(file_id)
                .ok_or_else(|| SaveError::Corrupted(format!("Document {file_id} not found")))?;
            if !document.is_domain_editable() {
                return Err(SaveError::Corrupted(format!(
                    "Document {} is not domain editable",
                    document.entry().display_path
                )));
            }
            let mut candidate = document.clone();
            candidate.parsed_working = Some(save);
            candidate.reconcile_unchanged_records();
            candidate.revision = document.revision().next();
            super::discard::validate_candidate(&candidate)?;
            (
                self.documents
                    .iter()
                    .position(|document| document.entry().file_id == file_id)
                    .ok_or_else(|| SaveError::Corrupted(format!("Document {file_id} not found")))?,
                candidate,
            )
        };
        if self.session_revision.checked_add(1).is_none() {
            return Err(SaveError::Corrupted(
                "session revision is exhausted".to_string(),
            ));
        }
        self.documents[index] = revision;
        self.session_revision += 1;
        Ok(())
    }

    /// Removes one document to exercise a stale retained binding.
    #[doc(hidden)]
    pub fn remove_document_for_test(&mut self, file_id: FileId) -> bool {
        let index = self
            .documents
            .iter()
            .position(|document| document.entry().file_id == file_id);
        if let Some(index) = index {
            self.documents.remove(index);
            true
        } else {
            false
        }
    }

    /// Seals fixture support identities through the normal document boundary.
    #[doc(hidden)]
    pub fn set_support_hashes_for_test(
        &mut self,
        file_id: FileId,
        hashes: impl IntoIterator<Item = u32>,
    ) -> std::result::Result<(), SaveError> {
        let document = self
            .document(file_id)
            .ok_or_else(|| SaveError::Corrupted(format!("Document {file_id} not found")))?;
        if !document.known_support_hashes.is_empty() {
            return Err(SaveError::Corrupted(
                "support interpretation has already been sealed".to_string(),
            ));
        }
        let mut candidate = document.clone();
        candidate.known_support_hashes.extend(hashes);
        candidate.revision = document.revision.next();
        let index = self
            .documents
            .iter()
            .position(|document| document.entry().file_id == file_id)
            .ok_or_else(|| SaveError::Corrupted(format!("Document {file_id} not found")))?;
        self.documents[index] = candidate;
        self.session_revision += 1;
        Ok(())
    }

    pub(crate) fn set_topology(&mut self, topology: ConvoyTopology) {
        self.topology = Some(topology);
    }

    pub(super) fn catalog_identity_policy(&self) -> &super::CatalogIdentityPolicy {
        &self.catalog_identities
    }

    pub(crate) fn set_catalog_identities(
        &mut self,
        catalog_identities: super::CatalogIdentityPolicy,
    ) {
        self.catalog_identities = catalog_identities;
    }

    pub(super) fn get_document_mut(&mut self, file_id: FileId) -> Option<&mut DocumentBuffer> {
        self.documents
            .iter_mut()
            .find(|document| document.entry.file_id == file_id)
    }

    /// Borrows the captured documents for read-only presentation and contracts.
    #[must_use]
    pub fn documents(&self) -> &[DocumentBuffer] {
        &self.documents
    }

    /// Borrows one captured document by stable file identity.
    #[must_use]
    pub fn document(&self, file_id: FileId) -> Option<&DocumentBuffer> {
        self.documents
            .iter()
            .find(|document| document.entry.file_id == file_id)
    }

    /// Returns the current application revision.
    #[must_use]
    pub fn session_revision(&self) -> u64 {
        self.session_revision
    }

    /// Returns the stable workspace identity.
    #[must_use]
    pub fn workspace_id(&self) -> WorkspaceId {
        self.workspace_id
    }

    /// Returns the lifetime identity of this open application.
    #[must_use]
    pub fn session_id(&self) -> SessionId {
        self.session_id
    }

    /// Returns the captured folder generation.
    #[must_use]
    pub fn folder_generation(&self) -> FolderGeneration {
        self.folder_generation
    }

    /// Returns the immutable coverage evidence captured for this workspace.
    #[must_use]
    pub fn coverage(&self) -> &VersionCoverage {
        &self.coverage
    }

    /// Captures the identities an adapter must echo back for a guarded operation.
    ///
    /// The binding is produced by the owning application so adapters cannot
    /// construct or forge one from partial field access.
    #[must_use]
    pub fn binding(&self) -> super::WorkspaceBinding {
        super::WorkspaceBinding::from_application(self)
    }
}
