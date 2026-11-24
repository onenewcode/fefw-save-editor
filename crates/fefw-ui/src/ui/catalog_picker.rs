//! A save-agnostic catalog picker shell.
//!
//! The picker owns presentation state only.  A feature supplies a typed request, starts a
//! catalog query, and receives an explicit confirmation after the user chooses a candidate and
//! activates the primary action.  Request, target, catalog snapshot and query generation are
//! checked together so delayed work cannot retarget a new row or file.

use std::rc::Rc;

use nsh_base::input;
use nsh_core::AccessibilityCurrent;
use nsh_core::keymap::When;
use nsh_core::prelude::*;

use crate::theme::{colors, spacing};
use crate::ui::{ButtonSize, ButtonVariant, ui_button};

/// A typed request identity.  It is intentionally opaque to the picker and owned by the caller.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct PickerRequestId(pub u64);

impl PickerRequestId {
    pub const fn new(value: u64) -> Self {
        Self(value)
    }

    pub const fn get(self) -> u64 {
        self.0
    }
}

/// A typed catalog revision used to reject results from a different rule set.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct CatalogSnapshotId(pub u64);

impl CatalogSnapshotId {
    pub const fn new(value: u64) -> Self {
        Self(value)
    }

    pub const fn get(self) -> u64 {
        self.0
    }
}

/// Monotonic identity for one query issued by a picker.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct QueryGeneration(pub u64);

impl QueryGeneration {
    pub const fn initial() -> Self {
        Self(0)
    }

    pub const fn next(self) -> Self {
        Self(self.0.saturating_add(1))
    }

    pub const fn get(self) -> u64 {
        self.0
    }
}

/// Identity of the control that opened the picker.  The owning pane maps it back to an
/// `ElementRef` after dismissal.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct PickerTriggerId(pub u64);

impl PickerTriggerId {
    pub const fn new(value: u64) -> Self {
        Self(value)
    }
}

/// Full identity carried by every query and confirmation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PickerRequest<Binding, Target> {
    pub request_id: PickerRequestId,
    pub binding: Binding,
    pub target: Target,
    pub catalog_snapshot: CatalogSnapshotId,
}

impl<Binding, Target> PickerRequest<Binding, Target> {
    pub fn new(
        request_id: PickerRequestId,
        binding: Binding,
        target: Target,
        catalog_snapshot: CatalogSnapshotId,
    ) -> Self {
        Self {
            request_id,
            binding,
            target,
            catalog_snapshot,
        }
    }
}

/// Why a candidate remains visible without being granted semantics.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CandidateUnknownReason {
    MissingMetadata,
    MissingName,
    UnknownVersion,
    UnresolvedIdentity,
}

/// Availability is data, not a visual-only disabled flag.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CandidateAvailability {
    Available,
    Disabled,
    Unknown(CandidateUnknownReason),
}

impl CandidateAvailability {
    pub const fn is_available(&self) -> bool {
        matches!(self, Self::Available)
    }

    pub const fn is_disabled(&self) -> bool {
        matches!(self, Self::Disabled)
    }

    pub const fn is_unknown(&self) -> bool {
        matches!(self, Self::Unknown(_))
    }

    pub fn detail(&self) -> &'static str {
        match self {
            Self::Available => "Available",
            Self::Disabled => "This candidate cannot be selected",
            Self::Unknown(CandidateUnknownReason::MissingMetadata) => "Metadata is unavailable",
            Self::Unknown(CandidateUnknownReason::MissingName) => "A display name is unavailable",
            Self::Unknown(CandidateUnknownReason::UnknownVersion) => {
                "The candidate version is unknown"
            }
            Self::Unknown(CandidateUnknownReason::UnresolvedIdentity) => {
                "The candidate identity could not be resolved"
            }
        }
    }
}

/// One directory candidate.  `stable_key` is used only as a list key.  The typed `id` is what a
/// feature sends to its application command.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CatalogCandidate<Id> {
    pub id: Id,
    pub stable_key: String,
    pub label: String,
    pub secondary_label: Option<String>,
    pub availability: CandidateAvailability,
}

impl<Id> CatalogCandidate<Id> {
    pub fn new(
        id: Id,
        stable_key: impl Into<String>,
        label: impl Into<String>,
        availability: CandidateAvailability,
    ) -> Self {
        Self {
            id,
            stable_key: stable_key.into(),
            label: label.into(),
            secondary_label: None,
            availability,
        }
    }

    pub fn with_secondary_label(mut self, label: impl Into<String>) -> Self {
        self.secondary_label = Some(label.into());
        self
    }
}

/// Query failures remain typed until the view maps them to localized text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CatalogQueryError {
    Unavailable,
    Failed,
    Decode,
    Cancelled,
}

impl CatalogQueryError {
    pub const fn detail(&self) -> &'static str {
        match self {
            Self::Unavailable => "The catalog is unavailable",
            Self::Failed => "The catalog query failed",
            Self::Decode => "The catalog could not be decoded",
            Self::Cancelled => "The catalog query was cancelled",
        }
    }
}

