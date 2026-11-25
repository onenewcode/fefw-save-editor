//! Revision- and fingerprint-bound convoy plan previews.
//!
//! This module builds a UI-owned preview over the typed inventory targets, validates a
//! complete all-or-nothing request, and converts it into one atomic
//! `EditIntent::ReplaceConvoySlots`. Execution still needs every slot to pass the format-safety
//! rules (initialized 1329-slot layout, no `0x61` extra state on a replaced regular slot, no
//! anomalous quantity), so an invalid plan never reaches the writer.

use thiserror::Error;

use crate::application::workspace::DocumentRevision;
use crate::application::workspace::editor_actions::{
    CollectionFingerprint, EditorIntent, InventoryContainer, InventoryLocation, SlotKey,
};
use crate::application::workspace::identity::{DocumentGeneration, FileId};
use crate::application::workspace::read_model::{ConvoyView, FileSnapshot, InventorySlotView};
use fefw_core::domain::convoy_topology::{
    CatalogFingerprint, ConvoyLayoutState, ScopeId, StackHome, Stackability,
    StackabilityUnknownReason,
};

use super::convoy_rows::empty_regular_indexes;

/// Frozen identity of one convoy plan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConvoyPlanBinding {
    pub file_id: FileId,
    pub document_generation: DocumentGeneration,
    pub document_revision: DocumentRevision,
    pub collection_revision: DocumentRevision,
    pub collection_fingerprint: CollectionFingerprint,
    pub topology_fingerprint: CatalogFingerprint,
    pub catalog_fingerprint: CatalogFingerprint,
    pub scope: ScopeId,
}

impl ConvoyPlanBinding {
    #[must_use]
    pub fn from_view(file: &FileSnapshot, convoy: &ConvoyView) -> Self {
        let (topology_fingerprint, catalog_fingerprint) = convoy.topology.as_ref().map_or(
            (CatalogFingerprint::UNKNOWN, CatalogFingerprint::UNKNOWN),
            |topology| {
                (
                    topology.rule_fingerprint(),
                    topology.profile().catalog_fingerprint,
                )
            },
        );
        Self {
            file_id: file.file_id,
            document_generation: file.document_generation,
            document_revision: file.document_revision,
            collection_revision: convoy.collection_revision,
            collection_fingerprint: convoy.collection_fingerprint,
            topology_fingerprint,
            catalog_fingerprint,
            scope: convoy.scope.clone(),
        }
    }
}

/// One physical slot change inside a plan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlannedSlot {
    pub slot: SlotKey,
    pub before_item: Option<u32>,
    pub before_quantity: u16,
    pub after_item: Option<u32>,
    pub after_quantity: u16,
    pub home: Option<StackHome>,
    pub capacity: Option<u16>,
}

/// What the complete request is trying to do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConvoyPlanKind {
    AddRegular { item_id: u32, copies: u16 },
    ReplaceRegular { slot_index: u32, item_id: u32 },
    AddStack { item_id: u32, amount: u16 },
    SetStack { item_id: u32, quantity: u16 },
    Clear,
}

/// A complete, all-or-nothing preview.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConvoyPlanPreview {
    pub binding: ConvoyPlanBinding,
    pub kind: ConvoyPlanKind,
    pub affected: Vec<PlannedSlot>,
    /// Present only when the existing typed intent surface can express this plan.
    pub intent: Option<EditorIntent>,
}

