//! Shared read-only and evidence-gated state presentation.
//!
//! The state is deliberately independent from a save aggregate.  Readers can keep displaying
//! the value they have while the owning application decides whether a write capability exists.

use std::rc::Rc;

use nsh_core::prelude::*;

use crate::theme::{colors, spacing};

/// A typed reason for a value that can be inspected but cannot be edited.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReadOnlyReason {
    /// The file or scope is protected by the format or the host application.
    Protected { subject: String },
    /// The selected format is not supported by the editor.
    UnsupportedFormat { format: Option<String> },
    /// The requested action is not part of the current capability profile.
    Capability { action: String, subject: String },
    /// Another operation currently owns the write path.
    Busy { request_id: u64 },
    /// An external change invalidated the editable working copy.
    ExternalChange { subject: String },
}

/// A typed reason for data that is present but cannot be interpreted safely.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UnknownReason {
    /// The file or scope could not be identified.
    UnrecognizedFormat,
    /// Required catalog metadata is absent.
    MissingMetadata { subject: String },
    /// The value has no known semantic mapping.
    UnknownValue { subject: String },
    /// The matching catalog archive is not available.
    MissingCatalog { language: Option<String> },
}

/// A typed reason for a field whose write eligibility needs more evidence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EvidenceReason {
    /// The format profile has not been verified for this build.
    FormatProfile { subject: String },
    /// The storage scope has not been verified.
    Scope { subject: String },
    /// The field encoding has not passed a read-back check.
    Field { subject: String },
    /// Catalog metadata needs a source or version fingerprint.
    Catalog { subject: String },
    /// A previous candidate needs an independent read-back result.
    ReadBack { subject: String },
}

/// A capability state shared by fields, targets, catalog candidates and actions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReadOnlyState {
    /// The owner has verified the capability and may offer an action.
    Editable,
    /// A value remains visible, but the requested write is blocked.
    ReadOnly { reason: ReadOnlyReason },
    /// The value is retained for inspection without assigning semantics to it.
    Unknown { reason: UnknownReason },
    /// The value is known enough to display, but evidence is required before writing.
    EvidenceRequired { reason: EvidenceReason },
}

/// Visual emphasis for a capability state.  The label and reason always accompany the color.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StateTone {
    Neutral,
    Info,
    Warning,
    Error,
}

impl ReadOnlyState {
    /// Returns whether a write action may be offered for this state.
    pub const fn is_editable(&self) -> bool {
        matches!(self, Self::Editable)
    }

    /// Returns whether the state should disable a write action.
    pub const fn is_blocked(&self) -> bool {
        !self.is_editable()
    }

    /// Returns the semantic tone used by the shared state row.
    pub const fn tone(&self) -> StateTone {
        match self {
            Self::Editable => StateTone::Neutral,
            Self::ReadOnly { .. } => StateTone::Warning,
            Self::Unknown { .. } => StateTone::Info,
            Self::EvidenceRequired { .. } => StateTone::Warning,
        }
    }

    /// Returns a short, stable state name suitable for an accessible label.
    pub const fn title(&self) -> &'static str {
        match self {
            Self::Editable => "Editable",
            Self::ReadOnly { .. } => "Read-only",
            Self::Unknown { .. } => "Unknown",
            Self::EvidenceRequired { .. } => "Evidence required",
        }
    }

    /// Returns a typed, human-readable explanation without requiring callers to inspect text.
    pub fn detail(&self) -> String {
        match self {
            Self::Editable => String::new(),
            Self::ReadOnly { reason } => match reason {
                ReadOnlyReason::Protected { subject } => {
                    format!("{subject} is protected")
                }
                ReadOnlyReason::UnsupportedFormat { format } => format.as_deref().map_or_else(
                    || "The format is unsupported".to_owned(),
                    |value| format!("Format {value} is unsupported"),
                ),
                ReadOnlyReason::Capability { action, subject } => {
                    format!("{action} is unavailable for {subject}")
                }
                ReadOnlyReason::Busy { request_id } => {
                    format!("Another operation is in progress (request {request_id})")
                }
                ReadOnlyReason::ExternalChange { subject } => {
                    format!("{subject} changed outside this editor")
                }
            },
            Self::Unknown { reason } => match reason {
                UnknownReason::UnrecognizedFormat => {
                    "The format could not be identified".to_owned()
                }
                UnknownReason::MissingMetadata { subject } => {
                    format!("Metadata for {subject} is unavailable")
                }
                UnknownReason::UnknownValue { subject } => {
                    format!("The value for {subject} has no known meaning")
                }
                UnknownReason::MissingCatalog { language } => language.as_deref().map_or_else(
                    || "The matching catalog is unavailable".to_owned(),
                    |value| format!("The {value} catalog is unavailable"),
                ),
            },
            Self::EvidenceRequired { reason } => match reason {
                EvidenceReason::FormatProfile { subject } => {
                    format!("Evidence is required for {subject}'s format profile")
                }
                EvidenceReason::Scope { subject } => {
                    format!("Evidence is required for the {subject} scope")
                }
                EvidenceReason::Field { subject } => {
                    format!("Read-back evidence is required for {subject}")
                }
                EvidenceReason::Catalog { subject } => {
                    format!("Catalog evidence is required for {subject}")
                }
                EvidenceReason::ReadBack { subject } => {
                    format!("A read-back check is required for {subject}")
                }
            },
        }
    }
}

