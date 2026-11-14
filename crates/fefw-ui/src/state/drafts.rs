//! In-flight UI field drafts, input generations, and snapshots.

use fefw_core::app::workspace::identity::FieldId;
use std::collections::HashMap;

/// An uncommitted text draft for an input field.
#[derive(Debug, Clone, PartialEq, Eq)]
#[allow(dead_code)]
pub struct FieldDraft {
    pub field_id: FieldId,
    pub raw_text: String,
    pub input_generation: u64,
    pub is_composing: bool,
    pub validation_error: Option<String>,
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
        };
        self.drafts.insert(key.to_string(), draft);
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