impl ConvoyPlanPreview {
    /// Rejects an old preview after any related document, collection, topology,
    /// catalog, slot, or stackability change.
    ///
    /// # Errors
    ///
    /// Returns a typed stale, layout, home, capacity, or missing-target reason.
    pub fn validate_for(
        &self,
        file: &FileSnapshot,
        convoy: &ConvoyView,
    ) -> Result<(), PlanRejection> {
        let current = ConvoyPlanBinding::from_view(file, convoy);
        if self.binding.file_id != current.file_id
            || self.binding.document_generation != current.document_generation
            || self.binding.document_revision != current.document_revision
        {
            return Err(PlanRejection::StaleDocument {
                expected_file: self.binding.file_id,
                actual_file: current.file_id,
                expected_generation: self.binding.document_generation,
                actual_generation: current.document_generation,
                expected_revision: self.binding.document_revision,
                actual_revision: current.document_revision,
            });
        }
        if self.binding.scope != current.scope {
            return Err(PlanRejection::StaleScope {
                expected: self.binding.scope.clone(),
                actual: current.scope.clone(),
            });
        }
        if self.binding.collection_revision != current.collection_revision
            || self.binding.collection_fingerprint != current.collection_fingerprint
        {
            return Err(PlanRejection::StaleCollection {
                expected_revision: self.binding.collection_revision,
                actual_revision: current.collection_revision,
                expected_fingerprint: self.binding.collection_fingerprint,
                actual_fingerprint: current.collection_fingerprint,
            });
        }
        if self.binding.topology_fingerprint != current.topology_fingerprint {
            return Err(PlanRejection::StaleTopology {
                expected: self.binding.topology_fingerprint,
                actual: current.topology_fingerprint,
            });
        }
        if self.binding.catalog_fingerprint != current.catalog_fingerprint {
            return Err(PlanRejection::StaleCatalog {
                expected: self.binding.catalog_fingerprint,
                actual: current.catalog_fingerprint,
            });
        }
        ensure_initialized(convoy)?;
        match &self.kind {
            ConvoyPlanKind::AddRegular { item_id, .. }
            | ConvoyPlanKind::ReplaceRegular { item_id, .. } => {
                ensure_regular_item(convoy, *item_id)?
            }
            ConvoyPlanKind::AddStack { item_id, .. } => {
                let (home, capacity) = stack_rule(convoy, *item_id)?;
                let planned = self
                    .affected
                    .first()
                    .ok_or(PlanRejection::InvalidQuantity)?;
                if planned.home != Some(home) {
                    return Err(PlanRejection::HomeChanged {
                        slot: planned.slot.clone(),
                        expected: home,
                    });
                }
                if planned.capacity != Some(capacity) {
                    return Err(PlanRejection::StackOverflow {
                        item_id: *item_id,
                        current: planned.before_quantity,
                        capacity,
                        remaining: capacity.saturating_sub(planned.before_quantity),
                    });
                }
            }
            ConvoyPlanKind::SetStack { item_id, .. } => {
                stack_rule(convoy, *item_id)?;
            }
            ConvoyPlanKind::Clear => {
                if let Some(item_id) = self.affected.first().and_then(|slot| slot.before_item) {
                    ensure_stackability_known(convoy, item_id)?;
                }
                if let Some(planned) = self.affected.first()
                    && matches!(
                        convoy
                            .slots
                            .get(planned.slot.index() as usize)
                            .map(|slot| &slot.container),
                        Some(InventoryContainer::ConvoyRegular)
                    )
                    && planned.before_quantity != 1
                {
                    return Err(PlanRejection::RegularQuantityAnomaly {
                        slot_index: planned.slot.index(),
                        quantity: planned.before_quantity,
                    });
                }
            }
        }
        for planned in &self.affected {
            let current_slot = convoy.slots.get(planned.slot.index() as usize).ok_or(
                PlanRejection::MissingSlot {
                    slot_index: planned.slot.index(),
                },
            )?;
            let current_item = current_slot.item.as_ref().map(|item| item.item_id);
            if current_item != planned.before_item
                || current_slot.quantity != planned.before_quantity
            {
                return Err(PlanRejection::SlotChanged {
                    slot: planned.slot.clone(),
                    expected_item: planned.before_item,
                    actual_item: current_item,
                    expected_quantity: planned.before_quantity,
                    actual_quantity: current_slot.quantity,
                });
            }
            if let Some(home) = planned.home
                && !matches!(
                    current_slot.container,
                    InventoryContainer::ConvoyFixedStack { home: actual, .. } if actual == home
                )
            {
                return Err(PlanRejection::HomeChanged {
                    slot: planned.slot.clone(),
                    expected: home,
                });
            }
        }
        Ok(())
    }

