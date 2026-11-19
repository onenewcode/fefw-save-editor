//! Locale keys for the shared editor UI primitives.
//!
//! These keys and their translations ship with the app. Shared render logic keeps
//! using its `*Labels` structs; composition fills those labels from
//! [`UiI18n::t`](crate::i18n::UiI18n::t) with the keys returned here. No
//! localized text is rendered from this module directly.

use crate::ui::{
    ActionRecovery, CandidateAvailability, CandidateUnknownReason, ReadOnlyReason, StaleReason,
    ValidationReason,
};

pub const fn catalog_candidate_key(availability: &CandidateAvailability) -> &'static str {
    match availability {
        CandidateAvailability::Available => "",
        CandidateAvailability::Disabled => "editor.picker.candidate.disabled",
        CandidateAvailability::Unknown(CandidateUnknownReason::MissingMetadata) => {
            "editor.picker.candidate.unknown.missing_metadata"
        }
        CandidateAvailability::Unknown(CandidateUnknownReason::UnresolvedIdentity) => {
            "editor.picker.candidate.unknown.unresolved_identity"
        }
    }
}

/// Returns the reason key for a read-only state.
#[must_use]
pub const fn readonly_reason_key(reason: &ReadOnlyReason) -> &'static str {
    match reason {
        ReadOnlyReason::Protected { .. } => "editor.readonly.reason.protected",
        ReadOnlyReason::UnsupportedFormat { .. } => "editor.readonly.reason.unsupported_format",
        ReadOnlyReason::Capability { .. } => "editor.readonly.reason.capability",
        ReadOnlyReason::Busy { .. } => "editor.readonly.reason.busy",
        ReadOnlyReason::ExternalChange { .. } => "editor.readonly.reason.external_change",
    }
}

/// Returns the reason key for an uninterpretable value.
#[must_use]
pub const fn unknown_reason_key(reason: &crate::ui::UnknownReason) -> &'static str {
    match reason {
        crate::ui::UnknownReason::UnrecognizedFormat => {
            "editor.readonly.unknown_reason.unrecognized_format"
        }
        crate::ui::UnknownReason::MissingMetadata { .. } => {
            "editor.readonly.unknown_reason.missing_metadata"
        }
        crate::ui::UnknownReason::UnknownValue { .. } => {
            "editor.readonly.unknown_reason.unknown_value"
        }
        crate::ui::UnknownReason::MissingCatalog { .. } => {
            "editor.readonly.unknown_reason.missing_catalog"
        }
    }
}

/// Returns the locale key for a suggested recovery action.
#[must_use]
pub const fn action_recovery_key(recovery: ActionRecovery) -> &'static str {
    match recovery {
        ActionRecovery::Refresh => "editor.action_error.recovery.refresh",
        ActionRecovery::KeepDraft => "editor.action_error.recovery.keep_draft",
        ActionRecovery::Retry => "editor.action_error.recovery.retry",
        ActionRecovery::SettleDrafts => "editor.action_error.recovery.settle_drafts",
        ActionRecovery::Wait => "editor.action_error.recovery.wait",
        ActionRecovery::Inspect => "editor.action_error.recovery.inspect",
    }
}

/// Returns the reason key for a stale action.
#[must_use]
pub const fn stale_reason_key(reason: StaleReason) -> &'static str {
    match reason {
        StaleReason::TargetGone => "editor.action_error.stale.target_gone",
        StaleReason::BindingChanged => "editor.action_error.stale.binding_changed",
        StaleReason::RevisionConflict => "editor.action_error.stale.revision_conflict",
        StaleReason::PlanExpired => "editor.action_error.stale.plan_expired",
        StaleReason::CompletionFromPreviousSession => {
            "editor.action_error.stale.completion_from_previous_session"
        }
    }
}

/// Returns the reason key for a validation failure.
#[must_use]
pub const fn validation_reason_key(reason: &ValidationReason) -> &'static str {
    match reason {
        ValidationReason::InvalidFormat => "editor.action_error.validation.invalid_format",
        ValidationReason::Empty => "editor.action_error.validation.empty",
        ValidationReason::OutOfRange { .. } => "editor.action_error.validation.out_of_range",
        ValidationReason::Capacity { .. } => "editor.action_error.validation.capacity",
        ValidationReason::IncompatibleEntity => {
            "editor.action_error.validation.incompatible_entity"
        }
        ValidationReason::Duplicate => "editor.action_error.validation.duplicate",
    }
}
