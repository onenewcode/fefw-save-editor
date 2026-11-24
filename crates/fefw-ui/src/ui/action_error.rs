//! Typed action failures and their shared presentation.
//!
//! Action errors retain the machine-readable cause and the context needed to recover.  Feature
//! panes can keep the original draft while choosing a recovery affordance from [`ActionError`]
//! instead of parsing a display string.

use std::rc::Rc;

use nsh_core::prelude::*;

use super::readonly_state::{apply_placeholders, localized_readonly_detail, readonly_placeholders};
use crate::theme::{colors, spacing};
use crate::ui::{EvidenceReason, ReadOnlyReason, ReadOnlyState, StateTone, UnknownReason};

/// A request or worker token carried by an action error.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ActionRequestId(pub u64);

impl ActionRequestId {
    pub const fn new(value: u64) -> Self {
        Self(value)
    }

    pub const fn get(self) -> u64 {
        self.0
    }
}

/// The stale identity that prevented an action from being applied.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StaleReason {
    TargetGone,
    BindingChanged,
    RevisionConflict,
    PlanExpired,
    CompletionFromPreviousSession,
}

/// Structured stale-action context.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StaleAction {
    pub reason: StaleReason,
    pub request_id: ActionRequestId,
    pub expected_revision: Option<u64>,
    pub actual_revision: Option<u64>,
}

/// Structured capability context.  The state carries the exact reason shown beside the value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CapabilityAction {
    pub state: ReadOnlyState,
    pub action: String,
    pub subject: String,
}

/// Validation causes are kept separate from stale and capability failures.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ValidationReason {
    InvalidFormat,
    Empty,
    OutOfRange { minimum: String, maximum: String },
    Capacity { requested: usize, available: usize },
    IncompatibleEntity,
    Duplicate,
}

/// Structured validation context.  `raw_input` is retained so the caller can keep the draft.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValidationAction {
    pub field: String,
    pub raw_input: String,
    pub reason: ValidationReason,
}

/// A busy action that another request currently owns.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BusyAction {
    pub request_id: ActionRequestId,
}

/// Typed failure categories shared by feature actions and worker completions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ActionError {
    Stale(StaleAction),
    Capability(CapabilityAction),
    Validation(ValidationAction),
    Busy(BusyAction),
    /// One or more raw drafts must be settled before this command can run.
    DraftsUnsettled {
        owners: usize,
    },
    /// An IME composition is still in progress.
    Composing,
    /// The selected catalog is unavailable for this request.
    CatalogUnavailable {
        snapshot: Option<u64>,
    },
    /// An async result belongs to an older query generation.
    QueryStale {
        generation: u64,
    },
    /// The codec rejected the candidate after a read-back check.
    CodecReadBack {
        stage: String,
        detail: String,
    },
    /// The candidate would violate an integrity invariant.
    Integrity {
        detail: String,
    },
    /// The atomic persistence operation failed before the result was accepted.
    Persistence {
        transaction_id: Option<ActionRequestId>,
        detail: String,
    },
    /// The source file changed while a command was running.
    ExternalChange {
        subject: String,
    },
}

/// A stable class used by a view to choose a label and recovery affordance.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActionErrorKind {
    Stale,
    Capability,
    Validation,
    Busy,
    DraftsUnsettled,
    Composing,
    CatalogUnavailable,
    QueryStale,
    CodecReadBack,
    Integrity,
    Persistence,
    ExternalChange,
}

/// Recovery action suggested by a typed error.  It is intentionally not inferred from text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActionRecovery {
    Refresh,
    KeepDraft,
    Retry,
    SettleDrafts,
    Wait,
    Inspect,
}

impl ActionError {
    pub const fn kind(&self) -> ActionErrorKind {
        match self {
            Self::Stale(_) => ActionErrorKind::Stale,
            Self::Capability(_) => ActionErrorKind::Capability,
            Self::Validation(_) => ActionErrorKind::Validation,
            Self::Busy(_) => ActionErrorKind::Busy,
            Self::DraftsUnsettled { .. } => ActionErrorKind::DraftsUnsettled,
            Self::Composing => ActionErrorKind::Composing,
            Self::CatalogUnavailable { .. } => ActionErrorKind::CatalogUnavailable,
            Self::QueryStale { .. } => ActionErrorKind::QueryStale,
            Self::CodecReadBack { .. } => ActionErrorKind::CodecReadBack,
            Self::Integrity { .. } => ActionErrorKind::Integrity,
            Self::Persistence { .. } => ActionErrorKind::Persistence,
            Self::ExternalChange { .. } => ActionErrorKind::ExternalChange,
        }
    }