/// A catalog result for one request and query generation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CatalogSearchResult<Id> {
    pub snapshot: CatalogSnapshotId,
    pub candidates: Vec<CatalogCandidate<Id>>,
    /// Number of entries in the complete directory for this snapshot.
    pub directory_size: usize,
    /// Number of entries matching the query before any presentation limit.
    pub total_matches: usize,
}

/// A catalog adapter outcome.  Unlike a display string, the variant tells the picker whether it
/// may show a recovery action, retain an unknown value, or display the returned entries.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CatalogSearchOutcome<Id> {
    Ready(CatalogSearchResult<Id>),
    Failed {
        snapshot: CatalogSnapshotId,
        error: CatalogQueryError,
    },
    Unknown {
        snapshot: CatalogSnapshotId,
        reason: CandidateUnknownReason,
    },
}

/// A query request sent to the feature's catalog adapter.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CatalogQueryRequest<Binding, Target> {
    pub request: PickerRequest<Binding, Target>,
    pub generation: QueryGeneration,
    pub query: String,
}

/// A result state visible in the picker.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CatalogPickerStatus<Id> {
    Loading {
        generation: QueryGeneration,
    },
    Ready {
        candidates: Vec<CatalogCandidate<Id>>,
        directory_size: usize,
        total_matches: usize,
    },
    Empty,
    Failed {
        error: CatalogQueryError,
    },
    Unknown {
        reason: CandidateUnknownReason,
    },
}

/// Distinguishes an empty catalog directory from a query with no matches.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CatalogEmptyState {
    Directory,
    NoMatches,
}

impl<Id> CatalogPickerStatus<Id> {
    pub fn candidates(&self) -> &[CatalogCandidate<Id>] {
        match self {
            Self::Ready { candidates, .. } => candidates,
            Self::Loading { .. } | Self::Empty | Self::Failed { .. } | Self::Unknown { .. } => &[],
        }
    }
}

/// Keyboard focus stops in the picker.  Candidate rows are arrow-selected and do not become
/// additional Tab stops.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PickerFocus {
    Search,
    PrimaryAction,
    Cancel,
}

/// Keyboard input understood by the picker state machine.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PickerKey {
    Up,
    Down,
    Home,
    End,
    Enter,
    Tab,
    ShiftTab,
    Escape,
}

/// Why the picker closed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PickerCloseReason {
    Escape,
    Cancel,
    StaleRequest,
}

/// The explicit action emitted when a candidate is confirmed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PickerConfirmation<Binding, Target, Id> {
    pub request: PickerRequest<Binding, Target>,
    pub candidate: Id,
    pub catalog_snapshot: CatalogSnapshotId,
}

/// The close action includes the original trigger identity for focus restoration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PickerDismissal<Binding, Target> {
    pub request: PickerRequest<Binding, Target>,
    pub trigger: PickerTriggerId,
    pub reason: PickerCloseReason,
}

/// Observable picker events.  Candidate selection and confirmation are separate actions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PickerEvent<Binding, Target, Id> {
    None,
    Highlighted(Option<usize>),
    CandidateChosen(Id),
    CandidateUnavailable {
        id: Id,
        availability: CandidateAvailability,
    },
    Confirmed(PickerConfirmation<Binding, Target, Id>),
    Dismissed(PickerDismissal<Binding, Target>),
    FocusChanged(PickerFocus),
}

/// Presentation-only picker state.  It carries no save or writer data.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CatalogPickerModel<Binding, Target, Id> {
    request: PickerRequest<Binding, Target>,
    trigger: PickerTriggerId,
    query: String,
    query_generation: QueryGeneration,
    status: CatalogPickerStatus<Id>,
    directory_size: usize,
    highlighted: Option<usize>,
    selected: Option<Id>,
    focus: PickerFocus,
    open: bool,
}

impl<Binding, Target, Id: PartialEq> CatalogPickerModel<Binding, Target, Id> {
    pub fn open(request: PickerRequest<Binding, Target>, trigger: PickerTriggerId) -> Self {
        Self {
            request,
            trigger,
            query: String::new(),
            query_generation: QueryGeneration::initial(),
            status: CatalogPickerStatus::Loading {
                generation: QueryGeneration::initial(),
            },
            directory_size: 0,
            highlighted: None,
            selected: None,
            focus: PickerFocus::Search,
            open: true,
        }
    }

    pub fn request(&self) -> &PickerRequest<Binding, Target> {
        &self.request
    }

    pub const fn trigger(&self) -> PickerTriggerId {
        self.trigger
    }

    pub fn query(&self) -> &str {
        &self.query
    }

    pub const fn query_generation(&self) -> QueryGeneration {
        self.query_generation
    }

    pub const fn focus(&self) -> PickerFocus {
        self.focus
    }

    pub fn status(&self) -> &CatalogPickerStatus<Id> {
        &self.status
    }

    /// Number of entries in the complete catalog snapshot represented by the latest result.
    /// A zero value with [`CatalogPickerStatus::Empty`] means the directory itself is empty,
    /// while a non-zero value means the current query has no matches.
    pub const fn directory_size(&self) -> usize {
        self.directory_size
    }

