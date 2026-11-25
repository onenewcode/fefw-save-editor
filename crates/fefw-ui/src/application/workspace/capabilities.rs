//! Editor action capability derivation.

use crate::application::workspace::editor_actions::{
    ActionCapability, CapabilityAccess, CapabilityReason, EditorAction, EditorIntent, EditorTarget,
    InventoryContainer, InventoryLocation, domain_action, make_capability,
};
use crate::application::workspace::fields::NumericField;
use crate::application::workspace::operations::WorkspaceApplication;
use crate::application::workspace::read_model::FileCapability;
use fefw_core::domain::convoy_topology::EditAction;

impl WorkspaceApplication {
    pub(crate) fn capability_for(&self, intent: &EditorIntent) -> ActionCapability {
        let edit_action = domain_action(intent.action_kind());
        let file_id = intent.binding().file_id();
        let Some(doc) = self.session.get_document(file_id) else {
            return make_capability(
                edit_action,
                CapabilityAccess::ReadOnly,
                CapabilityReason::UnknownScope,
            );
        };
        match &doc.entry.capability {
            FileCapability::DomainEditable if doc.parsed_working.is_some() => {}
            FileCapability::DomainEditable => {
                return make_capability(
                    edit_action,
                    CapabilityAccess::ReadOnly,
                    CapabilityReason::UnknownProfile,
                );
            }
            FileCapability::ProtectedAuxiliary => {
                return make_capability(
                    edit_action,
                    CapabilityAccess::ReadOnly,
                    CapabilityReason::ProtectedFile,
                );
            }
            FileCapability::ReadOnlyRaw | FileCapability::Excluded => {
                return make_capability(
                    edit_action,
                    CapabilityAccess::ReadOnly,
                    CapabilityReason::ReadOnlyScope,
                );
            }
            FileCapability::UnknownFormat | FileCapability::DecodingFailed(_) => {
                return make_capability(
                    edit_action,
                    CapabilityAccess::ReadOnly,
                    CapabilityReason::UnknownFormat,
                );
            }
        }

        match intent.target() {
            EditorTarget::Numeric(target) => match target.field() {
                NumericField::ConvoyQuantity(slot_idx) => {
                    let Some(topology) = self.topology.as_ref() else {
                        return make_capability(
                            EditAction::Set,
                            CapabilityAccess::ReadOnly,
                            CapabilityReason::LayoutUnknown,
                        );
                    };
                    let scope_cap = topology.scope_capability().action(EditAction::Set).clone();
                    if !scope_cap.allows_write() {
                        return scope_cap;
                    }
                    if slot_idx < usize::from(topology.regular_slots()) {
                        return make_capability(
                            EditAction::Set,
                            CapabilityAccess::ReadOnly,
                            CapabilityReason::ReadOnlyScope,
                        );
                    }
                    if let Ok(save) = doc.working_save()
                        && let Ok(Some(convoy)) = save.convoy()
                        && let Some(slot) = convoy.slots.get(slot_idx)
                        && let Some(item) = &slot.item
                        && topology.stackability(item.id).is_unknown()
                    {
                        return make_capability(
                            EditAction::Set,
                            CapabilityAccess::ReadOnly,
                            CapabilityReason::MissingMetadata,
                        );
                    }
                    make_capability(
                        EditAction::Set,
                        CapabilityAccess::Writable,
                        CapabilityReason::Verified,
                    )
                }
                field => self.numeric_capability(field, target.record_id()),
            },
            EditorTarget::Flag(target) => {
                let current_is_bool = !target.expected_value().is_wide
                    && (0..=1).contains(&target.expected_value().value);
                let requested_is_bool = matches!(
                    intent.action(),
                    EditorAction::Flag { value } if !value.is_wide && (0..=1).contains(&value.value)
                );
                if current_is_bool && requested_is_bool {
                    make_capability(
                        EditAction::Set,
                        CapabilityAccess::Writable,
                        CapabilityReason::Verified,
                    )
                } else {
                    make_capability(
                        EditAction::Set,
                        CapabilityAccess::ReadOnly,
                        CapabilityReason::ReadOnlyScope,
                    )
                }
            }
            EditorTarget::Support(_) => make_capability(
                EditAction::Set,
                CapabilityAccess::Writable,
                CapabilityReason::Verified,
            ),
            EditorTarget::Inventory(target) => match target.container() {
                InventoryContainer::UnitCarried => {
                    if let (
                        InventoryLocation::ExistingCarriedEntry {
                            record_id,
                            entry_index,
                        },
                        EditorAction::ReplaceInventoryItem { item_id, .. },
                    ) = (target.location(), intent.action())
                        && let Some(unit_idx) = doc.record_index.get_idx(*record_id)
                        && let Ok(save) = doc.working_save()
                        && let Ok(unit) = save.unit_at(unit_idx)
                        && let Some(existing) = usize::try_from(*entry_index)
                            .ok()
                            .and_then(|idx| unit.items.get(idx))
                        && existing.tag == 0x61
                        && existing.id != *item_id
                    {
                        return make_capability(
                            edit_action,
                            CapabilityAccess::ReadOnly,
                            CapabilityReason::ProtectedFile,
                        );
                    }
                    make_capability(
                        edit_action,
                        CapabilityAccess::Writable,
                        CapabilityReason::Verified,
                    )
                }
                InventoryContainer::Unknown
                | InventoryContainer::ConvoyRegular
                | InventoryContainer::ConvoyFixedStack { .. } => {
                    let Some(topology) = self.topology.as_ref() else {
                        return make_capability(
                            edit_action,
                            CapabilityAccess::ReadOnly,
                            CapabilityReason::LayoutUnknown,
                        );
                    };
                    let scope_cap = topology.scope_capability().action(edit_action).clone();
                    if !scope_cap.allows_write() {
                        return scope_cap;
                    }
                    let regular_slots = usize::from(topology.regular_slots());
                    match (target.location(), intent.action()) {
                        (
                            InventoryLocation::AddToConvoySlot { .. },
                            EditorAction::AddInventoryItem { item_id, .. },
                        ) => {
                            if topology.stackability(*item_id).is_unknown() {
                                return make_capability(
                                    edit_action,
                                    CapabilityAccess::ReadOnly,
                                    CapabilityReason::MissingMetadata,
                                );
                            }
                        }
                        (InventoryLocation::ExistingConvoySlot { slot: slot_key, .. }, action) => {
                            if let Ok(slot_idx) = usize::try_from(slot_key.index())
                                && let Ok(save) = doc.working_save()
                                && let Ok(Some(convoy)) = save.convoy()
                                && let Some(convoy_slot) = convoy.slots.get(slot_idx)
                                && let Some(existing) = &convoy_slot.item
                            {
                                if slot_idx < regular_slots && convoy_slot.qty != 1 {
                                    return make_capability(
                                        edit_action,
                                        CapabilityAccess::ReadOnly,
                                        CapabilityReason::Anomalous {
                                            observed_slots: convoy_slot.qty,
                                            expected_slots: 1,
                                        },
                                    );
                                }
                                if topology.stackability(existing.id).is_unknown() {
                                    return make_capability(
                                        edit_action,
                                        CapabilityAccess::ReadOnly,
                                        CapabilityReason::MissingMetadata,
                                    );
                                }
                                if let EditorAction::ReplaceInventoryItem { item_id, .. } = action {
                                    if topology.stackability(*item_id).is_unknown() {
                                        return make_capability(
                                            edit_action,
                                            CapabilityAccess::ReadOnly,
                                            CapabilityReason::MissingMetadata,
                                        );
                                    }
                                    if existing.tag == 0x61 && existing.id != *item_id {
                                        return make_capability(
                                            edit_action,
                                            CapabilityAccess::ReadOnly,
                                            CapabilityReason::ProtectedFile,
                                        );
                                    }
                                }
                            }
                        }
                        _ => {}
                    }
                    scope_cap
                }
                InventoryContainer::Supports | InventoryContainer::Flags => make_capability(
                    edit_action,
                    CapabilityAccess::ReadOnly,
                    CapabilityReason::ReadOnlyScope,
                ),
            },
        }
    }
}
