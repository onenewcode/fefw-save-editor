//! Typed edit intents and atomic intent execution.

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
use thiserror::Error;

use crate::application::workspace::{
    DocumentBuffer, DocumentGeneration, DocumentRevision, FieldId, FileId, FolderGeneration,
    OpaqueRecordId, RecordIndex, SessionId, WorkspaceApplication, WorkspaceId,
};
use fefw_core::domain::convoy::ConvoySlot;
use fefw_core::domain::economy::GameSettings;
use fefw_core::domain::unit::{CarriedItem, UnitStats};
use fefw_core::domain::{SaveFile, SupportMatrixAggregate};
use fefw_core::error::{Result, SaveError};

fn record_index(record_index: &RecordIndex, record_id: OpaqueRecordId) -> Result<usize> {
    record_index
        .get_idx(record_id)
        .ok_or_else(|| SaveError::Corrupted(format!("Record {record_id} not found in index")))
}

fn economy(save: &SaveFile) -> Result<fefw_core::domain::EconomyAggregate> {
    save.economy()?
        .ok_or_else(|| SaveError::BlockNotFound("GameUserData".to_string()))
}

fn convoy(save: &SaveFile) -> Result<fefw_core::domain::ConvoyAggregate> {
    save.convoy()?
        .ok_or_else(|| SaveError::BlockNotFound("Transporter".to_string()))
}

fn replace_convoy_slot(
    slots: &mut [ConvoySlot],
    slot_idx: usize,
    item_id: u32,
    qty: u16,
) -> Result<bool> {
    let slot_count = slots.len();
    let current = slots.get_mut(slot_idx).ok_or_else(|| {
        SaveError::Corrupted(format!(
            "Slot index {slot_idx} exceeds convoy length {slot_count}"
        ))
    })?;
    let next = if qty == 0 || item_id == 0 {
        ConvoySlot::empty()
    } else {
        let item = current
            .item
            .as_ref()
            .filter(|item| item.id == item_id)
            .cloned()
            .unwrap_or_else(|| CarriedItem::normal(item_id));
        ConvoySlot::new(qty, item)
    };
    let changed = *current != next;
    *current = next;
    Ok(changed)
}

pub(super) fn support_matrix(
    save: &SaveFile,
    known_hashes: &HashSet<u32>,
) -> Result<SupportMatrixAggregate> {
    save.supports(known_hashes)
        .ok_or_else(|| SaveError::BlockNotFound("SupportMatrix".to_string()))
}

pub(super) fn write_support_points(
    save: &mut SaveFile,
    matrix: &mut SupportMatrixAggregate,
    pair_hash: u32,
    points: u32,
) -> Result<()> {
    if !matrix.set_points_in_place(&mut save.container_mut().payload, pair_hash, points) {
        return Err(SaveError::Corrupted(format!(
            "Failed to write support points for pair 0x{pair_hash:08X}"
        )));
    }
    Ok(())
}

/// Information about a structural change (e.g. unit created, cloned, or removed).
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct StructureChangeInfo {
    pub added_record_id: Option<OpaqueRecordId>,
    pub removed_record_id: Option<OpaqueRecordId>,
}

/// Complete identity captured when an edit is resolved for a document.
///
/// A binding is intentionally narrower than a workspace session revision: an
/// unrelated document may change while an edit is prepared, but the target
/// document must remain at the exact revision from which the UI resolved it.
/// Its fields are private so callers cannot forge or alter an edit identity.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct DocumentBinding {
    workspace_id: WorkspaceId,
    session_id: SessionId,
    folder_generation: FolderGeneration,
    file_id: FileId,
    document_generation: DocumentGeneration,
    document_revision: DocumentRevision,
}

impl DocumentBinding {
    /// Returns the workspace identity captured by this binding.
    pub fn workspace_id(&self) -> WorkspaceId {
        self.workspace_id
    }

    /// Returns the session identity captured by this binding.
    pub fn session_id(&self) -> SessionId {
        self.session_id
    }

    /// Returns the workspace folder generation captured by this binding.
    pub fn folder_generation(&self) -> FolderGeneration {
        self.folder_generation
    }

    /// Returns the target file identity captured by this binding.
    pub fn file_id(&self) -> FileId {
        self.file_id
    }

    /// Returns the target document generation captured by this binding.
    pub fn document_generation(&self) -> DocumentGeneration {
        self.document_generation
    }

    /// Returns the target document revision captured by this binding.
    pub fn document_revision(&self) -> DocumentRevision {
        self.document_revision
    }