    pub const fn empty_state(&self) -> Option<CatalogEmptyState> {
        if matches!(self.status, CatalogPickerStatus::Empty) {
            if self.directory_size == 0 {
                Some(CatalogEmptyState::Directory)
            } else {
                Some(CatalogEmptyState::NoMatches)
            }
        } else {
            None
        }
    }

    pub fn highlighted(&self) -> Option<usize> {
        self.highlighted
    }

    pub fn selected(&self) -> Option<&Id> {
        self.selected.as_ref()
    }

    pub const fn is_open(&self) -> bool {
        self.open
    }

    pub fn can_confirm(&self) -> bool {
        let Some(selected) = self.selected.as_ref() else {
            return false;
        };
        self.status
            .candidates()
            .iter()
            .any(|candidate| &candidate.id == selected && candidate.availability.is_available())
    }

    /// Starts a new query and invalidates every previous result.
    pub fn begin_query(&mut self, query: impl Into<String>) -> CatalogQueryRequest<Binding, Target>
    where
        Binding: Clone,
        Target: Clone,
    {
        self.query = query.into();
        self.query_generation = self.query_generation.next();
        self.status = CatalogPickerStatus::Loading {
            generation: self.query_generation,
        };
        self.highlighted = None;
        self.selected = None;
        CatalogQueryRequest {
            request: self.request.clone(),
            generation: self.query_generation,
            query: self.query.clone(),
        }
    }

    /// Applies a result only when every identity component still matches the active request.
    pub fn apply_search_result(
        &mut self,
        query: &CatalogQueryRequest<Binding, Target>,
        result: Result<CatalogSearchResult<Id>, CatalogQueryError>,
    ) -> bool
    where
        Binding: PartialEq,
        Target: PartialEq,
    {
        let outcome = match result {
            Ok(result) => CatalogSearchOutcome::Ready(result),
            Err(error) => CatalogSearchOutcome::Failed {
                snapshot: self.request.catalog_snapshot,
                error,
            },
        };
        self.apply_search_outcome(query, outcome)
    }

    /// Applies a ready, failed or unknown outcome after checking request, query and snapshot
    /// identity.  Returns `false` for a delayed result that must be discarded.
    pub fn apply_search_outcome(
        &mut self,
        query: &CatalogQueryRequest<Binding, Target>,
        outcome: CatalogSearchOutcome<Id>,
    ) -> bool
    where
        Binding: PartialEq,
        Target: PartialEq,
    {
        if !self.open
            || query.request != self.request
            || query.generation != self.query_generation
            || query.query != self.query
        {
            return false;
        }
        let snapshot = match &outcome {
            CatalogSearchOutcome::Ready(result) => result.snapshot,
            CatalogSearchOutcome::Failed { snapshot, .. }
            | CatalogSearchOutcome::Unknown { snapshot, .. } => *snapshot,
        };
        if snapshot != self.request.catalog_snapshot {
            return false;
        }
        self.highlighted = None;
        self.selected = None;
        if let CatalogSearchOutcome::Ready(result) = &outcome {
            self.directory_size = result.directory_size;
        }
        self.status = match outcome {
            CatalogSearchOutcome::Ready(result) if result.candidates.is_empty() => {
                CatalogPickerStatus::Empty
            }
            CatalogSearchOutcome::Ready(result) => CatalogPickerStatus::Ready {
                candidates: result.candidates,
                directory_size: result.directory_size,
                total_matches: result.total_matches,
            },
            CatalogSearchOutcome::Failed { error, .. } => CatalogPickerStatus::Failed { error },
            CatalogSearchOutcome::Unknown { reason, .. } => CatalogPickerStatus::Unknown { reason },
        };
        true
    }

    /// Rejects a delayed callback if the owner has moved to another file, record or target.
    pub fn accepts_request(&self, request: &PickerRequest<Binding, Target>) -> bool
    where
        Binding: PartialEq,
        Target: PartialEq,
    {
        self.open && &self.request == request
    }

    /// Closes a picker whose target identity is no longer current.
    pub fn dismiss_if_stale(
        &mut self,
        current: &PickerRequest<Binding, Target>,
    ) -> Option<PickerDismissal<Binding, Target>>
    where
        Binding: PartialEq,
        Target: PartialEq,
        Binding: Clone,
        Target: Clone,
    {
        if self.open && &self.request != current {
            Some(self.dismiss(PickerCloseReason::StaleRequest))
        } else {
            None
        }
    }

    pub fn set_focus(&mut self, focus: PickerFocus) -> PickerEvent<Binding, Target, Id> {
        self.focus = focus;
        PickerEvent::FocusChanged(focus)
    }

    fn candidates(&self) -> &[CatalogCandidate<Id>] {
        self.status.candidates()
    }

    fn move_highlight(&mut self, delta: isize) -> PickerEvent<Binding, Target, Id> {
        let len = self.candidates().len();
        if len == 0 {
            return PickerEvent::None;
        }
        let next = match self.highlighted {
            None if delta.is_negative() => len - 1,
            None => 0,
            Some(current) if delta.is_negative() => (current + len - 1) % len,
            Some(current) => (current + 1) % len,
        };
        self.highlighted = Some(next);
        PickerEvent::Highlighted(self.highlighted)
    }