    /// Returns the action a view may expose without inspecting display text.
    pub const fn recovery(&self) -> ActionRecovery {
        match self {
            Self::Stale(_) | Self::QueryStale { .. } => ActionRecovery::Refresh,
            Self::Capability(_) | Self::Validation(_) => ActionRecovery::KeepDraft,
            Self::Busy(_) => ActionRecovery::Wait,
            Self::DraftsUnsettled { .. } | Self::Composing => ActionRecovery::SettleDrafts,
            Self::CatalogUnavailable { .. } => ActionRecovery::Retry,
            Self::CodecReadBack { .. }
            | Self::Integrity { .. }
            | Self::Persistence { .. }
            | Self::ExternalChange { .. } => ActionRecovery::Inspect,
        }
    }

    /// Errors do not erase a draft or a working copy.  This is explicit for callers that need to
    /// retain a field's raw text after a rejected action.
    pub const fn preserves_draft(&self) -> bool {
        true
    }

    /// Returns a semantic tone for the error row.
    pub const fn tone(&self) -> StateTone {
        match self {
            Self::Validation(_)
            | Self::CodecReadBack { .. }
            | Self::Integrity { .. }
            | Self::Persistence { .. }
            | Self::ExternalChange { .. } => StateTone::Error,
            Self::Capability(_) | Self::CatalogUnavailable { .. } => StateTone::Warning,
            Self::Stale(_) | Self::QueryStale { .. } => StateTone::Warning,
            Self::Busy(_) | Self::DraftsUnsettled { .. } | Self::Composing => StateTone::Info,
        }
    }

    /// Formats the typed context for a human-readable adjacent message.
    pub fn detail(&self) -> String {
        match self {
            Self::Stale(stale) => match stale.reason {
                StaleReason::TargetGone => "The selected target no longer exists".to_owned(),
                StaleReason::BindingChanged => "The selected target changed".to_owned(),
                StaleReason::RevisionConflict => {
                    "The target changed; refresh and preview again".to_owned()
                }
                StaleReason::PlanExpired => "The preview expired; create a new preview".to_owned(),
                StaleReason::CompletionFromPreviousSession => {
                    "A result from a previous session was ignored".to_owned()
                }
            },
            Self::Capability(capability) => capability.state.detail(),
            Self::Validation(validation) => match &validation.reason {
                ValidationReason::InvalidFormat => {
                    format!("{} is not a valid value", validation.field)
                }
                ValidationReason::Empty => format!("{} cannot be empty", validation.field),
                ValidationReason::OutOfRange { minimum, maximum } => format!(
                    "{} must be between {minimum} and {maximum}",
                    validation.field
                ),
                ValidationReason::Capacity {
                    requested,
                    available,
                } => format!(
                    "{} needs {requested} slots, but only {available} are available",
                    validation.field
                ),
                ValidationReason::IncompatibleEntity => {
                    format!("{} is not compatible with this target", validation.field)
                }
                ValidationReason::Duplicate => format!("{} is already present", validation.field),
            },
            Self::Busy(busy) => format!(
                "Another action is in progress (request {})",
                busy.request_id.0
            ),
            Self::DraftsUnsettled { owners } => {
                format!(
                    "Settle drafts in {owners} field{} before continuing",
                    if *owners == 1 { "" } else { "s" }
                )
            }
            Self::Composing => "Finish the current input composition before applying".to_owned(),
            Self::CatalogUnavailable { .. } => "The catalog is unavailable; try again".to_owned(),
            Self::QueryStale { .. } => "The search changed; choose a current result".to_owned(),
            Self::CodecReadBack { stage, detail } => {
                format!("Read-back failed during {stage}: {detail}")
            }
            Self::Integrity { detail } => format!("The integrity check failed: {detail}"),
            Self::Persistence { detail, .. } => format!("The change was not saved: {detail}"),
            Self::ExternalChange { subject } => {
                format!("{subject} changed outside this editor")
            }
        }
    }
}

/// Localized labels for the error category.  Details stay typed and are supplied by the owner.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActionErrorLabels {
    pub stale: String,
    pub capability: String,
    pub validation: String,
    pub busy: String,
    pub drafts_unsettled: String,
    pub composing: String,
    pub catalog_unavailable: String,
    pub query_stale: String,
    pub failure: String,
}

impl Default for ActionErrorLabels {
    fn default() -> Self {
        Self {
            stale: "Refresh required".to_owned(),
            capability: "Unavailable".to_owned(),
            validation: "Check the value".to_owned(),
            busy: "Busy".to_owned(),
            drafts_unsettled: "Unsettled input".to_owned(),
            composing: "Input in progress".to_owned(),
            catalog_unavailable: "Catalog unavailable".to_owned(),
            query_stale: "Search changed".to_owned(),
            failure: "Action failed".to_owned(),
        }
    }
}

