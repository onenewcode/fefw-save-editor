//! Guarded editor intents: submission and inventory dispatch.

use super::editor_actions::make_capability;
use crate::application::workspace::{
    CapabilityAccess, CapabilityReason, DocumentRevision, EditorAction, EditorError, EditorIntent,
    EditorTarget, FieldTarget, FileId, FlagEditorTarget, InventoryContainer, InventoryLocation,
    NumericEdit, TypedInventoryTarget, WorkspaceActionError, WorkspaceApplication,
};
use crate::application::workspace::{EditIntent, EditResult};
use fefw_core::domain::convoy_topology::{EditAction, Stackability};
use fefw_core::domain::support_matrix::MAX_SUPPORT_POINTS;
use fefw_core::error::SaveError;

/// Result of a future admitted editor intent.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum EditorOutcome {
    Committed {
        file_id: FileId,
        document_revision: DocumentRevision,
        session_revision: u64,
    },
    NoChange {
        file_id: FileId,
    },
}

impl WorkspaceApplication {
    /// Validates and submits a fully bound editor intent atomically.
    ///
    /// # Errors
    ///
    /// Returns a structured stale-binding, expected-value, missing-target,
    /// capability, or domain error. Rejection never mutates the application.
    pub fn submit_intent(
        &mut self,
        intent: EditorIntent,
    ) -> Result<EditorOutcome, WorkspaceActionError> {
        self.validate_intent(&intent)?;
        let capability = self.capability_for(&intent);
        if !capability.allows_write() {
            return Err(WorkspaceActionError::Editor(
                EditorError::CapabilityDenied {
                    action: intent.action_kind(),
                    capability,
                },
            ));
        }

        let binding = intent.binding();
        let file_id = binding.file_id();
        match (intent.target(), intent.action()) {
            (EditorTarget::Numeric(target), EditorAction::Numeric { value }) => {
                if *value == target.expected_value() {
                    return Ok(EditorOutcome::NoChange { file_id });
                }
                let field_target = FieldTarget {
                    workspace_id: binding.workspace_id(),
                    session_id: binding.session_id(),
                    folder_generation: binding.folder_generation(),
                    file_id,
                    document_generation: binding.document_generation(),
                    record_id: target.record_id(),
                    field: target.field(),
                };
                let prepared = self
                    .prepare_numeric_edits(&[NumericEdit {
                        target: field_target,
                        expected_value: target.expected_value(),
                        value: *value,
                    }])
                    .map_err(EditorError::from)?;
                let outcome = self
                    .publish_numeric_edits(prepared)
                    .map_err(EditorError::from)?;
                if outcome.changed_files.is_empty() {
                    return Ok(EditorOutcome::NoChange { file_id });
                }
                let updated = self
                    .document_binding(file_id)
                    .map_err(|reason| EditorError::ResolveBinding { reason })?;
                Ok(EditorOutcome::Committed {
                    file_id,
                    document_revision: updated.document_revision(),
                    session_revision: self.session_revision(),
                })
            }
            (EditorTarget::Flag(target), EditorAction::Flag { value }) => {
                if *value == target.expected_value() {
                    return Ok(EditorOutcome::NoChange { file_id });
                }
                let occurrence = self.resolve_flag_occurrence(target)?;
                self.execute_session_intent(
                    EditIntent::SetFlag {
                        file_id,
                        flag_hash: target.flag_hash(),
                        value: value.value,
                        occurrence,
                    },
                    file_id,
                )
            }
            (EditorTarget::Support(target), EditorAction::SupportPoints { points }) => {
                if *points == target.expected_points() {
                    return Ok(EditorOutcome::NoChange { file_id });
                }
                if *points > MAX_SUPPORT_POINTS {
                    return Err(WorkspaceActionError::Editor(EditorError::Domain {
                        file_id,
                        source: SaveError::Corrupted(format!(
                            "support points {points} exceeds {MAX_SUPPORT_POINTS}"
                        )),
                    }));
                }
                let known_hashes = self
                    .document(file_id)
                    .ok_or(WorkspaceActionError::MissingFile { file_id })?
                    .known_support_hashes
                    .clone();
                self.execute_session_intent(
                    EditIntent::SetSupportPairPoints {
                        file_id,
                        pair_hash: target.pair_hash(),
                        points: *points,
                        known_hashes,
                    },
                    file_id,
                )
            }
            (EditorTarget::Inventory(target), action) => {
                self.submit_inventory_intent(target, action)
            }
            _ => Err(WorkspaceActionError::Editor(
                EditorError::ActionTargetMismatch {
                    action: intent.action_kind(),
                },
            )),
        }
    }

