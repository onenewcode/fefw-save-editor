//! Document buffer and stable record index mapping.

use serde::{Deserialize, Serialize};
use std::collections::HashSet;

use crate::application::storage::workspace_reader::{CapturedFile, FileCapability};
use crate::application::workspace::{DocumentGeneration, FileId, OpaqueRecordId, PathKey};
use fefw_core::domain::save_file::SaveFile;
use fefw_core::error::{Result, SaveError};

/// Monotonically increasing revision counter for a document's working state.
#[derive(
    Copy, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Debug, Default, Serialize, Deserialize,
)]
pub struct DocumentRevision(pub u64);

impl DocumentRevision {
    pub fn initial() -> Self {
        Self(1)
    }

    pub fn next(&self) -> Self {
        Self(self.0 + 1)
    }
}

/// Stable record identities in their current physical order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RecordIndex {
    next_id: u64,
    ids: Vec<OpaqueRecordId>,
}

impl Default for RecordIndex {
    fn default() -> Self {
        Self::new()
    }
}

impl RecordIndex {
    pub fn new() -> Self {
        Self {
            next_id: 1,
            ids: Vec::new(),
        }
    }

    /// Initialize mapping from existing save file units.
    pub fn init_from_save(&mut self, save: &SaveFile) {
        let count = save.units().unwrap_or_default().len();
        self.ids = (0..count).map(|_| self.allocate_id()).collect();
    }

    pub(crate) fn get_idx(&self, record_id: OpaqueRecordId) -> Option<usize> {
        self.ids
            .iter()
            .position(|candidate| *candidate == record_id)
    }

    pub(crate) fn get_record_id(&self, idx: usize) -> Option<OpaqueRecordId> {
        self.ids.get(idx).copied()
    }

    pub(crate) fn allocate_id(&mut self) -> OpaqueRecordId {
        let id = OpaqueRecordId(self.next_id);
        self.next_id += 1;
        id
    }

    /// Record that a unit was added at index `new_idx`.
    pub(crate) fn on_unit_added(&mut self, new_idx: usize, record_id: OpaqueRecordId) {
        self.ids.insert(new_idx.min(self.ids.len()), record_id);
    }

    /// Record that a unit was deleted at index `del_idx`.
    pub(crate) fn on_unit_removed(&mut self, del_idx: usize) -> Option<OpaqueRecordId> {
        (del_idx < self.ids.len()).then(|| self.ids.remove(del_idx))
    }

    pub(crate) fn len(&self) -> usize {
        self.ids.len()
    }

    /// Return records in their current physical order, independent of person IDs.
    pub(crate) fn ordered_ids(&self) -> &[OpaqueRecordId] {
        &self.ids
    }

    /// Rebuild positions without allocating new identities or reusing retired ones.
    pub(super) fn with_order(&self, ids: &[OpaqueRecordId]) -> Self {
        Self {
            next_id: self.next_id,
            ids: ids.to_vec(),
        }
    }
}

/// Metadata entry representing a registered file in the workspace.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct DocumentEntry {
    pub file_id: FileId,
    pub path_key: PathKey,
    pub display_path: String,
    pub capability: FileCapability,
    pub byte_len: u64,
    pub content_sha256: [u8; 32],
    pub document_generation: DocumentGeneration,
}

/// Document buffer separating raw bytes from on-demand domain parsing.
#[derive(Clone, Debug)]
pub struct DocumentBuffer {
    pub(crate) entry: DocumentEntry,
    pub(crate) baseline_bytes: Vec<u8>,
    pub(crate) working_bytes: Vec<u8>,
    pub(crate) parsed_baseline: Option<SaveFile>,
    pub(crate) parsed_working: Option<SaveFile>,
    pub(crate) record_index: RecordIndex,
    /// Identities in the accepted baseline; retained through scoped discard.
    pub(crate) baseline_record_index: RecordIndex,
    /// Catalog hashes used to interpret support edits in this document.
    pub(crate) known_support_hashes: HashSet<u32>,
    pub(crate) revision: DocumentRevision,
}

impl DocumentBuffer {
    /// Create a document buffer from a captured file.
    pub fn from_captured(captured: &CapturedFile, generation: DocumentGeneration) -> Result<Self> {
        let entry = DocumentEntry {
            file_id: captured.file_id,
            path_key: captured.path_key.clone(),
            display_path: captured.display_path.clone(),
            capability: captured.capability.clone(),
            byte_len: captured.byte_len,
            content_sha256: captured.content_sha256,
            document_generation: generation,
        };

        let (parsed_base, parsed_work, record_index) = match &captured.capability {
            FileCapability::DomainEditable => {
                match SaveFile::from_bytes(captured.bytes.clone(), None) {
                    Ok(sf) => {
                        let mut r_idx = RecordIndex::new();
                        r_idx.init_from_save(&sf);
                        (Some(sf.clone()), Some(sf), r_idx)
                    }
                    Err(_) => (None, None, RecordIndex::new()),
                }
            }
            _ => (None, None, RecordIndex::new()),
        };

        Ok(Self {
            entry,
            baseline_bytes: captured.bytes.clone(),
            working_bytes: captured.bytes.clone(),
            parsed_baseline: parsed_base,
            parsed_working: parsed_work,
            baseline_record_index: record_index.clone(),
            record_index,
            known_support_hashes: HashSet::new(),
            revision: DocumentRevision::initial(),
        })
    }