fn error_label(error: &ActionError, labels: &ActionErrorLabels) -> String {
    match error.kind() {
        ActionErrorKind::Stale => labels.stale.clone(),
        ActionErrorKind::Capability => labels.capability.clone(),
        ActionErrorKind::Validation => labels.validation.clone(),
        ActionErrorKind::Busy => labels.busy.clone(),
        ActionErrorKind::DraftsUnsettled => labels.drafts_unsettled.clone(),
        ActionErrorKind::Composing => labels.composing.clone(),
        ActionErrorKind::CatalogUnavailable => labels.catalog_unavailable.clone(),
        ActionErrorKind::QueryStale => labels.query_stale.clone(),
        ActionErrorKind::CodecReadBack
        | ActionErrorKind::Integrity
        | ActionErrorKind::Persistence
        | ActionErrorKind::ExternalChange => labels.failure.clone(),
    }
}

fn error_color(tone: StateTone) -> AdaptiveColor {
    match tone {
        StateTone::Neutral => colors::TEXT_SECONDARY,
        StateTone::Info => colors::STATUS_INFO,
        StateTone::Warning => colors::STATUS_WARNING,
        StateTone::Error => colors::STATUS_ERROR,
    }
}

/// Caller-owned translation adapter for typed action-error detail text.
///
/// A composition root can forward registered keys to `UiI18n::t`; the UI model never retains an
/// i18n engine. Returning `None` keeps the current typed fallback text.
pub type ActionErrorLocalizer = dyn Fn(&str) -> Option<String>;

fn action_error_detail_key(error: &ActionError) -> &'static str {
    match error {
        ActionError::Stale(stale) => match stale.reason {
            StaleReason::TargetGone => "editor.action_error.stale.target_gone",
            StaleReason::BindingChanged => "editor.action_error.stale.binding_changed",
            StaleReason::RevisionConflict => "editor.action_error.stale.revision_conflict",
            StaleReason::PlanExpired => "editor.action_error.stale.plan_expired",
            StaleReason::CompletionFromPreviousSession => {
                "editor.action_error.stale.completion_from_previous_session"
            }
        },
        ActionError::Capability(capability) => match &capability.state {
            ReadOnlyState::Editable => "editor.readonly.editable",
            ReadOnlyState::ReadOnly { reason } => match reason {
                ReadOnlyReason::Protected { .. } => "editor.readonly.reason.protected",
                ReadOnlyReason::UnsupportedFormat { format } => {
                    if format.is_some() {
                        "editor.readonly.reason.unsupported_format"
                    } else {
                        "editor.readonly.reason.unsupported_format_unknown"
                    }
                }
                ReadOnlyReason::Capability { .. } => "editor.readonly.reason.capability",
                ReadOnlyReason::Busy { .. } => "editor.readonly.reason.busy",
                ReadOnlyReason::ExternalChange { .. } => "editor.readonly.reason.external_change",
            },
            ReadOnlyState::Unknown { reason } => match reason {
                UnknownReason::UnrecognizedFormat => {
                    "editor.readonly.unknown_reason.unrecognized_format"
                }
                UnknownReason::MissingMetadata { .. } => {
                    "editor.readonly.unknown_reason.missing_metadata"
                }
                UnknownReason::UnknownValue { .. } => {
                    "editor.readonly.unknown_reason.unknown_value"
                }
                UnknownReason::MissingCatalog { language } => {
                    if language.is_some() {
                        "editor.readonly.unknown_reason.missing_catalog"
                    } else {
                        "editor.readonly.unknown_reason.missing_catalog_unknown"
                    }
                }
            },
            ReadOnlyState::EvidenceRequired { reason } => match reason {
                EvidenceReason::FormatProfile { .. } => "editor.readonly.evidence.format_profile",
                EvidenceReason::Scope { .. } => "editor.readonly.evidence.scope",
                EvidenceReason::Field { .. } => "editor.readonly.evidence.field",
                EvidenceReason::Catalog { .. } => "editor.readonly.evidence.catalog",
                EvidenceReason::ReadBack { .. } => "editor.readonly.evidence.read_back",
            },
        },
        ActionError::Validation(validation) => match &validation.reason {
            ValidationReason::InvalidFormat => "editor.action_error.validation.invalid_format",
            ValidationReason::Empty => "editor.action_error.validation.empty",
            ValidationReason::OutOfRange { .. } => "editor.action_error.validation.out_of_range",
            ValidationReason::Capacity { .. } => "editor.action_error.validation.capacity",
            ValidationReason::IncompatibleEntity => {
                "editor.action_error.validation.incompatible_entity"
            }
            ValidationReason::Duplicate => "editor.action_error.validation.duplicate",
        },
        ActionError::Busy(_) => "editor.action_error.busy",
        ActionError::DraftsUnsettled { owners } => {
            if *owners == 1 {
                "editor.action_error.drafts_unsettled_one"
            } else {
                "editor.action_error.drafts_unsettled"
            }
        }
        ActionError::Composing => "editor.action_error.composing",
        ActionError::CatalogUnavailable { .. } => "editor.action_error.catalog_unavailable",
        ActionError::QueryStale { .. } => "editor.action_error.query_stale",
        ActionError::CodecReadBack { .. } => "editor.action_error.codec_read_back",
        ActionError::Integrity { .. } => "editor.action_error.integrity",
        ActionError::Persistence { .. } => "editor.action_error.persistence",
        ActionError::ExternalChange { .. } => "editor.action_error.external_change",
    }
}

