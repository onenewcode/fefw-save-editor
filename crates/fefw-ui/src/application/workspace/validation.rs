//! Intent validation: target binding, expected value, and action shape.

use crate::application::workspace::editor_actions::{
    CollectionFingerprint, EditorAction, EditorError, EditorIntent, EditorTarget, ExpectedValue,
    FlagEditorTarget, FlagValueState, InventoryContainer, InventoryLocation, NumericEditorTarget,
    SupportEditorTarget, TypedInventoryTarget, WorkspaceActionError, binding_mismatch,
};
use crate::application::workspace::fields::{FieldTarget, NumericEditError};
use crate::application::workspace::identity::FieldId;
use crate::application::workspace::operations::WorkspaceApplication;
use crate::application::workspace::read_model::{
    convoy_fingerprint, items_fingerprint, supports_fingerprint,
};

impl WorkspaceApplication {
    pub(crate) fn validate_intent(
        &self,
        intent: &EditorIntent,
    ) -> Result<(), WorkspaceActionError> {
        let expected = intent.binding();
        let actual = match self.session.document_binding(expected.file_id()) {
            Ok(actual) => actual,
            Err(reason) => {
                return Err(WorkspaceActionError::Editor(EditorError::StaleBinding {
                    binding: expected,
                    reason,
                }));
            }
        };
        if expected != actual {
            return Err(WorkspaceActionError::Editor(EditorError::StaleBinding {
                binding: expected,
                reason: binding_mismatch(expected, actual),
            }));
        }
        validate_action_shape(intent)?;

        match intent.target() {
            EditorTarget::Numeric(target) => self.validate_numeric_target(target),
            EditorTarget::Flag(target) => self.validate_flag_target(target),
            EditorTarget::Support(target) => self.validate_support_target(target),
            EditorTarget::Inventory(target) => self.validate_inventory_target(target),
        }
    }

    fn validate_numeric_target(
        &self,
        target: &NumericEditorTarget,
    ) -> Result<(), WorkspaceActionError> {
        let binding = target.binding();
        let field_target = FieldTarget {
            workspace_id: binding.workspace_id(),
            session_id: binding.session_id(),
            folder_generation: binding.folder_generation(),
            file_id: binding.file_id(),
            document_generation: binding.document_generation(),
            record_id: target.record_id(),
            field: target.field(),
        };
        let snapshot = self
            .session
            .read_numeric(&field_target)
            .map_err(EditorError::from)?;
        if snapshot.value != target.expected_value() {
            return Err(WorkspaceActionError::Editor(
                EditorError::ExpectedValueChanged {
                    file_id: binding.file_id(),
                    field_id: target.field().field_id(),
                    record_id: target.record_id(),
                    expected: ExpectedValue::Integer(target.expected_value()),
                    actual: ExpectedValue::Integer(snapshot.value),
                },
            ));
        }
        Ok(())
    }

    fn validate_flag_target(&self, target: &FlagEditorTarget) -> Result<(), WorkspaceActionError> {
        let binding = target.binding();
        let document = self.session.get_document(binding.file_id()).ok_or(
            WorkspaceActionError::MissingFile {
                file_id: binding.file_id(),
            },
        )?;
        let save = document
            .working_save()
            .map_err(|source| EditorError::Domain {
                file_id: binding.file_id(),
                source,
            })?;
        let actual = save
            .flags()
            .maps
            .into_iter()
            .find(|map| u32::try_from(map.map_index).ok() == Some(target.map_index()))
            .and_then(|map| {
                map.flags
                    .into_iter()
                    .filter(|flag| flag.hash == target.flag_hash())
                    .nth(usize::try_from(target.occurrence()).ok()?)
                    .map(|flag| FlagValueState {
                        is_wide: flag.is_wide,
                        value: flag.value,
                    })
            });
        let expected = ExpectedValue::Flag(target.expected_value());
        match actual {
            Some(actual) if actual == target.expected_value() => Ok(()),
            Some(actual) => Err(WorkspaceActionError::Editor(
                EditorError::ExpectedValueChanged {
                    file_id: binding.file_id(),
                    field_id: FieldId::new(format!(
                        "flags.{}.{:08X}.{}",
                        target.map_index(),
                        target.flag_hash(),
                        target.occurrence()
                    )),
                    record_id: None,
                    expected,
                    actual: ExpectedValue::Flag(actual),
                },
            )),
            None => Err(WorkspaceActionError::Editor(
                EditorError::ExpectedValueChanged {
                    file_id: binding.file_id(),
                    field_id: FieldId::new(format!(
                        "flags.{}.{:08X}.{}",
                        target.map_index(),
                        target.flag_hash(),
                        target.occurrence()
                    )),
                    record_id: None,
                    expected,
                    actual: ExpectedValue::Absent,
                },
            )),
        }
    }