    pub(crate) fn from_observed(
        workspace_id: WorkspaceId,
        session_id: SessionId,
        folder_generation: FolderGeneration,
        file_id: FileId,
        document_generation: DocumentGeneration,
        document_revision: DocumentRevision,
    ) -> Self {
        Self {
            workspace_id,
            session_id,
            folder_generation,
            file_id,
            document_generation,
            document_revision,
        }
    }
}

/// A typed edit together with the document identity it was resolved against.
#[derive(Clone, PartialEq, Debug)]
pub struct BoundEditIntent {
    intent: EditIntent,
    binding: DocumentBinding,
}

impl BoundEditIntent {
    /// Returns the edit that was resolved against this binding.
    ///
    /// The returned intent cannot be applied directly to a document. Submit
    /// the bound intent through the workspace application so every identity
    /// check runs first.
    ///
    /// ```compile_fail
    /// use fefw_ui::application::workspace::DocumentBuffer;
    /// use fefw_ui::application::workspace::BoundEditIntent;
    ///
    /// fn bypass(bound: &BoundEditIntent, document: &mut DocumentBuffer) {
    ///     bound.intent().apply(document);
    /// }
    /// ```
    pub fn intent(&self) -> &EditIntent {
        &self.intent
    }

    /// Returns the immutable document identity captured for this edit.
    pub fn binding(&self) -> DocumentBinding {
        self.binding
    }

    pub(super) fn new(intent: EditIntent, binding: DocumentBinding) -> Self {
        Self { intent, binding }
    }

    pub(super) fn into_parts(self) -> (EditIntent, DocumentBinding) {
        (self.intent, self.binding)
    }
}

impl WorkspaceApplication {
    /// Captures the document identity required to apply an intent later.
    ///
    /// # Errors
    ///
    /// Returns [`EditBindingError::MissingDocument`] when the target document is
    /// not present in this application.
    pub fn bind_intent(
        &self,
        intent: &EditIntent,
    ) -> std::result::Result<BoundEditIntent, EditBindingError> {
        let binding = self.document_binding(intent.file_id())?;
        Ok(BoundEditIntent::new(intent.clone(), binding))
    }

    /// Applies an [`EditIntent`] through the live workspace application.
    ///
    /// # Errors
    ///
    /// Returns catalog, binding, domain or codec errors. Rejection does not
    /// mutate the application.
    pub fn apply_intent(
        &mut self,
        intent: EditIntent,
    ) -> std::result::Result<EditResult, BoundEditError> {
        self.catalog_identity_policy().validate(self, &intent)?;
        let bound = self.bind_intent(&intent)?;
        self.apply_bound_intent_inner(bound)
    }

    /// Applies a retained intent if every captured identity is still current.
    ///
    /// # Errors
    ///
    /// Returns catalog, binding, domain or codec errors. This is the only
    /// application entry point for delayed edits.
    pub fn apply_bound_intent(
        &mut self,
        bound: BoundEditIntent,
    ) -> std::result::Result<EditResult, BoundEditError> {
        self.catalog_identity_policy()
            .validate(self, bound.intent())?;
        self.apply_bound_intent_inner(bound)
    }