    fn choose_highlighted(&mut self) -> PickerEvent<Binding, Target, Id>
    where
        Id: Clone,
    {
        let Some(index) = self.highlighted else {
            return PickerEvent::None;
        };
        let Some(candidate) = self.candidates().get(index).cloned() else {
            return PickerEvent::None;
        };
        if candidate.availability.is_available() {
            self.selected = Some(candidate.id.clone());
            PickerEvent::CandidateChosen(candidate.id)
        } else {
            PickerEvent::CandidateUnavailable {
                id: candidate.id.clone(),
                availability: candidate.availability.clone(),
            }
        }
    }

    fn confirm(&self) -> PickerEvent<Binding, Target, Id>
    where
        Binding: Clone,
        Target: Clone,
        Id: Clone,
    {
        let Some(candidate) = self.selected.as_ref() else {
            return PickerEvent::None;
        };
        if self.can_confirm() {
            PickerEvent::Confirmed(PickerConfirmation {
                request: self.request.clone(),
                candidate: candidate.clone(),
                catalog_snapshot: self.request.catalog_snapshot,
            })
        } else {
            let Some(item) = self.candidates().iter().find(|item| &item.id == candidate) else {
                return PickerEvent::None;
            };
            PickerEvent::CandidateUnavailable {
                id: candidate.clone(),
                availability: item.availability.clone(),
            }
        }
    }

    pub fn select_index(&mut self, index: usize) -> PickerEvent<Binding, Target, Id>
    where
        Id: Clone,
    {
        self.highlighted = Some(index);
        self.choose_highlighted()
    }

    pub fn dismiss(&mut self, reason: PickerCloseReason) -> PickerDismissal<Binding, Target>
    where
        Binding: Clone,
        Target: Clone,
    {
        self.open = false;
        PickerDismissal {
            request: self.request.clone(),
            trigger: self.trigger,
            reason,
        }
    }

    /// Handles the shared keyboard path.  The explicit primary action remains the only route to
    /// a confirmed feature command.
    pub fn handle_key(&mut self, key: PickerKey) -> PickerEvent<Binding, Target, Id>
    where
        Binding: Clone,
        Target: Clone,
        Id: Clone,
    {
        if !self.open {
            return PickerEvent::None;
        }
        match key {
            PickerKey::Up => self.move_highlight(-1),
            PickerKey::Down => self.move_highlight(1),
            PickerKey::Home => {
                if self.candidates().is_empty() {
                    PickerEvent::None
                } else {
                    self.highlighted = Some(0);
                    PickerEvent::Highlighted(self.highlighted)
                }
            }
            PickerKey::End => {
                if self.candidates().is_empty() {
                    PickerEvent::None
                } else {
                    self.highlighted = Some(self.candidates().len() - 1);
                    PickerEvent::Highlighted(self.highlighted)
                }
            }
            PickerKey::Enter => match self.focus {
                PickerFocus::Search => self.choose_highlighted(),
                PickerFocus::PrimaryAction => self.confirm(),
                PickerFocus::Cancel => {
                    PickerEvent::Dismissed(self.dismiss(PickerCloseReason::Cancel))
                }
            },
            PickerKey::Tab => {
                let next = match self.focus {
                    PickerFocus::Search => PickerFocus::PrimaryAction,
                    PickerFocus::PrimaryAction => PickerFocus::Cancel,
                    PickerFocus::Cancel => PickerFocus::Search,
                };
                self.focus = next;
                PickerEvent::FocusChanged(next)
            }
            PickerKey::ShiftTab => {
                let next = match self.focus {
                    PickerFocus::Search => PickerFocus::Cancel,
                    PickerFocus::PrimaryAction => PickerFocus::Search,
                    PickerFocus::Cancel => PickerFocus::PrimaryAction,
                };
                self.focus = next;
                PickerEvent::FocusChanged(next)
            }
            PickerKey::Escape => PickerEvent::Dismissed(self.dismiss(PickerCloseReason::Escape)),
        }
    }
}

/// Localized labels and status copy supplied by a feature or locale adapter.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CatalogPickerLabels {
    pub title: String,
    pub search_label: String,
    pub search_placeholder: String,
    pub loading: String,
    pub empty: String,
    pub empty_directory: String,
    pub empty_no_matches: String,
    pub failed: String,
    pub unknown: String,
    pub choose: String,
    pub cancel: String,
}

/// Caller-owned translation adapter for typed picker reason states.
///
/// A composition root can forward keys to `UiI18n::t`; the UI model never retains an i18n
/// engine. Returning `None` keeps the current typed fallback text.
pub type CatalogPickerLocalizer = dyn Fn(&str) -> Option<String>;