    #[must_use]
    pub fn affected_indexes(&self) -> Vec<u32> {
        self.affected.iter().map(|slot| slot.slot.index()).collect()
    }

    #[must_use]
    pub fn is_single_intent(&self) -> bool {
        self.intent.is_some()
    }
}

/// Failure of a complete plan or a stale preview.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum PlanRejection {
    #[error(
        "plan belongs to {expected_file:?} {expected_generation:?} r{expected_revision:?}, not {actual_file:?} {actual_generation:?} r{actual_revision:?}"
    )]
    StaleDocument {
        expected_file: FileId,
        actual_file: FileId,
        expected_generation: DocumentGeneration,
        actual_generation: DocumentGeneration,
        expected_revision: DocumentRevision,
        actual_revision: DocumentRevision,
    },
    #[error("plan scope {expected:?} no longer matches {actual:?}")]
    StaleScope { expected: ScopeId, actual: ScopeId },
    #[error(
        "convoy collection changed from {expected_revision:?}/{expected_fingerprint} to {actual_revision:?}/{actual_fingerprint}"
    )]
    StaleCollection {
        expected_revision: DocumentRevision,
        actual_revision: DocumentRevision,
        expected_fingerprint: CollectionFingerprint,
        actual_fingerprint: CollectionFingerprint,
    },
    #[error("convoy topology changed from {expected} to {actual}")]
    StaleTopology {
        expected: CatalogFingerprint,
        actual: CatalogFingerprint,
    },
    #[error("catalog rules changed from {expected} to {actual}")]
    StaleCatalog {
        expected: CatalogFingerprint,
        actual: CatalogFingerprint,
    },
    #[error("the convoy is not initialized ({observed_slots} slots observed)")]
    InitializedRequired { observed_slots: u16 },
    #[error(
        "the convoy has {observed_slots} slots; the declared topology expects {expected_slots}. No slot was normalized."
    )]
    LayoutAnomalous {
        observed_slots: u16,
        expected_slots: u16,
    },
    #[error("the convoy topology is unavailable")]
    LayoutUnknown,
    #[error("slot {slot_index} no longer exists")]
    MissingSlot { slot_index: u32 },
    #[error(
        "slot {slot:?} changed from {expected_item:?} qty {expected_quantity} to {actual_item:?} qty {actual_quantity}"
    )]
    SlotChanged {
        slot: SlotKey,
        expected_item: Option<u32>,
        actual_item: Option<u32>,
        expected_quantity: u16,
        actual_quantity: u16,
    },
    #[error("fixed home {expected:?} no longer belongs to slot {slot:?}")]
    HomeChanged { slot: SlotKey, expected: StackHome },
    #[error("requested quantity must be at least one")]
    InvalidQuantity,
    #[error(
        "need {requested} regular slot(s), but only {available} empty regular slot(s) are available; nothing was added"
    )]
    Capacity { requested: u32, available: u32 },
    #[error("item 0x{item_id:08X} has an unknown stackability rule: {reason:?}")]
    UnknownStackability {
        item_id: u32,
        reason: StackabilityUnknownReason,
    },
    #[error("item 0x{item_id:08X} is a fixed-stack item, not a regular instance")]
    RegularItemRequired { item_id: u32 },
    #[error("item 0x{item_id:08X} is regular and has no fixed stack home")]
    StackItemRequired { item_id: u32 },
    #[error("fixed home {home:?} for 0x{item_id:08X} is occupied by 0x{actual_item:08X}")]
    HomeConflict {
        item_id: u32,
        actual_item: u32,
        home: StackHome,
    },
    #[error(
        "0x{item_id:08X} has duplicate fixed leads at slots {first_slot} and {second_slot}; the home is ambiguous"
    )]
    DuplicateHome {
        item_id: u32,
        first_slot: u32,
        second_slot: u32,
    },
    #[error(
        "0x{item_id:08X} currently has {current}; maximum capacity is {capacity}, so at most {remaining} can be added"
    )]
    StackOverflow {
        item_id: u32,
        current: u16,
        capacity: u16,
        remaining: u16,
    },
    #[error("quantity must be between 1 and {capacity}")]
    QuantityOutOfRange { capacity: u16 },
    #[error(
        "regular slot {slot_index} stores quantity {quantity}; regular slots require exactly one copy, so this slot is read-only"
    )]
    RegularQuantityAnomaly { slot_index: u32, quantity: u16 },
    #[error("the new quantity equals the current quantity; no change")]
    NoChange,
    #[error("slot {slot_index} is not an occupied fixed-stack home")]
    NotFixedStack { slot_index: u32 },
    #[error("slot {slot_index} is not an occupied convoy slot")]
    NotOccupied { slot_index: u32 },
    #[error(
        "slot {slot_index} holds 0x61 extended extra state; replace is blocked to avoid silent data loss (clear it first)"
    )]
    ExtendedExtraProtected { slot_index: u32 },
}