fn action_error_placeholders(error: &ActionError) -> Vec<(&'static str, String)> {
    match error {
        ActionError::Capability(capability) => readonly_placeholders(&capability.state),
        ActionError::Validation(validation) => match &validation.reason {
            ValidationReason::InvalidFormat
            | ValidationReason::Empty
            | ValidationReason::IncompatibleEntity
            | ValidationReason::Duplicate => {
                vec![("field", validation.field.clone())]
            }
            ValidationReason::OutOfRange { minimum, maximum } => vec![
                ("field", validation.field.clone()),
                ("minimum", minimum.clone()),
                ("maximum", maximum.clone()),
            ],
            ValidationReason::Capacity {
                requested,
                available,
            } => vec![
                ("field", validation.field.clone()),
                ("requested", requested.to_string()),
                ("available", available.to_string()),
            ],
        },
        ActionError::Busy(busy) => vec![("request_id", busy.request_id.0.to_string())],
        ActionError::DraftsUnsettled { owners } => vec![("owners", owners.to_string())],
        ActionError::CodecReadBack { stage, detail } => {
            vec![("stage", stage.clone()), ("detail", detail.clone())]
        }
        ActionError::Integrity { detail } | ActionError::Persistence { detail, .. } => {
            vec![("detail", detail.clone())]
        }
        ActionError::ExternalChange { subject } => vec![("subject", subject.clone())],
        ActionError::Stale(_)
        | ActionError::Composing
        | ActionError::CatalogUnavailable { .. }
        | ActionError::QueryStale { .. } => Vec::new(),
    }
}

/// Resolves localized action-error detail with the current typed fallback.
pub fn action_error_detail(
    error: &ActionError,
    localizer: Option<&ActionErrorLocalizer>,
) -> String {
    let Some(translate) = localizer else {
        return error.detail();
    };
    if let ActionError::Capability(capability) = error
        && let Some(detail) = localized_readonly_detail(&capability.state, translate)
    {
        return detail;
    }
    let Some(template) = translate(action_error_detail_key(error)) else {
        return error.detail();
    };
    apply_placeholders(&template, &action_error_placeholders(error))
}

/// Renders one typed action error beside the action that failed.
pub fn ui_action_error(error: ActionError, labels: ActionErrorLabels) -> impl IntoElement {
    ui_action_error_with_localizer(error, labels, None)
}

/// Renders one error row whose detail text comes from a caller-owned translator.
pub fn ui_action_error_with_localizer(
    error: ActionError,
    labels: ActionErrorLabels,
    localizer: Option<Rc<ActionErrorLocalizer>>,
) -> impl IntoElement {
    let label = error_label(&error, &labels);
    let detail = action_error_detail(&error, localizer.as_deref());
    let foreground = error_color(error.tone());
    view()
        .flex_row()
        .items_start()
        .gap(px(spacing::CONTROL_GAP))
        .w_full()
        .p(px(spacing::ROW_INSET))
        .rounded_md()
        .border(px(1.0))
        .border_color(foreground)
        .bg(colors::BG_CARD_SUBTLE)
        .role(AccessibilityRole::Alert)
        .label(label.clone())
        .child(
            text(label)
                .text_xs()
                .font_weight(FontWeight::BOLD)
                .text_color(foreground),
        )
        .child(text(detail).text_xs().text_color(colors::TEXT_SECONDARY))
        .into_element()
}

/// Reactive error row.  `None` removes the row without rebuilding the surrounding form.
pub fn ui_action_error_signal(
    error: Signal<Option<ActionError>>,
    labels: ActionErrorLabels,
) -> impl IntoElement {
    when(
        move || error.get().is_some(),
        move || ui_action_error(error.get().expect("error is present"), labels.clone()),
    )
}

/// Reactive error row with a caller-owned translator.
pub fn ui_action_error_signal_with_localizer(
    error: Signal<Option<ActionError>>,
    labels: ActionErrorLabels,
    localizer: Option<Rc<ActionErrorLocalizer>>,
) -> impl IntoElement {
    when(
        move || error.get().is_some(),
        move || {
            ui_action_error_with_localizer(
                error.get().expect("error is present"),
                labels.clone(),
                localizer.clone(),
            )
        },
    )
}
