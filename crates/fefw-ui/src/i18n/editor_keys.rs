//! Locale keys for the shared editor UI primitives.
//!
//! WP00 owns these keys and their translations. WP03 render logic still uses
//! its `*Labels` structs; the handoff is to fill those labels from
//! [`UiI18n::t`](crate::i18n::UiI18n::t) with the keys returned here. No
//! localized text is rendered from this module directly.

use crate::ui::{
    ActionError, ActionErrorKind, ActionRecovery, CandidateUnknownReason, CatalogEmptyState,
    CatalogQueryError, EvidenceReason, ReadOnlyReason, ReadOnlyState, StaleReason,
    ValidationReason,
};

/// Catalog picker labels required by `CatalogPickerLabels`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CatalogPickerLabelKeys {
    pub title: &'static str,
    pub search_label: &'static str,
    pub search_placeholder: &'static str,
    pub loading: &'static str,
    pub empty: &'static str,
    pub failed: &'static str,
    pub unknown: &'static str,
    pub choose: &'static str,
    pub cancel: &'static str,
}

/// Read-only state labels required by `ReadOnlyStateLabels`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ReadOnlyStateLabelKeys {
    pub editable: &'static str,
    pub read_only: &'static str,
    pub unknown: &'static str,
    pub evidence_required: &'static str,
}

/// Action error labels required by `ActionErrorLabels`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ActionErrorLabelKeys {
    pub stale: &'static str,
    pub capability: &'static str,
    pub validation: &'static str,
    pub busy: &'static str,
    pub drafts_unsettled: &'static str,
    pub composing: &'static str,
    pub catalog_unavailable: &'static str,
    pub query_stale: &'static str,
    pub failure: &'static str,
}

const CATALOG_PICKER_LABELS: CatalogPickerLabelKeys = CatalogPickerLabelKeys {
    title: "editor.picker.title",
    search_label: "editor.picker.search_label",
    search_placeholder: "editor.picker.search_placeholder",
    loading: "editor.picker.loading",
    empty: "editor.picker.empty",
    failed: "editor.picker.failed",
    unknown: "editor.picker.unknown",
    choose: "editor.picker.choose",
    cancel: "editor.picker.cancel",
};

const READONLY_STATE_LABELS: ReadOnlyStateLabelKeys = ReadOnlyStateLabelKeys {
    editable: "editor.readonly.editable",
    read_only: "editor.readonly.read_only",
    unknown: "editor.readonly.unknown",
    evidence_required: "editor.readonly.evidence_required",
};

const ACTION_ERROR_LABELS: ActionErrorLabelKeys = ActionErrorLabelKeys {
    stale: "editor.action_error.label.stale",
    capability: "editor.action_error.label.capability",
    validation: "editor.action_error.label.validation",
    busy: "editor.action_error.label.busy",
    drafts_unsettled: "editor.action_error.label.drafts_unsettled",
    composing: "editor.action_error.label.composing",
    catalog_unavailable: "editor.action_error.label.catalog_unavailable",
    query_stale: "editor.action_error.label.query_stale",
    failure: "editor.action_error.label.failure",
};

/// Returns the locale keys for `CatalogPickerLabels`.
#[must_use]
pub const fn catalog_picker_label_keys() -> &'static CatalogPickerLabelKeys {
    &CATALOG_PICKER_LABELS
}

/// Returns the locale keys for `ReadOnlyStateLabels`.
#[must_use]
pub const fn readonly_state_label_keys() -> &'static ReadOnlyStateLabelKeys {
    &READONLY_STATE_LABELS
}

/// Returns the locale keys for `ActionErrorLabels`.
#[must_use]
pub const fn action_error_label_keys() -> &'static ActionErrorLabelKeys {
    &ACTION_ERROR_LABELS
}