impl ConvoyPlanPreview {
    /// Preview adding `copies` regular instances.
    ///
    /// Every copy must receive its own empty regular slot. A request that does
    /// not fit is rejected as a whole; the preview never returns a partial list.
    ///
    /// # Errors
    ///
    /// Returns layout, stackability, capacity, or quantity rejection reasons.
    pub fn add_regular(
        file: &FileSnapshot,
        convoy: &ConvoyView,
        item_id: u32,
        copies: u16,
    ) -> Result<Self, PlanRejection> {
        if copies == 0 {
            return Err(PlanRejection::InvalidQuantity);
        }
        ensure_initialized(convoy)?;
        ensure_regular_item(convoy, item_id)?;

        let empty = empty_regular_indexes(convoy);
        let requested = u32::from(copies);
        let available = u32::try_from(empty.len()).unwrap_or(u32::MAX);
        if requested > available {
            return Err(PlanRejection::Capacity {
                requested,
                available,
            });
        }
        let selected = &empty[..usize::try_from(requested).unwrap_or(usize::MAX)];
        let mut affected = Vec::with_capacity(selected.len());
        for index in selected {
            let slot = convoy
                .slots
                .get(*index as usize)
                .ok_or(PlanRejection::MissingSlot { slot_index: *index })?;
            affected.push(PlannedSlot {
                slot: slot.slot.clone(),
                before_item: None,
                before_quantity: 0,
                after_item: Some(item_id),
                after_quantity: 1,
                home: None,
                capacity: None,
            });
        }
        let intent = regular_single_intent(convoy, item_id, selected);
        Ok(Self {
            binding: ConvoyPlanBinding::from_view(file, convoy),
            kind: ConvoyPlanKind::AddRegular { item_id, copies },
            affected,
            intent,
        })
    }