    fn validate_support_target(
        &self,
        target: &SupportEditorTarget,
    ) -> Result<(), WorkspaceActionError> {
        let binding = target.binding();
        let document = self.session.get_document(binding.file_id()).ok_or(
            WorkspaceActionError::MissingFile {
                file_id: binding.file_id(),
            },
        )?;
        let save = document
            .working_save()
            .map_err(|source| EditorError::Domain {
                file_id: binding.file_id(),
                source,
            })?;
        let supports = save.supports(&document.known_support_hashes);
        let Some(supports) = supports else {
            return Err(WorkspaceActionError::Editor(
                EditorError::CollectionChanged {
                    file_id: binding.file_id(),
                    binding: Box::new(binding),
                    scope: Box::new(target.scope().clone()),
                    container: None,
                    expected_fingerprint: target.collection_fingerprint(),
                    actual_fingerprint: CollectionFingerprint::from_bytes(&[]),
                    document_revision: document.revision,
                    record_id: None,
                },
            ));
        };
        let actual_fingerprint = supports_fingerprint(&supports.entries);
        if actual_fingerprint != target.collection_fingerprint() {
            return Err(WorkspaceActionError::Editor(
                EditorError::CollectionChanged {
                    file_id: binding.file_id(),
                    binding: Box::new(binding),
                    scope: Box::new(target.scope().clone()),
                    container: None,
                    expected_fingerprint: target.collection_fingerprint(),
                    actual_fingerprint,
                    document_revision: document.revision,
                    record_id: None,
                },
            ));
        }
        let entry = supports.entries.get(&target.pair_hash()).copied().ok_or(
            WorkspaceActionError::Editor(EditorError::ExpectedValueChanged {
                file_id: binding.file_id(),
                field_id: FieldId::new(format!("support.{:08X}", target.pair_hash())),
                record_id: None,
                expected: ExpectedValue::Integer(i64::from(target.expected_points())),
                actual: ExpectedValue::Absent,
            }),
        )?;
        if entry.points != target.expected_points() {
            return Err(WorkspaceActionError::Editor(
                EditorError::ExpectedValueChanged {
                    file_id: binding.file_id(),
                    field_id: FieldId::new(format!("support.{:08X}", target.pair_hash())),
                    record_id: None,
                    expected: ExpectedValue::Integer(i64::from(target.expected_points())),
                    actual: ExpectedValue::Integer(i64::from(entry.points)),
                },
            ));
        }
        if entry.extra != target.expected_extra() {
            return Err(WorkspaceActionError::Editor(
                EditorError::CollectionChanged {
                    file_id: binding.file_id(),
                    binding: Box::new(binding),
                    scope: Box::new(target.scope().clone()),
                    container: None,
                    expected_fingerprint: target.collection_fingerprint(),
                    actual_fingerprint,
                    document_revision: document.revision,
                    record_id: None,
                },
            ));
        }
        Ok(())
    }