/// Returns the locale key explaining why a catalog candidate is unknown.
#[must_use]
pub const fn catalog_candidate_unknown_key(reason: CandidateUnknownReason) -> &'static str {
    match reason {
        CandidateUnknownReason::MissingMetadata => {
            "editor.picker.candidate.unknown.missing_metadata"
        }
        CandidateUnknownReason::MissingName => "editor.picker.candidate.unknown.missing_name",
        CandidateUnknownReason::UnknownVersion => "editor.picker.candidate.unknown.unknown_version",
        CandidateUnknownReason::UnresolvedIdentity => {
            "editor.picker.candidate.unknown.unresolved_identity"
        }
    }
}

/// Returns the locale key for an empty catalog directory or a query with no matches.
#[must_use]
pub const fn catalog_empty_state_key(state: CatalogEmptyState) -> &'static str {
    match state {
        CatalogEmptyState::Directory => "editor.picker.empty_directory",
        CatalogEmptyState::NoMatches => "editor.picker.empty_no_matches",
    }
}

/// Returns the locale key for a catalog query failure.
#[must_use]
pub const fn catalog_query_error_key(error: &CatalogQueryError) -> &'static str {
    match error {
        CatalogQueryError::Unavailable => "editor.picker.query.unavailable",
        CatalogQueryError::Failed => "editor.picker.query.failed",
        CatalogQueryError::Decode => "editor.picker.query.decode",
        CatalogQueryError::Cancelled => "editor.picker.query.cancelled",
    }
}

/// Returns the label key for a read-only/unknown/evidence state.
#[must_use]
pub const fn readonly_state_label_key(state: &ReadOnlyState) -> &'static str {
    match state {
        ReadOnlyState::Editable => READONLY_STATE_LABELS.editable,
        ReadOnlyState::ReadOnly { .. } => READONLY_STATE_LABELS.read_only,
        ReadOnlyState::Unknown { .. } => READONLY_STATE_LABELS.unknown,
        ReadOnlyState::EvidenceRequired { .. } => READONLY_STATE_LABELS.evidence_required,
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

/// Returns the reason key for a field awaiting write evidence.
#[must_use]
pub const fn evidence_reason_key(reason: &EvidenceReason) -> &'static str {
    match reason {
        EvidenceReason::FormatProfile { .. } => "editor.readonly.evidence.format_profile",
        EvidenceReason::Scope { .. } => "editor.readonly.evidence.scope",
        EvidenceReason::Field { .. } => "editor.readonly.evidence.field",
        EvidenceReason::Catalog { .. } => "editor.readonly.evidence.catalog",
        EvidenceReason::ReadBack { .. } => "editor.readonly.evidence.read_back",
    }
}

/// Returns the label key for an action error class.
#[must_use]
pub const fn action_error_kind_key(kind: ActionErrorKind) -> &'static str {
    match kind {
        ActionErrorKind::Stale => ACTION_ERROR_LABELS.stale,
        ActionErrorKind::Capability => ACTION_ERROR_LABELS.capability,
        ActionErrorKind::Validation => ACTION_ERROR_LABELS.validation,
        ActionErrorKind::Busy => ACTION_ERROR_LABELS.busy,
        ActionErrorKind::DraftsUnsettled => ACTION_ERROR_LABELS.drafts_unsettled,
        ActionErrorKind::Composing => ACTION_ERROR_LABELS.composing,
        ActionErrorKind::CatalogUnavailable => ACTION_ERROR_LABELS.catalog_unavailable,
        ActionErrorKind::QueryStale => ACTION_ERROR_LABELS.query_stale,
        ActionErrorKind::CodecReadBack
        | ActionErrorKind::Integrity
        | ActionErrorKind::Persistence
        | ActionErrorKind::ExternalChange => ACTION_ERROR_LABELS.failure,
    }
}

/// Returns the label key for a typed action error.
#[must_use]
pub const fn action_error_kind_key_for(error: &ActionError) -> &'static str {
    action_error_kind_key(error.kind())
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