    /// Preview replacing one occupied regular slot (`0..=998`) with another regular catalog item.
    pub fn replace_regular(
        file: &FileSnapshot,
        convoy: &ConvoyView,
        slot_index: u32,
        item_id: u32,
    ) -> Result<Self, PlanRejection> {
        ensure_initialized(convoy)?;
        ensure_regular_item(convoy, item_id)?;
        let slot = occupied_slot(convoy, slot_index)?;
        if matches!(slot.container, InventoryContainer::ConvoyFixedStack { .. }) {
            return Err(PlanRejection::RegularItemRequired { item_id });
        }
        let item = slot
            .item
            .as_ref()
            .ok_or(PlanRejection::NotOccupied { slot_index })?;
        if slot.quantity != 1 {
            return Err(PlanRejection::RegularQuantityAnomaly {
                slot_index,
                quantity: slot.quantity,
            });
        }
        if item.tag == 0x61 && item.item_id != item_id {
            return Err(PlanRejection::ExtendedExtraProtected { slot_index });
        }
        if item.item_id == item_id {
            return Err(PlanRejection::NoChange);
        }
        Ok(Self {
            binding: ConvoyPlanBinding::from_view(file, convoy),
            kind: ConvoyPlanKind::ReplaceRegular {
                slot_index,
                item_id,
            },
            affected: vec![PlannedSlot {
                slot: slot.slot.clone(),
                before_item: Some(item.item_id),
                before_quantity: slot.quantity,
                after_item: Some(item_id),
                after_quantity: 1,
                home: None,
                capacity: None,
            }],
            intent: slot
                .existing_target
                .clone()
                .map(|target| EditorIntent::replace_inventory(target, item_id, 1)),
        })
    }

    /// Preview adding `amount` to one fixed stack home.
    ///
    /// The home comes from the item rule; this function never searches for an
    /// arbitrary empty slot and never borrows a regular slot.
    ///
    /// # Errors
    ///
    /// Returns unknown stackability, home conflict, duplicate-home, capacity, or
    /// quantity rejection reasons.
    pub fn add_stack(
        file: &FileSnapshot,
        convoy: &ConvoyView,
        item_id: u32,
        amount: u16,
    ) -> Result<Self, PlanRejection> {
        if amount == 0 {
            return Err(PlanRejection::InvalidQuantity);
        }
        ensure_initialized(convoy)?;
        let (home, capacity) = stack_rule(convoy, item_id)?;
        let index = u32::from(home.slot());
        let slot = convoy
            .slots
            .get(index as usize)
            .ok_or(PlanRejection::MissingSlot { slot_index: index })?;
        ensure_fixed_home(convoy, item_id, home, slot)?;

        let before_item = slot.item.as_ref().map(|item| item.item_id);
        if let Some(actual) = before_item
            && actual != item_id
        {
            return Err(PlanRejection::HomeConflict {
                item_id,
                actual_item: actual,
                home,
            });
        }
        let before_quantity = if before_item.is_some() {
            slot.quantity
        } else {
            0
        };
        let after_quantity = checked_stack_total(item_id, before_quantity, amount, capacity)?;
        let target = slot.existing_target.clone().or_else(|| {
            convoy
                .fixed_stack_add_target
                .clone()
                .filter(|target| destination_index(target) == Some(index))
        });
        let intent = target.map(|target| {
            if before_item.is_some() {
                EditorIntent::replace_inventory(target, item_id, after_quantity)
            } else {
                EditorIntent::add_inventory(target, item_id, amount)
            }
        });
        Ok(Self {
            binding: ConvoyPlanBinding::from_view(file, convoy),
            kind: ConvoyPlanKind::AddStack { item_id, amount },
            affected: vec![PlannedSlot {
                slot: slot.slot.clone(),
                before_item,
                before_quantity,
                after_item: Some(item_id),
                after_quantity,
                home: Some(home),
                capacity: Some(capacity),
            }],
            intent,
        })
    }