    fn execute_session_intent(
        &mut self,
        intent: EditIntent,
        file_id: FileId,
    ) -> Result<EditorOutcome, WorkspaceActionError> {
        match self.apply_intent(intent).map_err(|error| match error {
            crate::application::workspace::BoundEditError::Resolve(reason) => {
                WorkspaceActionError::Editor(EditorError::ResolveBinding { reason })
            }
            crate::application::workspace::BoundEditError::Binding { binding, reason } => {
                WorkspaceActionError::Editor(EditorError::StaleBinding { binding, reason })
            }
            crate::application::workspace::BoundEditError::Edit(source) => {
                WorkspaceActionError::Editor(EditorError::Domain { file_id, source })
            }
        })? {
            EditResult::Applied {
                file_id,
                new_revision,
                ..
            } => Ok(EditorOutcome::Committed {
                file_id,
                document_revision: new_revision,
                session_revision: self.session_revision(),
            }),
            EditResult::NoChange { file_id } => Ok(EditorOutcome::NoChange { file_id }),
        }
    }

    fn resolve_flag_occurrence(
        &self,
        target: &FlagEditorTarget,
    ) -> Result<Option<(usize, usize)>, WorkspaceActionError> {
        let file_id = target.binding().file_id();
        let doc = self
            .document(file_id)
            .ok_or(WorkspaceActionError::MissingFile { file_id })?;
        let save = doc
            .save_for_edit()
            .map_err(|source| EditorError::Domain { file_id, source })?;
        let found = save
            .flags()
            .maps
            .iter()
            .find(|map| u32::try_from(map.map_index).ok() == Some(target.map_index()))
            .and_then(|map| {
                map.flags
                    .iter()
                    .enumerate()
                    .filter(|(_, flag)| flag.hash == target.flag_hash())
                    .nth(usize::try_from(target.occurrence()).ok()?)
                    .map(|(entry_idx, _)| (map.map_index, entry_idx))
            });
        Ok(found)
    }