    fn validate_inventory_target(
        &self,
        target: &TypedInventoryTarget,
    ) -> Result<(), WorkspaceActionError> {
        let binding = target.binding();
        let document = self.session.get_document(binding.file_id()).ok_or(
            WorkspaceActionError::MissingFile {
                file_id: binding.file_id(),
            },
        )?;
        let save = document
            .working_save()
            .map_err(|source| EditorError::Domain {
                file_id: binding.file_id(),
                source,
            })?;
        match (target.container(), target.location()) {
            (
                &InventoryContainer::Unknown
                | &InventoryContainer::ConvoyRegular
                | &InventoryContainer::ConvoyFixedStack { .. },
                InventoryLocation::ExistingConvoySlot { slot, .. }
                | InventoryLocation::AddToConvoySlot { destination: slot },
            ) => {
                let convoy = save
                    .convoy()
                    .map_err(|source| EditorError::Domain {
                        file_id: binding.file_id(),
                        source,
                    })?
                    .ok_or(WorkspaceActionError::MissingScope {
                        file_id: binding.file_id(),
                        scope: target.scope().clone(),
                    })?;
                if convoy_fingerprint(&convoy.slots) != target.collection_fingerprint() {
                    return Err(WorkspaceActionError::Editor(
                        EditorError::CollectionChanged {
                            file_id: binding.file_id(),
                            binding: Box::new(binding),
                            scope: Box::new(target.scope().clone()),
                            container: Some(target.container().clone()),
                            expected_fingerprint: target.collection_fingerprint(),
                            actual_fingerprint: convoy_fingerprint(&convoy.slots),
                            document_revision: document.revision,
                            record_id: None,
                        },
                    ));
                }
                let index = usize::try_from(slot.index())
                    .map_err(|_| WorkspaceActionError::MissingSlot { slot: slot.clone() })?;
                let _slot = convoy
                    .slots
                    .get(index)
                    .ok_or(WorkspaceActionError::MissingSlot { slot: slot.clone() })?;
                Ok(())
            }
            (
                InventoryContainer::UnitCarried,
                InventoryLocation::ExistingCarriedEntry {
                    record_id,
                    entry_index,
                },
            ) => {
                let unit_index = document.record_index.get_idx(*record_id).ok_or(
                    WorkspaceActionError::MissingRecord {
                        file_id: binding.file_id(),
                        record_id: *record_id,
                    },
                )?;
                let unit = save
                    .unit_at(unit_index)
                    .map_err(|source| EditorError::Domain {
                        file_id: binding.file_id(),
                        source,
                    })?;
                if items_fingerprint(&unit.items) != target.collection_fingerprint() {
                    return Err(WorkspaceActionError::Editor(
                        EditorError::CollectionChanged {
                            file_id: binding.file_id(),
                            binding: Box::new(binding),
                            scope: Box::new(target.scope().clone()),
                            container: Some(target.container().clone()),
                            expected_fingerprint: target.collection_fingerprint(),
                            actual_fingerprint: items_fingerprint(&unit.items),
                            document_revision: document.revision,
                            record_id: Some(*record_id),
                        },
                    ));
                }
                let index = usize::try_from(*entry_index).map_err(|_| {
                    WorkspaceActionError::MissingRecord {
                        file_id: binding.file_id(),
                        record_id: *record_id,
                    }
                })?;
                if unit.items.get(index).is_none() {
                    return Err(WorkspaceActionError::MissingRecord {
                        file_id: binding.file_id(),
                        record_id: *record_id,
                    });
                }
                Ok(())
            }
            (
                InventoryContainer::UnitCarried,
                InventoryLocation::AppendCarriedEntry { record_id },
            ) => {
                let unit_index = document.record_index.get_idx(*record_id).ok_or(
                    WorkspaceActionError::MissingRecord {
                        file_id: binding.file_id(),
                        record_id: *record_id,
                    },
                )?;
                let unit = save
                    .unit_at(unit_index)
                    .map_err(|source| EditorError::Domain {
                        file_id: binding.file_id(),
                        source,
                    })?;
                if items_fingerprint(&unit.items) != target.collection_fingerprint() {
                    return Err(WorkspaceActionError::Editor(
                        EditorError::CollectionChanged {
                            file_id: binding.file_id(),
                            binding: Box::new(binding),
                            scope: Box::new(target.scope().clone()),
                            container: Some(target.container().clone()),
                            expected_fingerprint: target.collection_fingerprint(),
                            actual_fingerprint: items_fingerprint(&unit.items),
                            document_revision: document.revision,
                            record_id: Some(*record_id),
                        },
                    ));
                }
                Ok(())
            }
            _ => Err(WorkspaceActionError::Editor(
                EditorError::CollectionChanged {
                    file_id: binding.file_id(),
                    binding: Box::new(binding),
                    scope: Box::new(target.scope().clone()),
                    container: Some(target.container().clone()),
                    expected_fingerprint: target.collection_fingerprint(),
                    actual_fingerprint: CollectionFingerprint::from_bytes(&[]),
                    document_revision: document.revision,
                    record_id: None,
                },
            )),
        }
    }
}

fn validate_action_shape(intent: &EditorIntent) -> Result<(), WorkspaceActionError> {
    let (EditorTarget::Inventory(target), action) = (intent.target(), intent.action()) else {
        return Ok(());
    };
    let location_matches = match action {
        EditorAction::AddInventoryItem { .. } => matches!(
            target.location(),
            InventoryLocation::AddToConvoySlot { .. }
                | InventoryLocation::AppendCarriedEntry { .. }
        ),
        EditorAction::ReplaceInventoryItem { .. } | EditorAction::RemoveInventoryItem => matches!(
            target.location(),
            InventoryLocation::ExistingConvoySlot { .. }
                | InventoryLocation::ExistingCarriedEntry { .. }
        ),
        EditorAction::Numeric { .. }
        | EditorAction::Flag { .. }
        | EditorAction::SupportPoints { .. } => false,
    };
    if location_matches {
        Ok(())
    } else {
        Err(WorkspaceActionError::Editor(
            EditorError::ActionTargetMismatch {
                action: intent.action_kind(),
            },
        ))
    }
}

impl From<NumericEditError> for WorkspaceActionError {
    fn from(error: NumericEditError) -> Self {
        Self::Editor(EditorError::Numeric(error))
    }
}