/// Default reason text that preserves the pre-adapter English fallback.
pub fn catalog_picker_fallback_text(key: &str) -> Option<String> {
    let text = match key {
        "editor.picker.candidate.disabled" => "This candidate cannot be selected",
        "editor.picker.candidate.unknown.missing_metadata" => "Metadata is unavailable",
        "editor.picker.candidate.unknown.missing_name" => "A display name is unavailable",
        "editor.picker.candidate.unknown.unknown_version" => "The candidate version is unknown",
        "editor.picker.candidate.unknown.unresolved_identity" => {
            "The candidate identity could not be resolved"
        }
        "editor.picker.query.unavailable" => "The catalog is unavailable",
        "editor.picker.query.failed" => "The catalog query failed",
        "editor.picker.query.decode" => "The catalog could not be decoded",
        "editor.picker.query.cancelled" => "The catalog query was cancelled",
        "editor.picker.empty_directory" => "This catalog contains no entries",
        "editor.picker.empty_no_matches" => "No catalog entries match this search",
        _ => return None,
    };
    Some(text.to_owned())
}

fn localized_fallback(localizer: Option<&CatalogPickerLocalizer>, key: &str) -> String {
    localizer
        .and_then(|translate| translate(key))
        .or_else(|| catalog_picker_fallback_text(key))
        .unwrap_or_else(|| key.to_owned())
}

fn candidate_detail_key(availability: &CandidateAvailability) -> &'static str {
    match availability {
        CandidateAvailability::Available => "",
        CandidateAvailability::Disabled => "editor.picker.candidate.disabled",
        CandidateAvailability::Unknown(reason) => match reason {
            CandidateUnknownReason::MissingMetadata => {
                "editor.picker.candidate.unknown.missing_metadata"
            }
            CandidateUnknownReason::MissingName => "editor.picker.candidate.unknown.missing_name",
            CandidateUnknownReason::UnknownVersion => {
                "editor.picker.candidate.unknown.unknown_version"
            }
            CandidateUnknownReason::UnresolvedIdentity => {
                "editor.picker.candidate.unknown.unresolved_identity"
            }
        },
    }
}

fn query_error_key(error: &CatalogQueryError) -> &'static str {
    match error {
        CatalogQueryError::Unavailable => "editor.picker.query.unavailable",
        CatalogQueryError::Failed => "editor.picker.query.failed",
        CatalogQueryError::Decode => "editor.picker.query.decode",
        CatalogQueryError::Cancelled => "editor.picker.query.cancelled",
    }
}

fn empty_state_key(state: CatalogEmptyState) -> &'static str {
    match state {
        CatalogEmptyState::Directory => "editor.picker.empty_directory",
        CatalogEmptyState::NoMatches => "editor.picker.empty_no_matches",
    }
}

/// The visual role of one rendered candidate row.
///
/// Highlight is keyboard/pointer intent; selected is the explicit candidate choice. They are
/// deliberately separate so arrow movement repaints immediately without committing a value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PickerRowRole {
    Plain,
    Highlighted,
    Selected,
    SelectedHighlighted,
    Disabled,
    DisabledHighlighted,
}

/// Computes a row's visual role from presentation state. The renderer and contract tests share
/// this projection, so a keyboard move cannot update state without changing rendered text.
pub fn picker_row_role<Id>(
    availability: &CandidateAvailability,
    highlighted: Option<usize>,
    selected: Option<&Id>,
    index: usize,
    id: &Id,
) -> PickerRowRole
where
    Id: PartialEq,
{
    let is_highlighted = highlighted == Some(index);
    let is_selected = selected == Some(id);
    if !availability.is_available() {
        if is_highlighted {
            PickerRowRole::DisabledHighlighted
        } else {
            PickerRowRole::Disabled
        }
    } else {
        match (is_selected, is_highlighted) {
            (false, false) => PickerRowRole::Plain,
            (false, true) => PickerRowRole::Highlighted,
            (true, false) => PickerRowRole::Selected,
            (true, true) => PickerRowRole::SelectedHighlighted,
        }
    }
}

impl PickerRowRole {
    /// Whether the role has the arrow-key highlight.
    pub const fn is_highlighted(self) -> bool {
        matches!(
            self,
            Self::Highlighted | Self::SelectedHighlighted | Self::DisabledHighlighted
        )
    }

    /// Whether the role is the explicit committed selection.
    pub const fn is_selected(self) -> bool {
        matches!(self, Self::Selected | Self::SelectedHighlighted)
    }
}

/// Text shown in one candidate row by the shared renderer.
pub fn picker_row_text(
    _role: PickerRowRole,
    label: &str,
    secondary_label: Option<&str>,
    availability: &CandidateAvailability,
    localizer: Option<&CatalogPickerLocalizer>,
) -> String {
    let base = secondary_label.map_or_else(
        || label.to_owned(),
        |secondary| format!("{label} — {secondary}"),
    );
    let reason = (!availability.is_available())
        .then(|| localized_fallback(localizer, candidate_detail_key(availability)));
    match reason {
        Some(reason) => format!("{base} · {reason}"),
        None => base,
    }
}

/// Text shown in the reactive empty state.
pub fn picker_empty_text(
    state: CatalogEmptyState,
    localizer: Option<&CatalogPickerLocalizer>,
) -> String {
    localized_fallback(localizer, empty_state_key(state))
}