    /// Preview an exact fixed-stack quantity.
    ///
    /// # Errors
    ///
    /// Returns unknown stackability, home, range, or no-change reasons.
    pub fn set_stack(
        file: &FileSnapshot,
        convoy: &ConvoyView,
        slot_index: u32,
        quantity: u16,
    ) -> Result<Self, PlanRejection> {
        ensure_initialized(convoy)?;
        let slot = occupied_slot(convoy, slot_index)?;
        let item = slot
            .item
            .as_ref()
            .ok_or(PlanRejection::NotOccupied { slot_index })?;
        let (home, capacity) = stack_rule(convoy, item.item_id)?;
        if !matches!(
            slot.container,
            InventoryContainer::ConvoyFixedStack { home: actual, .. } if actual == home
        ) {
            return Err(PlanRejection::NotFixedStack { slot_index });
        }
        if quantity == 0 || quantity > capacity {
            return Err(PlanRejection::QuantityOutOfRange { capacity });
        }
        if quantity == slot.quantity {
            return Err(PlanRejection::NoChange);
        }
        Ok(Self {
            binding: ConvoyPlanBinding::from_view(file, convoy),
            kind: ConvoyPlanKind::SetStack {
                item_id: item.item_id,
                quantity,
            },
            affected: vec![PlannedSlot {
                slot: slot.slot.clone(),
                before_item: Some(item.item_id),
                before_quantity: slot.quantity,
                after_item: Some(item.item_id),
                after_quantity: quantity,
                home: Some(home),
                capacity: Some(capacity),
            }],
            intent: slot
                .existing_target
                .clone()
                .map(|target| EditorIntent::replace_inventory(target, item.item_id, quantity)),
        })
    }

    /// Preview clearing exactly one occupied slot.
    ///
    /// The slot stays in the payload with quantity zero and no item; no later
    /// slot is renumbered or shifted.
    ///
    /// # Errors
    ///
    /// Returns layout, unknown-stackability, or missing-target reasons.
    pub fn clear(
        file: &FileSnapshot,
        convoy: &ConvoyView,
        slot_index: u32,
    ) -> Result<Self, PlanRejection> {
        ensure_initialized(convoy)?;
        let slot = occupied_slot(convoy, slot_index)?;
        let item = slot
            .item
            .as_ref()
            .ok_or(PlanRejection::NotOccupied { slot_index })?;
        if matches!(slot.container, InventoryContainer::ConvoyRegular) && slot.quantity != 1 {
            return Err(PlanRejection::RegularQuantityAnomaly {
                slot_index,
                quantity: slot.quantity,
            });
        }
        ensure_stackability_known(convoy, item.item_id)?;
        Ok(Self {
            binding: ConvoyPlanBinding::from_view(file, convoy),
            kind: ConvoyPlanKind::Clear,
            affected: vec![PlannedSlot {
                slot: slot.slot.clone(),
                before_item: Some(item.item_id),
                before_quantity: slot.quantity,
                after_item: None,
                after_quantity: 0,
                home: match slot.container {
                    InventoryContainer::ConvoyFixedStack { home, .. } => Some(home),
                    _ => None,
                },
                capacity: match slot.container {
                    InventoryContainer::ConvoyFixedStack { capacity, .. } => Some(capacity),
                    _ => None,
                },
            }],
            intent: slot
                .existing_target
                .clone()
                .map(EditorIntent::remove_inventory),
        })
    }
}

fn ensure_initialized(convoy: &ConvoyView) -> Result<(), PlanRejection> {
    match convoy.layout {
        ConvoyLayoutState::Initialized { .. } => Ok(()),
        ConvoyLayoutState::Uninitialized { observed_slots } => {
            Err(PlanRejection::InitializedRequired { observed_slots })
        }
        ConvoyLayoutState::Anomalous {
            observed_slots,
            expected_slots,
        } => Err(PlanRejection::LayoutAnomalous {
            observed_slots,
            expected_slots,
        }),
        ConvoyLayoutState::Unknown => Err(PlanRejection::LayoutUnknown),
    }
}

fn ensure_regular_item(convoy: &ConvoyView, item_id: u32) -> Result<(), PlanRejection> {
    match convoy
        .topology
        .as_ref()
        .map(|topology| topology.stackability(item_id))
    {
        Some(Stackability::Regular) => Ok(()),
        Some(Stackability::Stack { .. }) => Err(PlanRejection::RegularItemRequired { item_id }),
        Some(Stackability::Unknown { reason }) => {
            Err(PlanRejection::UnknownStackability { item_id, reason })
        }
        None => Err(PlanRejection::UnknownStackability {
            item_id,
            reason: StackabilityUnknownReason::MissingCatalogRule,
        }),
    }
}

