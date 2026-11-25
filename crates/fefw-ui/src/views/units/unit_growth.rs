//! Stable unit-editor contracts and local section navigation.

use crate::i18n::EditorLabels;
use std::collections::BTreeMap;
use std::rc::Rc;

use crate::application::workspace::{
    ActionCapability, FileId, NumericField, OpaqueRecordId, UnitRecordView,
};
use fefw_core::domain::convoy_topology::CapabilityAccess;
use nsh_core::prelude::*;

use crate::state::{AppState, PreferencesStore};
use crate::ui::{
    ReadOnlyReason, ReadOnlyState, ReadOnlyStateLabels, ReadOnlyStateLocalizer, UnknownReason,
    ui_tab, ui_tabs,
};

/// The three editing sections retained for each document's unit inspector.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Default)]
pub enum UnitSection {
    #[default]
    Profile,
    Inventory,
    Skills,
}

impl UnitSection {
    /// All sections in their persistent navigation order.
    pub const ALL: [Self; 3] = [Self::Profile, Self::Inventory, Self::Skills];

    /// Stable section identifier used by tests, accessibility and parent routing.
    #[must_use]
    pub const fn id(self) -> &'static str {
        match self {
            Self::Profile => "profile",
            Self::Inventory => "inventory",
            Self::Skills => "skills",
        }
    }

    /// Locale key that gives the section its own translated label.
    #[must_use]
    pub const fn locale_key(self) -> &'static str {
        match self {
            Self::Profile => "units.section_profile_stats",
            Self::Inventory => "units.section_inventory",
            Self::Skills => "units.section_skills",
        }
    }

    /// Moves keyboard focus through the persistent local navigation with wrap-around.
    #[must_use]
    pub const fn step(self, forward: bool) -> Self {
        let index = match self {
            Self::Profile => 0,
            Self::Inventory => 1,
            Self::Skills => 2,
        };
        let next = if forward {
            (index + 1) % Self::ALL.len()
        } else {
            (index + Self::ALL.len() - 1) % Self::ALL.len()
        };
        Self::ALL[next]
    }
}

/// Accessible state projected onto one local navigation item.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UnitSectionTab {
    pub role: AccessibilityRole,
    pub selected: bool,
}

/// Projects the active section onto one tab, so rendering and contracts share one truth.
#[must_use]
pub const fn section_tab(active: UnitSection, section: UnitSection) -> UnitSectionTab {
    UnitSectionTab {
        role: AccessibilityRole::Tab,
        selected: matches!(
            (active, section),
            (UnitSection::Profile, UnitSection::Profile)
                | (UnitSection::Inventory, UnitSection::Inventory)
                | (UnitSection::Skills, UnitSection::Skills)
        ),
    }
}

/// A selected unit identity.  The index is a presentation hint and is never the mutation target.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct UnitSelection {
    pub file_id: FileId,
    pub record_id: OpaqueRecordId,
    pub index_hint: usize,
}

impl UnitSelection {
    /// Creates a selection from the stable file and record identities.
    #[must_use]
    pub const fn new(file_id: FileId, record_id: OpaqueRecordId, index_hint: usize) -> Self {
        Self {
            file_id,
            record_id,
            index_hint,
        }
    }

    /// Resolves the current presentation index without changing the selected record.
    #[must_use]
    pub fn resolve_index(self, records: &[UnitRecordView]) -> Option<usize> {
        records
            .iter()
            .position(|record| record.record_id == self.record_id)
    }
}

/// One roster projection row.  Duplicate person IDs remain separate because `record_id` is part
/// of the row identity and the ordinal is retained for a readable fallback label.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnitRosterRow {
    pub record_id: OpaqueRecordId,
    pub person_id: u32,
    pub ordinal: usize,
    pub name: String,
    pub class_name: String,
    pub level: u8,
    pub hp: u8,
}

/// Filters and sorts rows while retaining their stable record identity.
#[must_use]
pub fn filtered_roster_rows(
    mut rows: Vec<UnitRosterRow>,
    query: &str,
    sort_by_name: bool,
) -> Vec<UnitRosterRow> {
    let query = query.trim().to_lowercase();
    rows.retain(|row| {
        query.is_empty()
            || row.name.to_lowercase().contains(&query)
            || row.class_name.to_lowercase().contains(&query)
            || format!("0x{:x}", row.person_id).contains(&query)
    });
    if sort_by_name {
        rows.sort_by(|left, right| {
            left.name
                .to_lowercase()
                .cmp(&right.name.to_lowercase())
                .then_with(|| left.ordinal.cmp(&right.ordinal))
        });
    }
    rows
}

/// Returns the visible duplicate PID counts used to disambiguate roster labels.
#[must_use]
pub fn duplicate_pid_counts(rows: &[UnitRosterRow]) -> BTreeMap<u32, usize> {
    rows.iter().fold(BTreeMap::new(), |mut counts, row| {
        *counts.entry(row.person_id).or_default() += 1;
        counts
    })
}

/// A typed numeric target owned by one stable unit record.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct UnitNumericTarget {
    pub file_id: FileId,
    pub record_id: OpaqueRecordId,
    pub field: NumericField,
}

/// Canonical app-owned draft key for a unit field.  It includes the file and opaque record so a
/// repeated PID or a filtered row cannot inherit another record's raw text.
#[must_use]
pub fn draft_key(file_id: FileId, record_id: OpaqueRecordId, field: &str) -> String {
    format!("unit:{}:{}:{field}", file_id.0, record_id.0)
}