/// Text shown for one empty catalog state with caller label precedence.
///
/// An explicit override wins, then the localized key, then the matching label supplied by the
/// composition root. The generic `empty` label is only used when the typed state is unavailable.
pub fn picker_empty_text_with_labels(
    state: CatalogEmptyState,
    labels: &CatalogPickerLabels,
    explicit_label: Option<&str>,
    localizer: Option<&CatalogPickerLocalizer>,
) -> String {
    if let Some(label) = explicit_label {
        return label.to_owned();
    }
    localizer
        .and_then(|translate| translate(empty_state_key(state)))
        .unwrap_or_else(|| match state {
            CatalogEmptyState::Directory => labels.empty_directory.clone(),
            CatalogEmptyState::NoMatches => labels.empty_no_matches.clone(),
        })
}

/// Text shown for a typed query failure.
pub fn picker_error_text(
    error: &CatalogQueryError,
    localizer: Option<&CatalogPickerLocalizer>,
) -> String {
    localized_fallback(localizer, query_error_key(error))
}

/// Text shown for an unknown catalog outcome.
pub fn picker_unknown_text(
    reason: &CandidateUnknownReason,
    localizer: Option<&CatalogPickerLocalizer>,
) -> String {
    localized_fallback(
        localizer,
        candidate_detail_key(&CandidateAvailability::Unknown(reason.clone())),
    )
}

impl Default for CatalogPickerLabels {
    fn default() -> Self {
        Self {
            title: "Choose from catalog".to_owned(),
            search_label: "Search catalog".to_owned(),
            search_placeholder: "Search by name or ID".to_owned(),
            loading: "Loading catalog…".to_owned(),
            empty: "No catalog entries match this search".to_owned(),
            empty_directory: "This catalog contains no entries".to_owned(),
            empty_no_matches: "No catalog entries match this search".to_owned(),
            failed: "Catalog search failed".to_owned(),
            unknown: "Catalog metadata is unknown".to_owned(),
            choose: "Apply".to_owned(),
            cancel: "Cancel".to_owned(),
        }
    }
}

/// Properties for the reusable picker shell.  Callbacks are the only path out to a feature
/// adapter; no save or writer state is retained here.
pub struct CatalogPickerProps<Binding, Target, Id>
where
    Binding: Clone + PartialEq + 'static,
    Target: Clone + PartialEq + 'static,
    Id: Clone + PartialEq + Eq + 'static,
{
    pub model: Signal<CatalogPickerModel<Binding, Target, Id>>,
    pub labels: CatalogPickerLabels,
    pub on_query: Rc<dyn Fn(CatalogQueryRequest<Binding, Target>)>,
    pub on_confirm: Rc<dyn Fn(PickerConfirmation<Binding, Target, Id>)>,
    pub on_close: Rc<dyn Fn(PickerDismissal<Binding, Target>)>,
    pub empty_directory_label: Option<String>,
    pub empty_no_matches_label: Option<String>,
    pub localizer: Option<Rc<CatalogPickerLocalizer>>,
}