    /// Capture the identity and revision of an existing document for a later edit.
    ///
    /// # Errors
    ///
    /// Returns [`EditBindingError::MissingDocument`] when `file_id` is not present
    /// in this application.
    pub(crate) fn document_binding(
        &self,
        file_id: FileId,
    ) -> std::result::Result<DocumentBinding, EditBindingError> {
        let document = self
            .document(file_id)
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

    /// Apply an edit only if its complete binding is still current.
    pub(super) fn apply_bound_intent_inner(
        &mut self,
        bound: BoundEditIntent,
    ) -> std::result::Result<EditResult, BoundEditError> {
        let binding = bound.binding();
        if let Err(reason) = self.validate_bound_intent(&bound) {
            return Err(BoundEditError::Binding { binding, reason });
        }

        let (intent, _) = bound.into_parts();
        let file_id = intent.file_id();
        let document = self
            .get_document_mut(file_id)
            .ok_or_else(|| SaveError::Corrupted(format!("Document {file_id} not found")))?;
        let result = intent.apply(document)?;
        if matches!(result, EditResult::Applied { .. }) {
            self.session_revision += 1;
        }
        Ok(result)
    }

    fn validate_bound_intent(
        &self,
        bound: &BoundEditIntent,
    ) -> std::result::Result<(), EditBindingError> {
        let binding = bound.binding();
        self.validate_document_binding(binding)?;
        if bound.intent().file_id() != binding.file_id() {
            return Err(EditBindingError::IntentFileMismatch {
                intent_file_id: bound.intent().file_id(),
                binding_file_id: binding.file_id(),
            });
        }
        Ok(())
    }

    /// Validates a complete document binding against the live workspace state.
    pub(super) fn validate_document_binding(
        &self,
        binding: DocumentBinding,
    ) -> std::result::Result<(), EditBindingError> {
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
        let document =
            self.document(binding.file_id())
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
}

/// Failure raised before an edit reaches domain mutation.
///
/// Binding resolution returns these reasons before a [`DocumentBinding`] can
/// be captured. Failures after capture are wrapped with the complete binding
/// by [`BoundEditError::Binding`].
#[non_exhaustive]
#[derive(Clone, Copy, PartialEq, Eq, Debug, Error)]
pub enum EditBindingError {
    #[error("workspace changed from {expected} to {actual}")]
    WorkspaceChanged {
        expected: WorkspaceId,
        actual: WorkspaceId,
    },
    #[error("session changed from {expected} to {actual}")]
    SessionChanged {
        expected: SessionId,
        actual: SessionId,
    },
    #[error("folder generation changed from {expected:?} to {actual:?}")]
    FolderGenerationChanged {
        expected: FolderGeneration,
        actual: FolderGeneration,
    },
    #[error("document {file_id} does not exist")]
    MissingDocument { file_id: FileId },
    #[error("document generation changed for {file_id} from {expected:?} to {actual:?}")]
    DocumentGenerationChanged {
        file_id: FileId,
        expected: DocumentGeneration,
        actual: DocumentGeneration,
    },
    #[error("document revision changed for {file_id} from {expected:?} to {actual:?}")]
    DocumentRevisionChanged {
        file_id: FileId,
        expected: DocumentRevision,
        actual: DocumentRevision,
    },
    #[error("edit intent targets {intent_file_id}, but binding targets {binding_file_id}")]
    IntentFileMismatch {
        intent_file_id: FileId,
        binding_file_id: FileId,
    },
}

/// Binding validation or domain failure while applying a previously resolved edit.
#[non_exhaustive]
#[derive(Debug, Error)]
pub enum BoundEditError {
    /// The intent could not be resolved to a current document binding.
    ///
    /// This occurs before a [`DocumentBinding`] exists, so it does not carry a
    /// complete binding.
    /// [`crate::application::workspace::WorkspaceApplication::bind_intent`]
    /// produces this variant when its target document is missing.
    #[error(transparent)]
    Resolve(#[from] EditBindingError),
    /// A previously captured binding no longer matches the current session.
    ///
    /// The error retains the complete captured binding and the typed reason with
    /// expected/actual values. This variant is produced by
    /// [`crate::application::workspace::WorkspaceApplication::apply_bound_intent`].
    #[error("document binding is stale: {reason}")]
    Binding {
        binding: DocumentBinding,
        #[source]
        reason: EditBindingError,
    },
    /// Domain or codec application failed after binding validation.
    #[error(transparent)]
    Edit(#[from] SaveError),
}

impl BoundEditError {
    /// Returns the captured binding for a stale binding failure.
    pub fn binding(&self) -> Option<DocumentBinding> {
        match self {
            Self::Binding { binding, .. } => Some(*binding),
            Self::Resolve(_) | Self::Edit(_) => None,
        }
    }

    pub(crate) fn into_save_error(self) -> SaveError {
        match self {
            Self::Resolve(error) => SaveError::Corrupted(error.to_string()),
            Self::Binding { reason, .. } => SaveError::Corrupted(reason.to_string()),
            Self::Edit(error) => error,
        }
    }
}

impl From<BoundEditError> for SaveError {
    fn from(error: BoundEditError) -> Self {
        error.into_save_error()
    }
}

/// Result of applying an edit intent.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum EditResult {
    /// Intent was applied and modified the working copy.
    Applied {
        file_id: FileId,
        new_revision: DocumentRevision,
        structure_change: Option<StructureChangeInfo>,
    },
    /// The requested value was identical to the current value; no modification occurred.
    NoChange { file_id: FileId },
}

/// Strongly-typed edit intent targeting a specific file and domain field/record.
///
/// Candidate execution is internal to the workspace module. External callers
/// must submit a bound intent through the workspace application.
///
/// ```compile_fail
/// use fefw_ui::application::workspace::RecordIndex;
/// use fefw_ui::application::workspace::EditIntent;
/// use fefw_core::domain::SaveFile;
///
/// fn bypass(intent: &EditIntent, save: &mut SaveFile, index: &mut RecordIndex) {
///     intent.execute_candidate(save, index);
/// }
/// ```
#[derive(Clone, PartialEq, Debug)]
pub enum EditIntent {
    SetGold {
        file_id: FileId,
        gold: u32,
    },
    SetRenown {
        file_id: FileId,
        renown: u32,
    },
    SetKarma {
        file_id: FileId,
        karma: u32,
    },
    SetGameSettings {
        file_id: FileId,
        settings: GameSettings,
    },
    SetUnitLevelExp {
        file_id: FileId,
        record_id: OpaqueRecordId,
        level: u8,
        exp: u8,
    },
    SetUnitStats {
        file_id: FileId,
        record_id: OpaqueRecordId,
        stats: UnitStats,
    },
    SetUnitMastery {
        file_id: FileId,
        record_id: OpaqueRecordId,
        entry_idx: usize,
        exp: u16,
    },
    SetUnitClass {
        file_id: FileId,
        record_id: OpaqueRecordId,
        jid: u32,
    },
    /// Replace one existing skill list entry (combat art or passive skill) of a unit record.
    SetUnitSkill {
        file_id: FileId,
        record_id: OpaqueRecordId,
        list_idx: usize,
        entry_idx: usize,
        skill_id: u32,
    },
    /// Append a combat art or passive skill to a unit record's list.
    AddUnitSkill {
        file_id: FileId,
        record_id: OpaqueRecordId,
        list_idx: usize,
        skill_id: u32,
    },
    /// Remove one entry from a unit record's skill list.
    RemoveUnitSkill {
        file_id: FileId,
        record_id: OpaqueRecordId,
        list_idx: usize,
        entry_idx: usize,
    },
    /// Append a carried item to a unit record.
    AddUnitItem {
        file_id: FileId,
        record_id: OpaqueRecordId,
        item_id: u32,
    },
    /// Remove one carried item from a unit record.
    RemoveUnitItem {
        file_id: FileId,
        record_id: OpaqueRecordId,
        entry_idx: usize,
    },
    /// Replace one carried item of a unit record.
    ReplaceUnitItem {
        file_id: FileId,
        record_id: OpaqueRecordId,
        entry_idx: usize,
        item_id: u32,
    },
    SetUnitHp {
        file_id: FileId,
        record_id: OpaqueRecordId,
        current_hp: u8,
    },
    SetConvoySlotQuantities {
        file_id: FileId,
        quantities: BTreeMap<usize, u16>,
    },
    ReplaceConvoySlot {
        file_id: FileId,
        slot_idx: usize,
        item_id: u32,
        qty: u16,
    },
    /// Atomically replace or clear multiple convoy slots in one transaction.
    ReplaceConvoySlots {
        file_id: FileId,
        updates: BTreeMap<usize, (u32, u16)>,
    },
    SetFlag {
        file_id: FileId,
        flag_hash: u32,
        value: i32,
        /// Specific map/entry occurrence for a duplicate hash; `None` targets the first.
        occurrence: Option<(usize, usize)>,
    },
    SetSupportPairPoints {
        file_id: FileId,
        pair_hash: u32,
        points: u32,
        known_hashes: HashSet<u32>,
    },
    SetSupportPairPointsBatch {
        file_id: FileId,
        points: BTreeMap<u32, u32>,
        known_hashes: HashSet<u32>,
    },
    CreateUnit {
        file_id: FileId,
        template_idx: usize,
        pid: u32,
        class_jid: u32,
    },
    DeleteUnit {
        file_id: FileId,
        record_id: OpaqueRecordId,
    },
}

impl EditIntent {
    pub fn file_id(&self) -> FileId {
        match self {
            EditIntent::SetGold { file_id, .. } => *file_id,
            EditIntent::SetRenown { file_id, .. } => *file_id,
            EditIntent::SetKarma { file_id, .. } => *file_id,
            EditIntent::SetGameSettings { file_id, .. } => *file_id,
            EditIntent::SetUnitLevelExp { file_id, .. } => *file_id,
            EditIntent::SetUnitStats { file_id, .. } => *file_id,
            EditIntent::SetUnitMastery { file_id, .. } => *file_id,
            EditIntent::SetUnitClass { file_id, .. } => *file_id,
            EditIntent::SetUnitSkill { file_id, .. } => *file_id,
            EditIntent::AddUnitSkill { file_id, .. } => *file_id,
            EditIntent::RemoveUnitSkill { file_id, .. } => *file_id,
            EditIntent::AddUnitItem { file_id, .. } => *file_id,
            EditIntent::RemoveUnitItem { file_id, .. } => *file_id,
            EditIntent::ReplaceUnitItem { file_id, .. } => *file_id,
            EditIntent::SetUnitHp { file_id, .. } => *file_id,
            EditIntent::SetConvoySlotQuantities { file_id, .. } => *file_id,
            EditIntent::ReplaceConvoySlot { file_id, .. } => *file_id,
            EditIntent::ReplaceConvoySlots { file_id, .. } => *file_id,
            EditIntent::SetFlag { file_id, .. } => *file_id,
            EditIntent::SetSupportPairPoints { file_id, .. } => *file_id,
            EditIntent::SetSupportPairPointsBatch { file_id, .. } => *file_id,
            EditIntent::CreateUnit { file_id, .. } => *file_id,
            EditIntent::DeleteUnit { file_id, .. } => *file_id,
        }
    }

    pub fn field_id(&self) -> FieldId {
        match self {
            EditIntent::SetGold { .. } => FieldId::new("economy.gold"),
            EditIntent::SetRenown { .. } => FieldId::new("economy.renown"),
            EditIntent::SetKarma { .. } => FieldId::new("economy.karma"),
            EditIntent::SetGameSettings { .. } => FieldId::new("economy.settings"),
            EditIntent::SetUnitLevelExp { .. } => FieldId::new("unit.level_exp"),
            EditIntent::SetUnitStats { .. } => FieldId::new("unit.stats"),
            EditIntent::SetUnitMastery { entry_idx, .. } => {
                FieldId::new(format!("unit.mastery.{}", entry_idx))
            }
            EditIntent::SetUnitClass { .. } => FieldId::new("unit.class"),
            EditIntent::SetUnitSkill {
                list_idx,
                entry_idx,
                ..
            } => FieldId::new(format!("unit.skill.{list_idx}.{entry_idx}")),
            EditIntent::AddUnitSkill { list_idx, .. } => {
                FieldId::new(format!("unit.skill_list.{list_idx}"))
            }
            EditIntent::RemoveUnitSkill {
                list_idx,
                entry_idx,
                ..
            } => FieldId::new(format!("unit.skill.{list_idx}.{entry_idx}")),
            EditIntent::AddUnitItem { .. } => FieldId::new("unit.item"),
            EditIntent::RemoveUnitItem { entry_idx, .. } => {
                FieldId::new(format!("unit.item.{entry_idx}"))
            }
            EditIntent::ReplaceUnitItem { entry_idx, .. } => {
                FieldId::new(format!("unit.item.{entry_idx}"))
            }
            EditIntent::SetUnitHp { .. } => FieldId::new("unit.hp"),
            EditIntent::SetConvoySlotQuantities { quantities, .. } => {
                match quantities.keys().next() {
                    Some(slot_idx) if quantities.len() == 1 => {
                        FieldId::new(format!("convoy.slot.{}.qty", slot_idx))
                    }
                    _ => FieldId::new("convoy.slot_quantities"),
                }
            }
            EditIntent::ReplaceConvoySlot { slot_idx, .. } => {
                FieldId::new(format!("convoy.slot.{}.item", slot_idx))
            }
            EditIntent::ReplaceConvoySlots { updates, .. } => match updates.keys().next() {
                Some(slot_idx) if updates.len() == 1 => {
                    FieldId::new(format!("convoy.slot.{}.item", slot_idx))
                }
                _ => FieldId::new("convoy.slots"),
            },
            EditIntent::SetFlag {
                flag_hash,
                occurrence,
                ..
            } => match occurrence {
                Some((map_index, entry_index)) => {
                    FieldId::new(format!("flags.0x{flag_hash:08X}@{map_index}:{entry_index}"))
                }
                None => FieldId::new(format!("flags.0x{flag_hash:08X}")),
            },
            EditIntent::SetSupportPairPoints { pair_hash, .. } => {
                FieldId::new(format!("support.0x{:08X}", pair_hash))
            }
            EditIntent::SetSupportPairPointsBatch { points, .. } => match points.keys().next() {
                Some(pair_hash) if points.len() == 1 => {
                    FieldId::new(format!("support.0x{:08X}", pair_hash))
                }
                _ => FieldId::new("support.pairs"),
            },
            EditIntent::CreateUnit { .. } => FieldId::new("unit.create"),
            EditIntent::DeleteUnit { .. } => FieldId::new("unit.delete"),
        }
    }

    pub fn record_id(&self) -> Option<OpaqueRecordId> {
        match self {
            EditIntent::SetUnitLevelExp { record_id, .. } => Some(*record_id),
            EditIntent::SetUnitStats { record_id, .. } => Some(*record_id),
            EditIntent::SetUnitMastery { record_id, .. } => Some(*record_id),
            EditIntent::SetUnitClass { record_id, .. } => Some(*record_id),
            EditIntent::SetUnitHp { record_id, .. } => Some(*record_id),
            EditIntent::AddUnitSkill { record_id, .. } => Some(*record_id),
            EditIntent::RemoveUnitSkill { record_id, .. } => Some(*record_id),
            EditIntent::AddUnitItem { record_id, .. } => Some(*record_id),
            EditIntent::RemoveUnitItem { record_id, .. } => Some(*record_id),
            EditIntent::ReplaceUnitItem { record_id, .. } => Some(*record_id),
            EditIntent::DeleteUnit { record_id, .. } => Some(*record_id),
            _ => None,
        }
    }

    /// Execute this intent against candidate domain data and record index without committing to a document.
    pub(super) fn execute_candidate(
        &self,
        candidate_save: &mut SaveFile,
        candidate_index: &mut RecordIndex,
    ) -> Result<Option<StructureChangeInfo>> {
        let mut structure_change = None;

        match self {
            EditIntent::SetGold { gold, .. } => {
                let econ = economy(candidate_save)?;
                if econ.gold != *gold {
                    candidate_save.set_gold(*gold)?;
                }
            }
            EditIntent::SetRenown { renown, .. } => {
                let mut econ = economy(candidate_save)?;
                if econ.renown != *renown {
                    econ.write_renown_in_place(
                        &mut candidate_save.container_mut().payload,
                        *renown,
                    );
                }
            }
            EditIntent::SetKarma { karma, .. } => {
                let mut econ = economy(candidate_save)?;
                if econ.karma_shards != *karma {
                    econ.write_karma_in_place(&mut candidate_save.container_mut().payload, *karma);
                }
            }
            EditIntent::SetGameSettings { settings, .. } => {
                let current_settings = candidate_save.settings();
                if current_settings.as_ref() != Some(settings) {
                    candidate_save.set_settings(*settings)?;
                }
            }
            EditIntent::SetUnitLevelExp {
                record_id,
                level,
                exp,
                ..
            } => {
                let idx = record_index(candidate_index, *record_id)?;
                let unit = candidate_save.unit_at(idx)?;
                if unit.level != *level || unit.exp != *exp {
                    unit.write_level_exp_in_place(
                        &mut candidate_save.container_mut().payload,
                        *level,
                        *exp,
                    );
                }
            }
            EditIntent::SetUnitStats {
                record_id, stats, ..
            } => {
                let idx = record_index(candidate_index, *record_id)?;
                let unit = candidate_save.unit_at(idx)?;
                if unit.stats != *stats {
                    unit.write_stats_in_place(&mut candidate_save.container_mut().payload, *stats);
                }
            }
            EditIntent::SetUnitMastery {
                record_id,
                entry_idx,
                exp,
                ..
            } => {
                let idx = record_index(candidate_index, *record_id)?;
                let unit = candidate_save.unit_at(idx)?;
                let mastery = unit.masteries.get(*entry_idx).ok_or_else(|| {
                    SaveError::Corrupted(format!(
                        "Mastery index {} exceeds unit mastery count {}",
                        entry_idx,
                        unit.masteries.len()
                    ))
                })?;
                if mastery.exp != *exp {
                    unit.write_mastery_exp_in_place(
                        &mut candidate_save.container_mut().payload,
                        *entry_idx,
                        *exp,
                    );
                }
            }
            EditIntent::SetUnitSkill {
                record_id,
                list_idx,
                entry_idx,
                skill_id,
                ..
            } => {
                let idx = record_index(candidate_index, *record_id)?;
                let unit = candidate_save.unit_at(idx)?;
                let current = unit
                    .skill_lists
                    .get(*list_idx)
                    .and_then(|list| list.get(*entry_idx))
                    .copied();
                match current {
                    Some(existing) if existing == *skill_id => {}
                    Some(_) => {
                        unit.write_skill_in_place(
                            &mut candidate_save.container_mut().payload,
                            *list_idx,
                            *entry_idx,
                            *skill_id,
                        )?;
                    }
                    None => {
                        return Err(SaveError::Corrupted(format!(
                            "skill entry {entry_idx} of list {list_idx} does not exist on the target record"
                        )));
                    }
                }
            }
            EditIntent::AddUnitSkill {
                record_id,
                list_idx,
                skill_id,
                ..
            } => {
                let idx = record_index(candidate_index, *record_id)?;
                let current = candidate_save
                    .unit_at(idx)?
                    .skill_lists
                    .get(*list_idx)
                    .cloned()
                    .ok_or_else(|| {
                        SaveError::Corrupted(format!(
                            "skill list {list_idx} does not exist on the target record"
                        ))
                    })?;
                if !current.contains(skill_id) {
                    let mut entries = current;
                    entries.push(*skill_id);
                    candidate_save.write_skill_list(idx, *list_idx, &entries)?;
                }
            }
            EditIntent::RemoveUnitSkill {
                record_id,
                list_idx,
                entry_idx,
                ..
            } => {
                let idx = record_index(candidate_index, *record_id)?;
                let current = candidate_save
                    .unit_at(idx)?
                    .skill_lists
                    .get(*list_idx)
                    .cloned()
                    .ok_or_else(|| {
                        SaveError::Corrupted(format!(
                            "skill list {list_idx} does not exist on the target record"
                        ))
                    })?;
                if *entry_idx >= current.len() {
                    return Err(SaveError::Corrupted(format!(
                        "skill entry {entry_idx} of list {list_idx} does not exist on the target record"
                    )));
                }
                let mut entries = current;
                entries.remove(*entry_idx);
                candidate_save.write_skill_list(idx, *list_idx, &entries)?;
            }
            EditIntent::AddUnitItem {
                record_id, item_id, ..
            } => {
                let idx = record_index(candidate_index, *record_id)?;
                let mut items = candidate_save.unit_at(idx)?.items;
                if items.len() >= 6 {
                    return Err(SaveError::Corrupted(
                        "the carried-items section already holds six entries".to_string(),
                    ));
                }
                if !items.iter().any(|item| item.id == *item_id) {
                    items.push(fefw_core::domain::unit::CarriedItem::normal(*item_id));
                    candidate_save.write_carried_items(idx, &items)?;
                }
            }
            EditIntent::ReplaceUnitItem {
                record_id,
                entry_idx,
                item_id,
                ..
            } => {
                let idx = record_index(candidate_index, *record_id)?;
                let mut items = candidate_save.unit_at(idx)?.items;
                let Some(slot) = items.get_mut(*entry_idx) else {
                    return Err(SaveError::Corrupted(format!(
                        "carried item {entry_idx} does not exist on the target record"
                    )));
                };
                if slot.id != *item_id {
                    *slot = fefw_core::domain::unit::CarriedItem::normal(*item_id);
                    candidate_save.write_carried_items(idx, &items)?;
                }
            }
            EditIntent::RemoveUnitItem {
                record_id,
                entry_idx,
                ..
            } => {
                let idx = record_index(candidate_index, *record_id)?;
                let mut items = candidate_save.unit_at(idx)?.items;
                if *entry_idx >= items.len() {
                    return Err(SaveError::Corrupted(format!(
                        "carried item {entry_idx} does not exist on the target record"
                    )));
                }
                items.remove(*entry_idx);
                candidate_save.write_carried_items(idx, &items)?;
            }
            EditIntent::SetUnitClass { record_id, jid, .. } => {
                let idx = record_index(candidate_index, *record_id)?;
                let unit = candidate_save.unit_at(idx)?;
                if unit.active_class != *jid {
                    unit.write_active_class_in_place(
                        &mut candidate_save.container_mut().payload,
                        *jid,
                    );
                }
            }
            EditIntent::SetUnitHp {
                record_id,
                current_hp,
                ..
            } => {
                let idx = record_index(candidate_index, *record_id)?;
                let unit = candidate_save.unit_at(idx)?;
                if unit.hp != *current_hp {
                    unit.write_current_hp_in_place(
                        &mut candidate_save.container_mut().payload,
                        *current_hp,
                    );
                }
            }
            EditIntent::SetConvoySlotQuantities { quantities, .. } => {
                let convoy = convoy(candidate_save)?;
                let mut slots = convoy.slots;
                let slot_count = slots.len();
                let mut changed = false;
                for (&slot_idx, &qty) in quantities {
                    if !(1..=99).contains(&qty) {
                        return Err(SaveError::Corrupted(format!(
                            "Convoy slot {} quantity {} is outside one through 99",
                            slot_idx, qty
                        )));
                    }
                    let slot = slots.get_mut(slot_idx).ok_or_else(|| {
                        SaveError::Corrupted(format!(
                            "Slot index {} exceeds convoy length {}",
                            slot_idx, slot_count
                        ))
                    })?;
                    if slot.is_empty() {
                        return Err(SaveError::Corrupted(format!(
                            "Convoy slot {} is empty",
                            slot_idx
                        )));
                    }
                    if slot.qty != qty {
                        slot.qty = qty;
                        changed = true;
                    }
                }
                if changed {
                    candidate_save.replace_convoy(&slots)?;
                }
            }
            EditIntent::ReplaceConvoySlot {
                slot_idx,
                item_id,
                qty,
                ..
            } => {
                let mut slots = convoy(candidate_save)?.slots;
                if replace_convoy_slot(&mut slots, *slot_idx, *item_id, *qty)? {
                    candidate_save.replace_convoy(&slots)?;
                }
            }
            EditIntent::ReplaceConvoySlots { updates, .. } => {
                let mut slots = convoy(candidate_save)?.slots;
                let mut changed = false;
                for (&slot_idx, &(item_id, qty)) in updates {
                    changed |= replace_convoy_slot(&mut slots, slot_idx, item_id, qty)?;
                }
                if changed {
                    candidate_save.replace_convoy(&slots)?;
                }
            }
            EditIntent::SetFlag {
                flag_hash,
                value,
                occurrence,
                ..
            } => match occurrence {
                Some((map_index, entry_index)) => {
                    if candidate_save.flag_value_at(*map_index, *entry_index) != Some(*value) {
                        candidate_save.set_flag_at(*map_index, *entry_index, *flag_hash, *value)?;
                    }
                }
                None => {
                    if candidate_save.get_flag_value(*flag_hash) != Some(*value) {
                        candidate_save.set_flag(*flag_hash, *value)?;
                    }
                }
            },
            EditIntent::SetSupportPairPoints {
                pair_hash,
                points,
                known_hashes,
                ..
            } => {
                let mut matrix = support_matrix(candidate_save, known_hashes)?;
                if !matrix
                    .entries
                    .get(pair_hash)
                    .is_some_and(|entry| entry.points == *points)
                {
                    write_support_points(candidate_save, &mut matrix, *pair_hash, *points)?;
                }
            }
            EditIntent::SetSupportPairPointsBatch {
                points,
                known_hashes,
                ..
            } => {
                let mut matrix = support_matrix(candidate_save, known_hashes)?;
                for (&pair_hash, &new_points) in points {
                    let current_points = matrix.entries.get(&pair_hash).map(|entry| entry.points);
                    let Some(current_points) = current_points else {
                        return Err(SaveError::Corrupted(format!(
                            "Support pair 0x{pair_hash:08X} is not present in the save"
                        )));
                    };
                    if current_points != new_points {
                        write_support_points(candidate_save, &mut matrix, pair_hash, new_points)?;
                    }
                }
            }
            EditIntent::CreateUnit {
                template_idx,
                pid,
                class_jid,
                ..
            } => {
                candidate_save.new_unit(*template_idx, *pid, *class_jid)?;
                let new_idx = candidate_save.units()?.len().saturating_sub(1);
                let new_rec_id = candidate_index.allocate_id();
                candidate_index.on_unit_added(new_idx, new_rec_id);
                structure_change = Some(StructureChangeInfo {
                    added_record_id: Some(new_rec_id),
                    removed_record_id: None,
                });
            }
            EditIntent::DeleteUnit { record_id, .. } => {
                let idx = record_index(candidate_index, *record_id)?;
                candidate_save.remove_unit(idx)?;
                let removed_id = candidate_index.on_unit_removed(idx);
                structure_change = Some(StructureChangeInfo {
                    added_record_id: None,
                    removed_record_id: removed_id,
                });
            }
        }

        Ok(structure_change)
    }

    /// Apply this intent to a document buffer atomically.
    pub(crate) fn apply(&self, doc: &mut DocumentBuffer) -> Result<EditResult> {
        if !doc.is_domain_editable() {
            return Err(SaveError::Corrupted(format!(
                "Document {} is not domain editable",
                doc.entry.display_path
            )));
        }

        // We clone candidate save to guarantee atomic application (no half-applied changes on failure)
        let mut candidate_save = doc.save_for_edit()?.clone();
        let mut candidate_index = doc.record_index.clone();
        let structure_change = self.execute_candidate(&mut candidate_save, &mut candidate_index)?;

        // Domain writers can clamp values or perform a no-op; compare the resulting content.
        if candidate_save.container().payload == doc.save_for_edit()?.container().payload
            && candidate_save.container().raw == doc.save_for_edit()?.container().raw
        {
            return Ok(EditResult::NoChange {
                file_id: self.file_id(),
            });
        }
        if let EditIntent::SetSupportPairPoints { known_hashes, .. }
        | EditIntent::SetSupportPairPointsBatch { known_hashes, .. } = self
        {
            doc.known_support_hashes.extend(known_hashes);
        }
        // Commit candidate to doc
        doc.parsed_working = Some(candidate_save);
        doc.record_index = candidate_index;
        doc.reconcile_unchanged_records();
        doc.revision = doc.revision.next();

        Ok(EditResult::Applied {
            file_id: self.file_id(),
            new_revision: doc.revision,
            structure_change,
        })
    }
}
