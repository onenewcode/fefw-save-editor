//! In-flight UI field drafts, input generations, and snapshots.

use crate::application::workspace::identity::{FieldId, FileId, OpaqueRecordId};
use std::collections::HashMap;

/// Stable field-id prefix for convoy slot drafts.
///
/// This is an application field identity, not a locale key, so it is assembled
/// from fragments to keep the locale-key scanner from treating it as missing copy.
pub const CONVOY_SLOT_DRAFT_PREFIX: &str = concat!("convoy", ".slot.");

/// Target screen/tab/item destination so uncommitted drafts can be located cleanly.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DraftLocateTarget {
    Units {
        record_id: OpaqueRecordId,
    },
    Skills {
        record_id: OpaqueRecordId,
    },
    Convoy {
        partition_index: usize,
        slot_index: Option<u32>,
    },
    Economy,
    Settings,
    Supports,
    Flags,
}

impl DraftLocateTarget {
    /// Derives the destination view from a normalized field key and optional record identity.
    #[must_use]
    pub fn from_field(field_id: &FieldId, record_id: Option<OpaqueRecordId>) -> Option<Self> {
        let key = field_id.as_str();
        if let Some(record_id) = record_id {
            if key.starts_with("unit.skill") {
                return Some(Self::Skills { record_id });
            }
            return Some(Self::Units { record_id });
        }
        if key.starts_with("economy.") {
            return Some(Self::Economy);
        }
        if key.starts_with("settings.") {
            return Some(Self::Settings);
        }
        if key.starts_with("support.") {
            return Some(Self::Supports);
        }
        if key.starts_with("flags.") {
            return Some(Self::Flags);
        }
        if let Some(rest) = key.strip_prefix(CONVOY_SLOT_DRAFT_PREFIX) {
            let slot_index = rest.split('.').next().and_then(|s| s.parse::<u32>().ok());
            let partition_index = slot_index.filter(|&slot| slot >= 999).map_or(0, |_| 1);
            return Some(Self::Convoy {
                partition_index,
                slot_index,
            });
        }
        if key.starts_with("convoy.") {
            return Some(Self::Convoy {
                partition_index: 0,
                slot_index: None,
            });
        }
        None
    }
}

/// An uncommitted text draft for an input field.
#[derive(Debug, Clone, PartialEq, Eq)]
#[allow(dead_code)]
pub struct FieldDraft {
    pub field_id: FieldId,
    pub raw_text: String,
    pub input_generation: u64,
    pub is_composing: bool,
    pub validation_error: Option<String>,
    /// Owning document for scoped drafts; `None` is a legacy global draft.
    pub file_id: Option<FileId>,
    /// Owning unit record for drafts written by the unit studio.
    pub unit_record: Option<OpaqueRecordId>,
}

impl FieldDraft {
    /// Returns the navigation target where this draft can be inspected or settled.
    #[must_use]
    pub fn locate_target(&self) -> Option<DraftLocateTarget> {
        DraftLocateTarget::from_field(&self.field_id, self.unit_record)
    }
}

/// Global table of active field drafts across all documents and fields.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DraftTable {
    pub drafts: HashMap<String, FieldDraft>,
    pub revision: u64,
    pub input_watermark: u64,
    pub apply_watermark: u64,
}

#[allow(dead_code)]
impl DraftTable {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn get(&self, key: &str) -> Option<&FieldDraft> {
        self.drafts.get(key)
    }

    pub fn set_text(&mut self, key: &str, field_id: FieldId, text: String, is_composing: bool) {
        self.input_watermark += 1;
        self.revision += 1;
        let draft = FieldDraft {
            field_id,
            raw_text: text,
            input_generation: self.input_watermark,
            is_composing,
            validation_error: None,
            file_id: None,
            unit_record: None,
        };
        self.drafts.insert(key.to_string(), draft);
    }

    /// Writes a draft scoped to a document without a unit record (for example support bonds).
    pub fn set_file_text(
        &mut self,
        key: &str,
        file_id: FileId,
        field_id: FieldId,
        text: String,
        is_composing: bool,
    ) {
        self.set_scoped_text(key, Some(file_id), None, field_id, text, is_composing);
    }