fn status_view<Binding, Target, Id>(
    status: &CatalogPickerStatus<Id>,
    labels: &CatalogPickerLabels,
    picker: Signal<CatalogPickerModel<Binding, Target, Id>>,
    empty_state: Option<CatalogEmptyState>,
    empty_labels: (Option<String>, Option<String>),
    localizer: Option<Rc<CatalogPickerLocalizer>>,
    on_select: Rc<dyn Fn(usize)>,
) -> AnyElement
where
    Binding: Clone + PartialEq + 'static,
    Target: Clone + PartialEq + 'static,
    Id: Clone + PartialEq + Eq + 'static,
{
    let (empty_directory_label, empty_no_matches_label) = empty_labels;
    match status {
        CatalogPickerStatus::Loading { .. } => view()
            .role(AccessibilityRole::Progressbar)
            .accessibility_state(|| AccessibilityState {
                busy: true,
                ..AccessibilityState::default()
            })
            .p(px(12.0))
            .child(
                text(labels.loading.clone())
                    .text_xs()
                    .text_color(colors::TEXT_MUTED),
            )
            .into_element(),
        CatalogPickerStatus::Empty => view()
            .p(px(12.0))
            .child(
                text(match empty_state {
                    Some(state) => picker_empty_text_with_labels(
                        state,
                        labels,
                        match state {
                            CatalogEmptyState::Directory => empty_directory_label.as_deref(),
                            CatalogEmptyState::NoMatches => empty_no_matches_label.as_deref(),
                        },
                        localizer.as_deref(),
                    ),
                    None => labels.empty.clone(),
                })
                .text_xs()
                .text_color(colors::TEXT_MUTED),
            )
            .into_element(),
        CatalogPickerStatus::Failed { error } => view()
            .p(px(12.0))
            .role(AccessibilityRole::Alert)
            .child(
                text(format!(
                    "{}: {}",
                    labels.failed,
                    picker_error_text(error, localizer.as_deref())
                ))
                .text_xs()
                .text_color(colors::STATUS_ERROR),
            )
            .into_element(),
        CatalogPickerStatus::Unknown { reason } => view()
            .p(px(12.0))
            .role(AccessibilityRole::Summary)
            .child(
                text(format!(
                    "{}: {}",
                    labels.unknown,
                    picker_unknown_text(reason, localizer.as_deref())
                ))
                .text_xs()
                .text_color(colors::STATUS_WARNING),
            )
            .into_element(),
        CatalogPickerStatus::Ready { candidates, .. } => {
            let rows_model = picker;
            let items = candidates.clone();
            let rows_localizer = localizer.clone();
            let rows_on_select = Rc::clone(&on_select);
            scroll()
                .max_h(px(280.0))
                .w_full()
                .role(AccessibilityRole::Listbox)
                .child(dynamic(move || {
                    let state = rows_model.get();
                    let rows: Vec<_> = items
                        .iter()
                        .cloned()
                        .enumerate()
                        .map(|(index, candidate)| {
                            let role = picker_row_role(
                                &candidate.availability,
                                state.highlighted(),
                                state.selected(),
                                index,
                                &candidate.id,
                            );
                            let available = candidate.availability.is_available();
                            let item_label = picker_row_text(
                                role,
                                &candidate.label,
                                candidate.secondary_label.as_deref(),
                                &candidate.availability,
                                rows_localizer.as_deref(),
                            );
                            let on_select = Rc::clone(&rows_on_select);
                            view()
                                .w_full()
                                .flex_row()
                                .items_center()
                                .justify_between()
                                .gap(px(8.0))
                                .p(px(spacing::ROW_INSET))
                                .rounded_md()
                                .border(px(1.0))
                                .border_color(if role.is_selected() || role.is_highlighted() {
                                    colors::BORDER_FOCUS
                                } else if available {
                                    colors::BORDER_SUBTLE
                                } else {
                                    colors::BORDER_DEFAULT
                                })
                                .bg(if role.is_selected() {
                                    colors::BG_CARD_SUBTLE
                                } else if role.is_highlighted() {
                                    colors::BG_BTN_GHOST_HOVER
                                } else {
                                    colors::BG_CARD
                                })
                                .role(AccessibilityRole::Option)
                                .label(item_label.clone())
                                .focusable(false)
                                .accessibility_state(move || AccessibilityState {
                                    disabled: !available,
                                    selected: role.is_selected(),
                                    current: role
                                        .is_highlighted()
                                        .then_some(AccessibilityCurrent::True),
                                    ..AccessibilityState::default()
                                })
                                .focus_visible(|style| {
                                    style.outline(px(2.0)).outline_color(colors::BORDER_FOCUS)
                                })
                                .on_press(move |_: &()| {
                                    if available {
                                        on_select(index);
                                    }
                                })
                                .child(
                                    view()
                                        .flex_col()
                                        .flex_1()
                                        .min_w(px(0.0))
                                        .child(
                                            text(candidate.label.clone())
                                                .text_xs()
                                                .font_weight(FontWeight::MEDIUM)
                                                .text_color(colors::TEXT_PRIMARY),
                                        )
                                        .child(text(item_label.clone()).text_xs().text_color(
                                            if available {
                                                colors::TEXT_MUTED
                                            } else {
                                                colors::STATUS_WARNING
                                            },
                                        )),
                                )
                                .test_id(&format!("catalog-option-{index}"))
                        })
                        .collect::<Vec<_>>();
                    rows
                }))
                .into_element()
        }
    }
}

