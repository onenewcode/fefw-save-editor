//! Document buffer and stable record index mapping.

use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

use crate::application::storage::workspace_reader::{CapturedFile, FileCapability};
use crate::application::workspace::identity::{
    DocumentGeneration, FileId, OpaqueRecordId, PathKey,
};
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

/// Index mapping stable `OpaqueRecordId` to current aggregate positions (e.g. `unit_idx`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecordIndex {
    next_id: u64,
    id_to_idx: HashMap<OpaqueRecordId, usize>,
    idx_to_id: HashMap<usize, OpaqueRecordId>,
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
            id_to_idx: HashMap::new(),
            idx_to_id: HashMap::new(),
        }
    }

    /// Initialize mapping from existing save file units.
    pub fn init_from_save(&mut self, save: &SaveFile) {
        self.id_to_idx.clear();
        self.idx_to_id.clear();
        let units = save.units().unwrap_or_default();
        for (idx, _unit) in units.iter().enumerate() {
            let record_id = OpaqueRecordId(self.next_id);
            self.next_id += 1;
            self.id_to_idx.insert(record_id, idx);
            self.idx_to_id.insert(idx, record_id);
        }
    }

    pub fn get_idx(&self, record_id: OpaqueRecordId) -> Option<usize> {
        self.id_to_idx.get(&record_id).copied()
    }

    pub fn get_record_id(&self, idx: usize) -> Option<OpaqueRecordId> {
        self.idx_to_id.get(&idx).copied()
    }

    pub fn allocate_id(&mut self) -> OpaqueRecordId {
        let id = OpaqueRecordId(self.next_id);
        self.next_id += 1;
        id
    }

    /// Record that a unit was added at index `new_idx`.
    pub fn on_unit_added(&mut self, new_idx: usize, record_id: OpaqueRecordId) {
        // Shift any indices >= new_idx
        let mut new_idx_to_id = HashMap::new();
        let mut new_id_to_idx = HashMap::new();

        for (&r_id, &curr_idx) in &self.id_to_idx {
            let updated_idx = if curr_idx >= new_idx {
                curr_idx + 1
            } else {
                curr_idx
            };
            new_id_to_idx.insert(r_id, updated_idx);
            new_idx_to_id.insert(updated_idx, r_id);
        }

        new_id_to_idx.insert(record_id, new_idx);
        new_idx_to_id.insert(new_idx, record_id);

        self.id_to_idx = new_id_to_idx;
        self.idx_to_id = new_idx_to_id;
    }

    /// Record that a unit was deleted at index `del_idx`.
    pub fn on_unit_removed(&mut self, del_idx: usize) -> Option<OpaqueRecordId> {
        let removed_id = self.idx_to_id.remove(&del_idx)?;
        self.id_to_idx.remove(&removed_id);

        // Shift down indices > del_idx
        let mut new_idx_to_id = HashMap::new();
        let mut new_id_to_idx = HashMap::new();

        for (&r_id, &curr_idx) in &self.id_to_idx {
            let updated_idx = if curr_idx > del_idx {
                curr_idx - 1
            } else {
                curr_idx
            };
            new_id_to_idx.insert(r_id, updated_idx);
            new_idx_to_id.insert(updated_idx, r_id);
        }

        self.id_to_idx = new_id_to_idx;
        self.idx_to_id = new_idx_to_id;

        Some(removed_id)
    }

    pub fn len(&self) -> usize {
        self.id_to_idx.len()
    }

    pub fn is_empty(&self) -> bool {
        self.id_to_idx.is_empty()
    }

    /// Return records in their current physical order, independent of person IDs.
    pub fn ordered_ids(&self) -> Vec<OpaqueRecordId> {
        let mut entries: Vec<_> = self.idx_to_id.iter().collect();
        entries.sort_by_key(|(index, _)| **index);
        entries.into_iter().map(|(_, id)| *id).collect()
    }

    /// Rebuild positions without allocating new identities or reusing retired ones.
    pub(super) fn with_order(&self, ids: &[OpaqueRecordId]) -> Self {
        Self {
            next_id: self.next_id,
            id_to_idx: ids.iter().enumerate().map(|(i, id)| (*id, i)).collect(),
            idx_to_id: ids.iter().enumerate().map(|(i, id)| (i, *id)).collect(),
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
    pub entry: DocumentEntry,
    pub baseline_bytes: Vec<u8>,
    pub working_bytes: Vec<u8>,
    pub parsed_baseline: Option<SaveFile>,
    pub parsed_working: Option<SaveFile>,
    pub record_index: RecordIndex,
    /// Identities in the accepted baseline; retained through scoped discard.
    pub baseline_record_index: RecordIndex,
    /// Catalog hashes used to interpret support edits in this document.
    pub known_support_hashes: HashSet<u32>,
    pub revision: DocumentRevision,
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

    pub fn working_save_mut(&mut self) -> Result<&mut SaveFile> {
        self.parsed_working.as_mut().ok_or_else(|| {
            SaveError::Corrupted(format!(
                "Document {} is not domain editable (capability: {:?})",
                self.entry.display_path, self.entry.capability
            ))
        })
    }

    pub fn working_save(&self) -> Result<&SaveFile> {
        self.parsed_working.as_ref().ok_or_else(|| {
            SaveError::Corrupted(format!(
                "Document {} is not domain editable (capability: {:?})",
                self.entry.display_path, self.entry.capability
            ))
        })
    }

    pub fn baseline_save(&self) -> Option<&SaveFile> {
        self.parsed_baseline.as_ref()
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
            .with_order(&self.baseline_record_index.ordered_ids());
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