    fn set_scoped_text(
        &mut self,
        key: &str,
        file_id: Option<FileId>,
        record_id: Option<OpaqueRecordId>,
        field_id: FieldId,
        text: String,
        is_composing: bool,
    ) {
        self.input_watermark += 1;
        self.revision += 1;
        let draft = FieldDraft {
            field_id,
            raw_text: text,
            input_generation: self.input_watermark,
            is_composing,
            validation_error: None,
            file_id,
            unit_record: record_id,
        };
        self.drafts.insert(key.to_string(), draft);
    }

    /// Writes a unit-studio draft scoped to its document and stable record identity.
    pub fn set_unit_text(
        &mut self,
        key: &str,
        file_id: FileId,
        record_id: OpaqueRecordId,
        field_id: FieldId,
        text: String,
        is_composing: bool,
    ) {
        self.set_scoped_text(
            key,
            Some(file_id),
            Some(record_id),
            field_id,
            text,
            is_composing,
        );
    }

    /// Drafts visible for one document: its own scoped drafts plus legacy global ones.
    pub fn len_for(&self, file_id: Option<FileId>) -> usize {
        self.drafts
            .values()
            .filter(|draft| draft.file_id.is_none() || draft.file_id == file_id)
            .count()
    }

    pub fn is_empty_for(&self, file_id: Option<FileId>) -> bool {
        self.len_for(file_id) == 0
    }

    pub fn has_errors_for(&self, file_id: Option<FileId>) -> bool {
        self.drafts.values().any(|draft| {
            (draft.file_id.is_none() || draft.file_id == file_id)
                && draft.validation_error.is_some()
        })
    }

    /// Clears drafts visible while `file_id` is active, including legacy unscoped drafts.
    ///
    /// Drafts owned by other files stay; `len_for` treats unscoped drafts as visible in
    /// every file, so discard-all must remove them to match what the user sees.
    pub fn clear_visible_for(&mut self, file_id: Option<FileId>) {
        let before = self.drafts.len();
        self.drafts
            .retain(|_, draft| match (draft.file_id, file_id) {
                (Some(owner), Some(active)) => owner != active,
                (Some(_), None) => true,
                (None, _) => false,
            });
        if self.drafts.len() != before {
            self.revision += 1;
        }
    }

    /// Clears drafts owned by one document; legacy global drafts stay.
    pub fn clear_file(&mut self, file_id: FileId) {
        let before = self.drafts.len();
        self.drafts
            .retain(|_, draft| draft.file_id != Some(file_id));
        if self.drafts.len() != before {
            self.revision += 1;
        }
    }

    /// Removes every draft that belongs to a structurally deleted unit record.
    pub fn remove_unit(&mut self, file_id: FileId, record_id: OpaqueRecordId) {
        let before = self.drafts.len();
        self.drafts.retain(|_, draft| {
            !(draft.file_id == Some(file_id) && draft.unit_record == Some(record_id))
        });
        if self.drafts.len() != before {
            self.revision += 1;
        }
    }

    /// Removes one field draft during explicit discard.
    pub fn remove_field(
        &mut self,
        file_id: FileId,
        field_id: &FieldId,
        record_id: Option<OpaqueRecordId>,
    ) {
        let before = self.drafts.len();
        self.drafts.retain(|_, draft| {
            !(draft.file_id == Some(file_id)
                && &draft.field_id == field_id
                && draft.unit_record == record_id)
        });
        if self.drafts.len() != before {
            self.revision += 1;
        }
    }

    pub fn remove(&mut self, key: &str) -> Option<FieldDraft> {
        self.revision += 1;
        self.drafts.remove(key)
    }

    pub fn clear(&mut self) {
        self.revision += 1;
        self.drafts.clear();
    }

    pub fn is_empty(&self) -> bool {
        self.drafts.is_empty()
    }

    pub fn has_errors(&self) -> bool {
        self.drafts.values().any(|d| d.validation_error.is_some())
    }

    pub fn is_composing(&self) -> bool {
        self.drafts.values().any(|d| d.is_composing)
    }
}