/// Renders the picker surface.  The outer shell, search field and actions remain mounted while
/// only the result region reacts to catalog state changes.
pub fn catalog_picker<Binding, Target, Id>(
    props: CatalogPickerProps<Binding, Target, Id>,
) -> impl IntoElement
where
    Binding: Clone + PartialEq + 'static,
    Target: Clone + PartialEq + 'static,
    Id: Clone + PartialEq + Eq + 'static,
{
    let CatalogPickerProps {
        model,
        labels,
        on_query,
        on_confirm,
        on_close,
        empty_directory_label,
        empty_no_matches_label,
        localizer,
    } = props;
    let search_ref = element_ref();
    let primary_ref = element_ref();
    let cancel_ref = element_ref();
    let focused_once = signal(false);

    let model_for_search_focus = model;
    search_ref.on_focus_in(move || {
        model_for_search_focus.update(|picker| picker.focus = PickerFocus::Search);
    });
    let model_for_primary_focus = model;
    primary_ref.on_focus_in(move || {
        model_for_primary_focus.update(|picker| picker.focus = PickerFocus::PrimaryAction);
    });
    let model_for_cancel_focus = model;
    cancel_ref.on_focus_in(move || {
        model_for_cancel_focus.update(|picker| picker.focus = PickerFocus::Cancel);
    });

    let model_for_events = model;
    let primary_for_events = primary_ref;
    let cancel_for_events = cancel_ref;
    let search_for_events = search_ref;
    let confirm_for_events = Rc::clone(&on_confirm);
    let close_for_events = Rc::clone(&on_close);
    let dispatch = Rc::new(move |event: PickerEvent<Binding, Target, Id>| match event {
        PickerEvent::Confirmed(confirmation) => confirm_for_events(confirmation),
        PickerEvent::Dismissed(dismissal) => close_for_events(dismissal),
        PickerEvent::FocusChanged(focus) => match focus {
            PickerFocus::Search => search_for_events.focus(),
            PickerFocus::PrimaryAction => primary_for_events.focus(),
            PickerFocus::Cancel => cancel_for_events.focus(),
        },
        PickerEvent::None
        | PickerEvent::Highlighted(_)
        | PickerEvent::CandidateChosen(_)
        | PickerEvent::CandidateUnavailable { .. } => {}
    });

    for (key, input) in [
        ("up", PickerKey::Up),
        ("down", PickerKey::Down),
        ("home", PickerKey::Home),
        ("end", PickerKey::End),
        ("return", PickerKey::Enter),
        ("tab", PickerKey::Tab),
        ("shift+tab", PickerKey::ShiftTab),
    ] {
        let model_for_key = model_for_events;
        let dispatch_for_key = Rc::clone(&dispatch);
        on_key_with(
            key,
            KeyOptions {
                when: When::Always,
                pass_through: false,
                ..KeyOptions::default()
            },
            move |_| {
                let mut picker = model_for_key.get();
                let event = picker.handle_key(input);
                model_for_key.set(picker);
                dispatch_for_key(event);
            },
        );
    }
    {
        let model_for_escape = model_for_events;
        let dispatch_for_escape = Rc::clone(&dispatch);
        on_key_with(
            "escape",
            KeyOptions {
                when: When::Always,
                pass_through: false,
                ..KeyOptions::default()
            },
            move |_| {
                let mut picker = model_for_escape.get();
                let event = picker.handle_key(PickerKey::Escape);
                model_for_escape.set(picker);
                dispatch_for_escape(event);
            },
        );
    }

    let query_model = model;
    let query_callback = Rc::clone(&on_query);
    let search = input()
        .label(labels.search_label.clone())
        .placeholder(labels.search_placeholder.clone())
        .value(move || query_model.get().query.clone())
        .on_change(move |query: &str| {
            let mut picker = query_model.get();
            let request = picker.begin_query(query.to_owned());
            query_model.set(picker);
            query_callback(request);
        })
        .element_ref(&search_ref)
        .on_layout(move |_: &Bounds<Points>| {
            if !focused_once.get() {
                focused_once.set(true);
                search_ref.focus();
            }
        })
        .w_full()
        .p(px(10.0))
        .rounded_md()
        .border(px(1.0))
        .border_color(colors::BORDER_DEFAULT)
        .focus(|style| style.outline(px(2.0)).outline_color(colors::BORDER_FOCUS))
        .bg(colors::BG_INPUT)
        .text_sm()
        .text_color(colors::TEXT_PRIMARY)
        .caret_color(|| color(colors::TEXT_PRIMARY))
        .selection_color(|| color(colors::BG_BTN_SECONDARY))
        .test_id("catalog-search");

    let result_model = model;
    let labels_for_results = labels.clone();
    let empty_directory_for_results = empty_directory_label;
    let empty_no_matches_for_results = empty_no_matches_label;
    let result_select_model = model;
    let results = dynamic(move || {
        let picker = result_model.get();
        let empty_state = picker.empty_state();
        let empty_directory_label = empty_directory_for_results.clone();
        let empty_no_matches_label = empty_no_matches_for_results.clone();
        let on_select: Rc<dyn Fn(usize)> = Rc::new(move |index| {
            let mut picker = result_select_model.get();
            let _ = picker.select_index(index);
            result_select_model.set(picker);
        });
        status_view(
            picker.status(),
            &labels_for_results,
            result_model,
            empty_state,
            (empty_directory_label, empty_no_matches_label),
            localizer.clone(),
            on_select,
        )
    });

    let action_model = model;
    let action_callback = Rc::clone(&on_confirm);
    let choose = ui_button(
        labels.choose.clone(),
        ButtonVariant::Primary,
        ButtonSize::Md,
        move || {
            let picker = action_model.get();
            if picker.can_confirm()
                && let PickerEvent::Confirmed(confirmation) = picker.confirm()
            {
                action_callback(confirmation);
            }
        },
    )
    .disabled(move || !model.get().can_confirm())
    .element_ref(&primary_ref);

    let cancel_model = model;
    let cancel_callback = Rc::clone(&on_close);
    let cancel = ui_button(
        labels.cancel.clone(),
        ButtonVariant::Secondary,
        ButtonSize::Md,
        move || {
            let mut picker = cancel_model.get();
            let dismissal = picker.dismiss(PickerCloseReason::Cancel);
            cancel_model.set(picker);
            cancel_callback(dismissal);
        },
    )
    .element_ref(&cancel_ref);

    view()
        .flex_col()
        .w_full()
        .max_w(px(560.0))
        .max_h(relative(0.9))
        .p(px(spacing::SURFACE_INSET))
        .gap(px(spacing::SECTION_GAP))
        .bg(colors::BG_CARD)
        .rounded_lg()
        .border(px(1.0))
        .border_color(colors::BORDER_DEFAULT)
        .role(AccessibilityRole::Dialog)
        .label(labels.title.clone())
        .child(
            text(labels.title.clone())
                .text_base()
                .font_weight(FontWeight::BOLD)
                .text_color(colors::TEXT_HEADING),
        )
        .child(search)
        .child(results)
        .child(
            view()
                .flex_row()
                .justify_end()
                .gap(px(8.0))
                .child(cancel)
                .child(choose),
        )
}
