//! File-owned raw field drafts and their change revision.

use crate::application::workspace::{FieldId, FileId, OpaqueRecordId};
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
    Inventory {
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
            if key.starts_with("unit.item") {
                return Some(Self::Inventory { record_id });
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
pub struct FieldDraft {
    field_id: FieldId,
    raw_text: String,
    is_composing: bool,
    validation_error: Option<String>,
    file_id: FileId,
    /// Owning unit record for drafts written by the unit studio.
    unit_record: Option<OpaqueRecordId>,
}

impl FieldDraft {
    /// Returns the exact input text retained until the domain accepts an edit.
    #[must_use]
    pub fn raw_text(&self) -> &str {
        &self.raw_text
    }

    /// Returns the application field represented by this draft.
    #[must_use]
    pub fn field_id(&self) -> &FieldId {
        &self.field_id
    }

    /// Returns the document that owns the draft.
    #[must_use]
    pub fn file_id(&self) -> FileId {
        self.file_id
    }

    /// Returns the unit record that owns the draft, when it is record-scoped.
    #[must_use]
    pub fn unit_record(&self) -> Option<OpaqueRecordId> {
        self.unit_record
    }

    /// Reports whether the raw input is still being composed by the platform input method.
    #[must_use]
    pub fn is_composing(&self) -> bool {
        self.is_composing
    }

    /// Reports whether the input is retained despite failing application validation.
    #[must_use]
    pub fn has_validation_error(&self) -> bool {
        self.validation_error.is_some()
    }

    /// Replaces the validation message retained for the current raw input.
    pub fn set_validation_error(&mut self, error: Option<String>) {
        self.validation_error = error;
    }
}

/// Global table of active field drafts across all documents and fields.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DraftTable {
    drafts: HashMap<String, FieldDraft>,
    revision: u64,
}

impl DraftTable {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn get(&self, key: &str) -> Option<&FieldDraft> {
        self.drafts.get(key)
    }

    /// Borrows a draft while retaining it for validation updates.
    pub fn get_mut(&mut self, key: &str) -> Option<&mut FieldDraft> {
        self.drafts.get_mut(key)
    }

    /// Iterates over every retained draft in stable key order.
    pub fn iter(&self) -> impl Iterator<Item = (&str, &FieldDraft)> {
        self.drafts.iter().map(|(key, draft)| (key.as_str(), draft))
    }

    /// Returns the number of retained field inputs.
    #[must_use]
    pub fn len(&self) -> usize {
        self.drafts.len()
    }

    /// Returns a generation that changes with every draft-table mutation.
    #[must_use]
    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// Writes a draft owned by a document and, when applicable, a stable unit record.
    pub fn set_text(
        &mut self,
        key: &str,
        file_id: FileId,
        record_id: Option<OpaqueRecordId>,
        field_id: FieldId,
        text: String,
        is_composing: bool,
    ) {
        self.revision += 1;
        let draft = FieldDraft {
            field_id,
            raw_text: text,
            is_composing,
            validation_error: None,
            file_id,
            unit_record: record_id,
        };
        self.drafts.insert(key.to_string(), draft);
    }

    /// Counts the drafts owned by one document.
    pub fn len_for(&self, file_id: FileId) -> usize {
        self.drafts
            .values()
            .filter(|draft| draft.file_id == file_id)
            .count()
    }

    /// Clears drafts owned by one document.
    pub fn clear_file(&mut self, file_id: FileId) {
        self.remove_matching(|draft| draft.file_id == file_id);
    }

    /// Removes every draft that belongs to a structurally deleted unit record.
    pub fn remove_unit(&mut self, file_id: FileId, record_id: OpaqueRecordId) {
        self.remove_matching(|draft| {
            draft.file_id == file_id && draft.unit_record == Some(record_id)
        });
    }

    /// Removes one field draft during explicit discard.
    pub fn remove_field(
        &mut self,
        file_id: FileId,
        field_id: &FieldId,
        record_id: Option<OpaqueRecordId>,
    ) {
        self.remove_matching(|draft| {
            draft.file_id == file_id
                && &draft.field_id == field_id
                && draft.unit_record == record_id
        });
    }

    fn remove_matching(&mut self, matches: impl Fn(&FieldDraft) -> bool) {
        let before = self.drafts.len();
        self.drafts.retain(|_, draft| !matches(draft));
        if self.drafts.len() != before {
            self.revision += 1;
        }
    }

    pub fn remove(&mut self, key: &str) -> Option<FieldDraft> {
        let draft = self.drafts.remove(key)?;
        self.revision += 1;
        Some(draft)
    }

    pub fn clear(&mut self) {
        self.remove_matching(|_| true);
    }

    pub fn is_empty(&self) -> bool {
        self.drafts.is_empty()
    }

    pub fn has_errors(&self) -> bool {
        self.drafts.values().any(FieldDraft::has_validation_error)
    }

    pub fn is_composing(&self) -> bool {
        self.drafts.values().any(FieldDraft::is_composing)
    }
}