    pub fn is_domain_editable(&self) -> bool {
        self.entry.capability.is_domain_editable() && self.parsed_working.is_some()
    }

    /// Returns immutable file metadata for presentation contracts.
    #[must_use]
    pub fn entry(&self) -> &DocumentEntry {
        &self.entry
    }

    /// Returns the current document revision.
    #[must_use]
    pub fn revision(&self) -> DocumentRevision {
        self.revision
    }

    /// Finds the current physical position of one stable record.
    #[must_use]
    pub fn record_position(&self, record_id: OpaqueRecordId) -> Option<usize> {
        self.record_index.get_idx(record_id)
    }

    /// Returns the stable record identity at one current physical position.
    #[must_use]
    pub fn record_id_at(&self, index: usize) -> Option<OpaqueRecordId> {
        self.record_index.get_record_id(index)
    }

    /// Finds the physical position of one record in the accepted baseline.
    #[must_use]
    pub fn baseline_record_position(&self, record_id: OpaqueRecordId) -> Option<usize> {
        self.baseline_record_index.get_idx(record_id)
    }

    /// Returns the exact accepted baseline bytes.
    #[must_use]
    pub fn baseline_bytes(&self) -> &[u8] {
        &self.baseline_bytes
    }

    /// Returns the parsed working save for read-only projection.
    #[must_use]
    pub fn working_save(&self) -> Option<&SaveFile> {
        self.parsed_working.as_ref()
    }

    /// Returns the parsed accepted baseline for read-only projection.
    #[must_use]
    pub fn baseline_save(&self) -> Option<&SaveFile> {
        self.parsed_baseline.as_ref()
    }

    pub(crate) fn save_for_edit(&self) -> Result<&SaveFile> {
        self.parsed_working.as_ref().ok_or_else(|| {
            SaveError::Corrupted(format!(
                "Document {} is not domain editable (capability: {:?})",
                self.entry.display_path, self.entry.capability
            ))
        })
    }

    /// Returns the working save for crate-internal candidate mutation.
    pub(crate) fn working_save_mut(&mut self) -> Result<&mut SaveFile> {
        self.parsed_working.as_mut().ok_or_else(|| {
            SaveError::Corrupted(format!(
                "Document {} is not domain editable (capability: {:?})",
                self.entry.display_path, self.entry.capability
            ))
        })
    }

    /// Returns the exact working container bytes for read-only inspection.
    #[must_use]
    pub fn working_bytes(&self) -> &[u8] {
        &self.working_bytes
    }

    /// Compare actual editable content without recompressing an unchanged container.
    pub fn has_changes(&self) -> bool {
        match (&self.parsed_baseline, &self.parsed_working) {
            (Some(base), Some(work)) => {
                base.container().payload != work.container().payload
                    || base.container().raw != work.container().raw
            }
            _ => self.baseline_bytes != self.working_bytes,
        }
    }

    /// Align baseline identities when structural edits produce exactly the accepted bytes.
    /// No version is needed, and IDs retired during those edits remain retired.
    pub fn reconcile_unchanged_records(&mut self) -> bool {
        if !self.has_changes()
            && self.baseline_record_index.ordered_ids() != self.record_index.ordered_ids()
        {
            self.baseline_record_index = self.record_index.clone();
            return true;
        }
        false
    }

    /// Restore the accepted baseline while keeping the record-ID allocation watermark.
    pub(super) fn reset_to_baseline(&mut self) {
        self.working_bytes = self.baseline_bytes.clone();
        self.parsed_working = self.parsed_baseline.clone();
        self.record_index = self
            .record_index
            .with_order(self.baseline_record_index.ordered_ids());
    }

    /// Accept verified saved bytes and retain stable identities for surviving records.
    pub fn accept_saved(&mut self, bytes: Vec<u8>, sha256: [u8; 32]) {
        self.entry.byte_len = bytes.len() as u64;
        self.entry.content_sha256 = sha256;
        self.working_bytes = bytes.clone();
        self.baseline_bytes = bytes;
        self.parsed_baseline = self.parsed_working.clone();
        self.baseline_record_index = self.record_index.clone();
        self.revision = self.revision.next();
    }

    /// Encode the current working state to raw disk bytes.
    /// If domain editable and parsed_working is present, serializes the container.
    /// Otherwise, returns working_bytes.
    pub fn encode_working(&self) -> Result<Vec<u8>> {
        if !self.has_changes() {
            Ok(self.baseline_bytes.clone())
        } else if let Some(save) = &self.parsed_working {
            save.container().to_bytes(19)
        } else {
            Ok(self.working_bytes.clone())
        }
    }
}