/// Caller-owned translation adapter for typed read-only reason states.
///
/// A composition root can forward registered keys to `UiI18n::t`; the UI model never retains an
/// i18n engine. Returning `None` keeps the current typed fallback text.
pub type ReadOnlyStateLocalizer = dyn Fn(&str) -> Option<String>;

/// Replaces named `{placeholders}` in a translated template.
///
/// The localizer owns translation, while the typed state owns the values. Keeping the
/// substitution here prevents callers from formatting user data into the locale string before
/// translation and keeps unknown placeholders from leaking into the rendered detail.
pub(crate) fn apply_placeholders(template: &str, values: &[(&str, String)]) -> String {
    let mut result = template.to_owned();
    for (name, value) in values {
        result = result.replace(&format!("{{{name}}}"), value);
    }
    result
}

fn readonly_title_key(state: &ReadOnlyState) -> &'static str {
    match state {
        ReadOnlyState::Editable => "editor.readonly.editable",
        ReadOnlyState::ReadOnly { .. } => "editor.readonly.read_only",
        ReadOnlyState::Unknown { .. } => "editor.readonly.unknown",
        ReadOnlyState::EvidenceRequired { .. } => "editor.readonly.evidence_required",
    }
}

fn readonly_detail_key(state: &ReadOnlyState) -> &'static str {
    match state {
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
            UnknownReason::UnknownValue { .. } => "editor.readonly.unknown_reason.unknown_value",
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
    }
}

pub(crate) fn readonly_placeholders(state: &ReadOnlyState) -> Vec<(&'static str, String)> {
    match state {
        ReadOnlyState::Editable => Vec::new(),
        ReadOnlyState::ReadOnly { reason } => match reason {
            ReadOnlyReason::Protected { subject } => vec![("subject", subject.clone())],
            ReadOnlyReason::UnsupportedFormat { format } => format
                .as_ref()
                .map(|value| vec![("format", value.clone())])
                .unwrap_or_default(),
            ReadOnlyReason::Capability { action, subject } => {
                vec![("action", action.clone()), ("subject", subject.clone())]
            }
            ReadOnlyReason::Busy { request_id } => {
                vec![("request_id", request_id.to_string())]
            }
            ReadOnlyReason::ExternalChange { subject } => vec![("subject", subject.clone())],
        },
        ReadOnlyState::Unknown { reason } => match reason {
            UnknownReason::UnrecognizedFormat => Vec::new(),
            UnknownReason::MissingMetadata { subject }
            | UnknownReason::UnknownValue { subject } => {
                vec![("subject", subject.clone())]
            }
            UnknownReason::MissingCatalog { language } => language
                .as_ref()
                .map(|value| vec![("language", value.clone())])
                .unwrap_or_default(),
        },
        ReadOnlyState::EvidenceRequired { reason } => {
            let subject = match reason {
                EvidenceReason::FormatProfile { subject }
                | EvidenceReason::Scope { subject }
                | EvidenceReason::Field { subject }
                | EvidenceReason::Catalog { subject }
                | EvidenceReason::ReadBack { subject } => subject,
            };
            vec![("subject", subject.clone())]
        }
    }
}

/// Resolves a localized detail template and substitutes the typed state's values.
pub(crate) fn localized_readonly_detail(
    state: &ReadOnlyState,
    translate: &dyn Fn(&str) -> Option<String>,
) -> Option<String> {
    let template = translate(readonly_detail_key(state))?;
    Some(apply_placeholders(&template, &readonly_placeholders(state)))
}