fn ensure_stackability_known(convoy: &ConvoyView, item_id: u32) -> Result<(), PlanRejection> {
    match convoy
        .topology
        .as_ref()
        .map(|topology| topology.stackability(item_id))
    {
        Some(Stackability::Unknown { reason }) => {
            Err(PlanRejection::UnknownStackability { item_id, reason })
        }
        None => Err(PlanRejection::UnknownStackability {
            item_id,
            reason: StackabilityUnknownReason::MissingCatalogRule,
        }),
        Some(Stackability::Regular | Stackability::Stack { .. }) => Ok(()),
    }
}

fn stack_rule(convoy: &ConvoyView, item_id: u32) -> Result<(StackHome, u16), PlanRejection> {
    match convoy
        .topology
        .as_ref()
        .map(|topology| topology.stackability(item_id))
    {
        Some(Stackability::Stack { home, capacity }) => Ok((home, capacity)),
        Some(Stackability::Regular) => Err(PlanRejection::StackItemRequired { item_id }),
        Some(Stackability::Unknown { reason }) => {
            Err(PlanRejection::UnknownStackability { item_id, reason })
        }
        None => Err(PlanRejection::UnknownStackability {
            item_id,
            reason: StackabilityUnknownReason::MissingCatalogRule,
        }),
    }
}

fn ensure_fixed_home(
    convoy: &ConvoyView,
    item_id: u32,
    home: StackHome,
    slot: &crate::application::workspace::read_model::InventorySlotView,
) -> Result<(), PlanRejection> {
    if !matches!(
        slot.container,
        InventoryContainer::ConvoyFixedStack { home: actual, .. } if actual == home
    ) {
        return Err(PlanRejection::HomeChanged {
            slot: slot.slot.clone(),
            expected: home,
        });
    }
    let mut found = Vec::new();
    for candidate in &convoy.slots {
        if candidate.item.as_ref().map(|item| item.item_id) == Some(item_id) {
            found.push(candidate.slot.index());
        }
    }
    found.retain(|index| *index != u32::from(home.slot()));
    if let Some(second_slot) = found.first() {
        return Err(PlanRejection::DuplicateHome {
            item_id,
            first_slot: u32::from(home.slot()),
            second_slot: *second_slot,
        });
    }
    Ok(())
}

fn checked_stack_total(
    item_id: u32,
    current: u16,
    amount: u16,
    capacity: u16,
) -> Result<u16, PlanRejection> {
    let total = current.saturating_add(amount);
    if total > capacity {
        return Err(PlanRejection::StackOverflow {
            item_id,
            current,
            capacity,
            remaining: capacity.saturating_sub(current),
        });
    }
    Ok(total)
}

fn occupied_slot(
    convoy: &ConvoyView,
    slot_index: u32,
) -> Result<&InventorySlotView, PlanRejection> {
    let slot = convoy
        .slots
        .get(slot_index as usize)
        .ok_or(PlanRejection::MissingSlot { slot_index })?;
    if slot.item.is_none() {
        return Err(PlanRejection::NotOccupied { slot_index });
    }
    Ok(slot)
}

fn regular_single_intent(
    convoy: &ConvoyView,
    item_id: u32,
    selected: &[u32],
) -> Option<EditorIntent> {
    let [only] = selected else {
        return None;
    };
    let target = convoy.add_target.clone()?;
    (destination_index(&target) == Some(*only))
        .then(|| EditorIntent::add_inventory(target, item_id, 1))
}

fn destination_index(
    target: &crate::application::workspace::editor_actions::TypedInventoryTarget,
) -> Option<u32> {
    match target.location() {
        InventoryLocation::AddToConvoySlot { destination } => Some(destination.index()),
        InventoryLocation::ExistingConvoySlot { slot, .. } => Some(slot.index()),
        _ => None,
    }
}
