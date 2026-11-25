//! Numeric target resolution and capability decisions.

use crate::application::workspace::editor_actions::{
    ActionCapability, CapabilityAccess, CapabilityReason, EditorError, NumericEditorTarget,
    WorkspaceActionError, make_capability, numeric_scope,
};
use crate::application::workspace::fields::NumericField;
use crate::application::workspace::identity::{FileId, OpaqueRecordId};
use crate::application::workspace::operations::WorkspaceApplication;
use fefw_core::domain::convoy_topology::EditAction;

impl WorkspaceApplication {
    /// Resolves a numeric target with its complete binding and observed value.
    ///
    /// # Errors
    ///
    /// Returns structured binding, missing-target, read-only, unavailable-field,
    /// or domain errors. No value is substituted when reading fails.
    pub fn numeric_target(
        &self,
        file_id: FileId,
        record_id: Option<OpaqueRecordId>,
        field: NumericField,
    ) -> Result<NumericEditorTarget, WorkspaceActionError> {
        let binding = self
            .session
            .document_binding(file_id)
            .map_err(|reason| EditorError::ResolveBinding { reason })?;
        let field_target = match record_id {
            Some(record_id) => self
                .session
                .record_numeric_target(file_id, record_id, field)
                .map_err(EditorError::from)?,
            None => self
                .session
                .numeric_target(file_id, field)
                .map_err(EditorError::from)?,
        };
        let snapshot = self
            .session
            .read_numeric(&field_target)
            .map_err(EditorError::from)?;
        Ok(NumericEditorTarget::new(
            binding,
            numeric_scope(field),
            field,
            record_id,
            snapshot.value,
        ))
    }

    /// Returns the write capability and format-safety reasons for a numeric field.
    #[must_use]
    pub fn numeric_capability(
        &self,
        field: NumericField,
        record_id: Option<OpaqueRecordId>,
    ) -> ActionCapability {
        match field {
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
                make_capability(
                    EditAction::Set,
                    CapabilityAccess::Writable,
                    CapabilityReason::Verified,
                )
            }
            NumericField::UnitLevel
            | NumericField::UnitExp
            | NumericField::UnitHpCurrent
            | NumericField::UnitStat(_)
            | NumericField::UnitMastery(_) => {
                if record_id.is_none() {
                    make_capability(
                        EditAction::Set,
                        CapabilityAccess::ReadOnly,
                        CapabilityReason::ReadOnlyScope,
                    )
                } else {
                    make_capability(
                        EditAction::Set,
                        CapabilityAccess::Writable,
                        CapabilityReason::Verified,
                    )
                }
            }
            NumericField::Gold
            | NumericField::Renown
            | NumericField::Karma
            | NumericField::Difficulty
            | NumericField::Mode
            | NumericField::Playthrough => make_capability(
                EditAction::Set,
                CapabilityAccess::Writable,
                CapabilityReason::Verified,
            ),
        }
    }
}