/// Resolves a localized state title with a typed fallback.
pub fn readonly_state_title(
    state: &ReadOnlyState,
    labels: &ReadOnlyStateLabels,
    localizer: Option<&ReadOnlyStateLocalizer>,
) -> String {
    localizer
        .and_then(|translate| translate(readonly_title_key(state)))
        .unwrap_or_else(|| state_label(state, labels))
}

/// Resolves localized detail text with the current typed English fallback.
pub fn readonly_state_detail(
    state: &ReadOnlyState,
    localizer: Option<&ReadOnlyStateLocalizer>,
) -> String {
    localizer
        .and_then(|translate| localized_readonly_detail(state, translate))
        .unwrap_or_else(|| state.detail())
}

/// Localized labels supplied by the owning feature or locale adapter.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReadOnlyStateLabels {
    pub editable: String,
    pub read_only: String,
    pub unknown: String,
    pub evidence_required: String,
}

impl Default for ReadOnlyStateLabels {
    fn default() -> Self {
        Self {
            editable: "Editable".to_owned(),
            read_only: "Read-only".to_owned(),
            unknown: "Unknown".to_owned(),
            evidence_required: "Evidence required".to_owned(),
        }
    }
}

fn state_label(state: &ReadOnlyState, labels: &ReadOnlyStateLabels) -> String {
    match state {
        ReadOnlyState::Editable => labels.editable.clone(),
        ReadOnlyState::ReadOnly { .. } => labels.read_only.clone(),
        ReadOnlyState::Unknown { .. } => labels.unknown.clone(),
        ReadOnlyState::EvidenceRequired { .. } => labels.evidence_required.clone(),
    }
}

fn state_color(tone: StateTone) -> (AdaptiveColor, AdaptiveColor) {
    match tone {
        StateTone::Neutral => (colors::TEXT_SECONDARY, colors::BORDER_DEFAULT),
        StateTone::Info => (colors::STATUS_INFO, colors::STATUS_INFO),
        StateTone::Warning => (colors::STATUS_WARNING, colors::STATUS_WARNING),
        StateTone::Error => (colors::STATUS_ERROR, colors::STATUS_ERROR),
    }
}

/// Renders a compact state row with readable text and a semantic boundary.
pub fn ui_readonly_state(state: ReadOnlyState, labels: ReadOnlyStateLabels) -> impl IntoElement {
    ui_readonly_state_with_localizer(state, labels, None)
}

/// Renders a state row whose title and reason text come from a caller-owned translator.
pub fn ui_readonly_state_with_localizer(
    state: ReadOnlyState,
    labels: ReadOnlyStateLabels,
    localizer: Option<Rc<ReadOnlyStateLocalizer>>,
) -> impl IntoElement {
    if state.is_editable() {
        return view().into_element();
    }
    let (foreground, boundary) = state_color(state.tone());
    let title = readonly_state_title(&state, &labels, localizer.as_deref());
    let detail = readonly_state_detail(&state, localizer.as_deref());
    view()
        .flex_row()
        .items_start()
        .flex_wrap()
        .gap(px(spacing::CONTROL_GAP))
        .w_full()
        .p(px(spacing::ROW_INSET))
        .rounded_md()
        .border(px(1.0))
        .border_color(boundary)
        .bg(colors::BG_CARD_SUBTLE)
        .role(AccessibilityRole::Summary)
        .label(title.clone())
        .child(
            text(title)
                .text_xs()
                .font_weight(FontWeight::BOLD)
                .text_color(foreground),
        )
        .child(
            text(detail)
                .flex_1()
                .min_w(px(0.0))
                .text_xs()
                .text_color(colors::TEXT_SECONDARY),
        )
        .into_element()
}

/// Reactive form for callers whose capability state changes while the pane remains mounted.
pub fn ui_readonly_state_signal(
    state: Signal<ReadOnlyState>,
    labels: ReadOnlyStateLabels,
) -> impl IntoElement {
    dynamic(move || ui_readonly_state(state.get(), labels.clone()))
}

/// Reactive form with a caller-owned translator.
pub fn ui_readonly_state_signal_with_localizer(
    state: Signal<ReadOnlyState>,
    labels: ReadOnlyStateLabels,
    localizer: Option<Rc<ReadOnlyStateLocalizer>>,
) -> impl IntoElement {
    dynamic(move || {
        ui_readonly_state_with_localizer(state.get(), labels.clone(), localizer.clone())
    })
}