    fn submit_inventory_intent(
        &mut self,
        target: &TypedInventoryTarget,
        action: &EditorAction,
    ) -> Result<EditorOutcome, WorkspaceActionError> {
        let file_id = target.binding().file_id();
        match (target.container(), target.location(), action) {
            (
                InventoryContainer::UnitCarried,
                InventoryLocation::AppendCarriedEntry { record_id },
                EditorAction::AddInventoryItem { item_id, quantity },
            ) => {
                if *item_id == 0 || *quantity != 1 {
                    return Err(WorkspaceActionError::Editor(EditorError::Domain {
                        file_id,
                        source: SaveError::Corrupted(format!(
                            "carried item append requires valid item_id and quantity 1 (got 0x{item_id:08X} x{quantity})"
                        )),
                    }));
                }
                self.execute_session_intent(
                    EditIntent::AddUnitItem {
                        file_id,
                        record_id: *record_id,
                        item_id: *item_id,
                    },
                    file_id,
                )
            }
            (
                InventoryContainer::UnitCarried,
                InventoryLocation::ExistingCarriedEntry {
                    record_id,
                    entry_index,
                },
                EditorAction::ReplaceInventoryItem { item_id, quantity },
            ) => {
                if *item_id == 0 || *quantity != 1 {
                    return Err(WorkspaceActionError::Editor(EditorError::Domain {
                        file_id,
                        source: SaveError::Corrupted(format!(
                            "carried item replace requires valid item_id and quantity 1 (got 0x{item_id:08X} x{quantity})"
                        )),
                    }));
                }
                let entry_idx = usize::try_from(*entry_index).map_err(|_| {
                    WorkspaceActionError::MissingRecord {
                        file_id,
                        record_id: *record_id,
                    }
                })?;
                self.execute_session_intent(
                    EditIntent::ReplaceUnitItem {
                        file_id,
                        record_id: *record_id,
                        entry_idx,
                        item_id: *item_id,
                    },
                    file_id,
                )
            }
            (
                InventoryContainer::UnitCarried,
                InventoryLocation::ExistingCarriedEntry {
                    record_id,
                    entry_index,
                },
                EditorAction::RemoveInventoryItem,
            ) => {
                let entry_idx = usize::try_from(*entry_index).map_err(|_| {
                    WorkspaceActionError::MissingRecord {
                        file_id,
                        record_id: *record_id,
                    }
                })?;
                self.execute_session_intent(
                    EditIntent::RemoveUnitItem {
                        file_id,
                        record_id: *record_id,
                        entry_idx,
                    },
                    file_id,
                )
            }
            (
                InventoryContainer::ConvoyRegular
                | InventoryContainer::ConvoyFixedStack { .. }
                | InventoryContainer::Unknown,
                InventoryLocation::AddToConvoySlot { destination },
                EditorAction::AddInventoryItem { item_id, quantity },
            ) => {
                let topology = self.topology.clone().ok_or(WorkspaceActionError::Editor(
                    EditorError::CapabilityDenied {
                        action: action.kind(),
                        capability: make_capability(
                            EditAction::Add,
                            CapabilityAccess::ReadOnly,
                            CapabilityReason::LayoutUnknown,
                        ),
                    },
                ))?;
                let slot_idx = usize::try_from(destination.index()).map_err(|_| {
                    WorkspaceActionError::MissingSlot {
                        slot: destination.clone(),
                    }
                })?;
                let regular_slots = usize::from(topology.regular_slots());
                let doc = self
                    .document(file_id)
                    .ok_or(WorkspaceActionError::MissingFile { file_id })?;
                let save = doc
                    .save_for_edit()
                    .map_err(|source| EditorError::Domain { file_id, source })?;
                let convoy = save
                    .convoy()
                    .map_err(|source| EditorError::Domain { file_id, source })?
                    .ok_or(WorkspaceActionError::MissingScope {
                        file_id,
                        scope: target.scope().clone(),
                    })?;
                let slot = convoy
                    .slots
                    .get(slot_idx)
                    .ok_or(WorkspaceActionError::MissingSlot {
                        slot: destination.clone(),
                    })?;
                if *item_id == 0 || *quantity == 0 {
                    return Err(WorkspaceActionError::Editor(EditorError::Domain {
                        file_id,
                        source: SaveError::Corrupted(
                            "convoy add requires non-zero item_id and quantity".to_owned(),
                        ),
                    }));
                }
                if !slot.is_empty() {
                    return Err(WorkspaceActionError::Editor(EditorError::Domain {
                        file_id,
                        source: SaveError::Corrupted(format!(
                            "convoy slot {slot_idx} is already occupied"
                        )),
                    }));
                }
                if slot_idx < regular_slots {
                    if *quantity != 1 {
                        return Err(WorkspaceActionError::Editor(EditorError::Domain {
                            file_id,
                            source: SaveError::Corrupted(format!(
                                "regular convoy slot {slot_idx} requires quantity 1, got {quantity}"
                            )),
                        }));
                    }
                    if topology.stackability(*item_id) != Stackability::Regular {
                        return Err(WorkspaceActionError::Editor(EditorError::Domain {
                            file_id,
                            source: SaveError::Corrupted(format!(
                                "item 0x{item_id:08X} is not a regular convoy item"
                            )),
                        }));
                    }
                } else {
                    match topology.stackability(*item_id) {
                        Stackability::Stack { home, capacity }
                            if usize::from(home.slot()) == slot_idx =>
                        {
                            if !(1..=capacity).contains(quantity) {
                                return Err(WorkspaceActionError::Editor(EditorError::Domain {
                                    file_id,
                                    source: SaveError::Corrupted(format!(
                                        "stack quantity {quantity} exceeds capacity {capacity}"
                                    )),
                                }));
                            }
                            if convoy.slots.iter().enumerate().any(|(idx, s)| {
                                idx != slot_idx && s.item.as_ref().is_some_and(|i| i.id == *item_id)
                            }) {
                                return Err(WorkspaceActionError::Editor(EditorError::Domain {
                                    file_id,
                                    source: SaveError::Corrupted(format!(
                                        "stack item 0x{item_id:08X} exists at another slot"
                                    )),
                                }));
                            }
                        }
                        _ => {
                            return Err(WorkspaceActionError::Editor(EditorError::Domain {
                                file_id,
                                source: SaveError::Corrupted(format!(
                                    "item 0x{item_id:08X} cannot be placed at stack slot {slot_idx}"
                                )),
                            }));
                        }
                    }
                }
                self.execute_session_intent(
                    EditIntent::ReplaceConvoySlot {
                        file_id,
                        slot_idx,
                        item_id: *item_id,
                        qty: *quantity,
                    },
                    file_id,
                )
            }
            (
                InventoryContainer::ConvoyRegular
                | InventoryContainer::ConvoyFixedStack { .. }
                | InventoryContainer::Unknown,
                InventoryLocation::ExistingConvoySlot { slot: slot_key, .. },
                EditorAction::ReplaceInventoryItem { item_id, quantity },
            ) => {
                let topology = self.topology.clone().ok_or(WorkspaceActionError::Editor(
                    EditorError::CapabilityDenied {
                        action: action.kind(),
                        capability: make_capability(
                            EditAction::Replace,
                            CapabilityAccess::ReadOnly,
                            CapabilityReason::LayoutUnknown,
                        ),
                    },
                ))?;
                let slot_idx = usize::try_from(slot_key.index()).map_err(|_| {
                    WorkspaceActionError::MissingSlot {
                        slot: slot_key.clone(),
                    }
                })?;
                let regular_slots = usize::from(topology.regular_slots());
                let doc = self
                    .document(file_id)
                    .ok_or(WorkspaceActionError::MissingFile { file_id })?;
                let save = doc
                    .save_for_edit()
                    .map_err(|source| EditorError::Domain { file_id, source })?;
                let convoy = save
                    .convoy()
                    .map_err(|source| EditorError::Domain { file_id, source })?
                    .ok_or(WorkspaceActionError::MissingScope {
                        file_id,
                        scope: target.scope().clone(),
                    })?;
                let current_slot =
                    convoy
                        .slots
                        .get(slot_idx)
                        .ok_or(WorkspaceActionError::MissingSlot {
                            slot: slot_key.clone(),
                        })?;
                let existing_item = current_slot.item.as_ref().ok_or_else(|| {
                    WorkspaceActionError::Editor(EditorError::Domain {
                        file_id,
                        source: SaveError::Corrupted(format!("convoy slot {slot_idx} is empty")),
                    })
                })?;
                if *item_id == 0 || *quantity == 0 {
                    return Err(WorkspaceActionError::Editor(EditorError::Domain {
                        file_id,
                        source: SaveError::Corrupted(
                            "convoy replace requires non-zero item_id and quantity".to_owned(),
                        ),
                    }));
                }
                if slot_idx < regular_slots {
                    if *quantity != 1 || topology.stackability(*item_id) != Stackability::Regular {
                        return Err(WorkspaceActionError::Editor(EditorError::Domain {
                            file_id,
                            source: SaveError::Corrupted(format!(
                                "regular convoy slot {slot_idx} requires a regular item with quantity 1"
                            )),
                        }));
                    }
                } else {
                    match topology.stackability(*item_id) {
                        Stackability::Stack { home, capacity }
                            if usize::from(home.slot()) == slot_idx =>
                        {
                            if existing_item.id != *item_id {
                                return Err(WorkspaceActionError::Editor(EditorError::Domain {
                                    file_id,
                                    source: SaveError::Corrupted(format!(
                                        "fixed stack slot {slot_idx} cannot change item identity from 0x{:08X} to 0x{item_id:08X}",
                                        existing_item.id
                                    )),
                                }));
                            }
                            if !(1..=capacity).contains(quantity) {
                                return Err(WorkspaceActionError::Editor(EditorError::Domain {
                                    file_id,
                                    source: SaveError::Corrupted(format!(
                                        "stack quantity {quantity} exceeds capacity {capacity}"
                                    )),
                                }));
                            }
                        }
                        _ => {
                            return Err(WorkspaceActionError::Editor(EditorError::Domain {
                                file_id,
                                source: SaveError::Corrupted(format!(
                                    "item 0x{item_id:08X} is not assigned to stack slot {slot_idx}"
                                )),
                            }));
                        }
                    }
                }
                self.execute_session_intent(
                    EditIntent::ReplaceConvoySlot {
                        file_id,
                        slot_idx,
                        item_id: *item_id,
                        qty: *quantity,
                    },
                    file_id,
                )
            }
            (
                InventoryContainer::ConvoyRegular
                | InventoryContainer::ConvoyFixedStack { .. }
                | InventoryContainer::Unknown,
                InventoryLocation::ExistingConvoySlot { slot, .. },
                EditorAction::RemoveInventoryItem,
            ) => {
                let slot_idx = usize::try_from(slot.index())
                    .map_err(|_| WorkspaceActionError::MissingSlot { slot: slot.clone() })?;
                self.execute_session_intent(
                    EditIntent::ReplaceConvoySlot {
                        file_id,
                        slot_idx,
                        item_id: 0,
                        qty: 0,
                    },
                    file_id,
                )
            }
            _ => Err(WorkspaceActionError::Editor(
                EditorError::ActionTargetMismatch {
                    action: action.kind(),
                },
            )),
        }
    }
}