impl UnitNumericTarget {
    /// Creates a target that cannot be confused with a filtered roster index.
    #[must_use]
    pub const fn new(file_id: FileId, record_id: OpaqueRecordId, field: NumericField) -> Self {
        Self {
            file_id,
            record_id,
            field,
        }
    }
}

/// Batch target preview retained until the application publishes per-record results.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnitBatchPreview {
    pub level: u8,
    pub targets: Vec<UnitSelection>,
    pub preserves_exp: bool,
}

impl UnitBatchPreview {
    /// Creates a level preview with an explicit EXP policy.
    #[must_use]
    pub fn level(targets: Vec<UnitSelection>, level: u8) -> Self {
        Self {
            level,
            targets,
            preserves_exp: true,
        }
    }

    /// Returns the stable identities targeted by this preview.
    pub fn record_ids(&self) -> impl Iterator<Item = OpaqueRecordId> + '_ {
        self.targets.iter().map(|target| target.record_id)
    }
}

/// Per-record outcome for a batch that can partially fail without losing its retry subset.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnitBatchOutcome {
    pub applied: Vec<OpaqueRecordId>,
    pub failed: Vec<(OpaqueRecordId, String)>,
}

impl UnitBatchOutcome {
    /// Returns the records that should remain selected for a retry.
    #[must_use]
    pub fn retry_ids(&self) -> Vec<OpaqueRecordId> {
        self.failed
            .iter()
            .map(|(record_id, _)| *record_id)
            .collect()
    }
}

/// Maps an application capability to the shared format-safety read-only state.
#[must_use]
pub fn capability_state(
    capability: Option<&ActionCapability>,
    subject: impl Into<String>,
) -> ReadOnlyState {
    let subject = subject.into();
    let Some(capability) = capability else {
        return ReadOnlyState::Unknown {
            reason: UnknownReason::MissingMetadata { subject },
        };
    };
    if capability.access() == CapabilityAccess::Writable && capability.allows_write() {
        ReadOnlyState::Editable
    } else {
        ReadOnlyState::ReadOnly {
            reason: ReadOnlyReason::Capability {
                action: "edit".to_owned(),
                subject,
            },
        }
    }
}

/// Localized labels and localizer used by a units read-only row.
pub struct UnitReadOnlyCopy {
    pub labels: ReadOnlyStateLabels,
    pub localizer: Rc<ReadOnlyStateLocalizer>,
}

fn read_only_subject(read_only: &ReadOnlyState) -> Option<&str> {
    match read_only {
        ReadOnlyState::ReadOnly { reason } => match reason {
            ReadOnlyReason::Protected { subject }
            | ReadOnlyReason::Capability { subject, .. }
            | ReadOnlyReason::ExternalChange { subject } => Some(subject),
            ReadOnlyReason::UnsupportedFormat { .. } | ReadOnlyReason::Busy { .. } => None,
        },
        ReadOnlyState::Unknown { reason } => match reason {
            UnknownReason::MissingMetadata { subject }
            | UnknownReason::UnknownValue { subject } => Some(subject),
            UnknownReason::UnrecognizedFormat | UnknownReason::MissingCatalog { .. } => None,
        },
        ReadOnlyState::Editable => None,
    }
}

/// Builds units read-only copy from the active application locale.
#[must_use]
pub fn unit_readonly_copy(state: &AppState, read_only: &ReadOnlyState) -> UnitReadOnlyCopy {
    let editor = EditorLabels::new(&state.i18n);
    let base = editor.localizer();
    let localizer: Rc<ReadOnlyStateLocalizer> = if let Some(subject) = read_only_subject(read_only)
    {
        let subject = subject.to_owned();
        Rc::new(move |key| base(key).map(|text| text.replace("{subject}", &subject)))
    } else {
        base
    };
    UnitReadOnlyCopy {
        labels: editor.readonly_labels(),
        localizer,
    }
}

/// Converts a section into its own localized label.
#[must_use]
pub fn section_label(state: &AppState, section: UnitSection) -> String {
    state.t(section.locale_key())
}

/// Renders one native roving tab list with the document's retained section selection.
pub fn render_unit_section_nav(
    state: Stored<AppState>,
    active: Signal<UnitSection>,
) -> impl IntoElement {
    let preferences = PreferencesStore::for_state(state);
    ui_tabs().children(UnitSection::ALL.into_iter().map(move |section| {
        view()
            .test_id(&format!("unit-section-tab-{}", section.id()))
            .flex_1()
            .min_w(px(0.0))
            .child(ui_tab(
                move || preferences.text(section.locale_key()),
                move || active.get() == section,
                move || active.set(section),
            ))
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sections_keep_three_stable_ids() {
        assert_eq!(
            UnitSection::ALL.map(UnitSection::id),
            ["profile", "inventory", "skills"]
        );
    }

    #[test]
    fn capability_without_profile_is_blocked() {
        assert!(capability_state(None, "HP").is_blocked());
    }

    #[test]
    fn batch_outcome_retains_only_failed_records() {
        let outcome = UnitBatchOutcome {
            applied: vec![OpaqueRecordId(1)],
            failed: vec![(OpaqueRecordId(2), "stale".to_owned())],
        };
        assert_eq!(outcome.retry_ids(), vec![OpaqueRecordId(2)]);
    }
}
