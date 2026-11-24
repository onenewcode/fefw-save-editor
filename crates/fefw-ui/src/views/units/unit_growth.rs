//! Stable unit-editor contracts, local section navigation and the read-only advanced page.
//!
//! The overview and growth areas share one local section. This module owns their navigation
//! contract while the growth card itself lives in `unit_stats.rs`, so the parent pane can keep one
//! selection and one draft table across section switches. The advanced page renders the former
//! overview modal body as an ordinary destination and never exposes a writer.

use std::collections::BTreeMap;
use std::rc::Rc;

use fefw_core::app::workspace::{
    ActionCapability, FileId, NumericField, OpaqueRecordId, UnitRecordView, UnitStat,
};
use fefw_core::domain::convoy_topology::CapabilityAccess;
use nsh_core::prelude::*;

use crate::app::EditorTextContext;
use crate::state::AppState;
use crate::theme::colors;
use crate::ui::{
    EvidenceReason, ReadOnlyReason, ReadOnlyState, ReadOnlyStateLabels, ReadOnlyStateLocalizer,
    UnknownReason, card_panel,
};

/// The six local sections in the unit inspector.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Default)]
pub enum UnitSection {
    #[default]
    OverviewGrowth,
    Masteries,
    Arts,
    Traits,
    Carried,
    Advanced,
}

impl UnitSection {
    /// All sections in their persistent navigation order.
    pub const ALL: [Self; 6] = [
        Self::OverviewGrowth,
        Self::Masteries,
        Self::Arts,
        Self::Traits,
        Self::Carried,
        Self::Advanced,
    ];

    /// Stable section identifier used by tests, accessibility and parent routing.
    #[must_use]
    pub const fn id(self) -> &'static str {
        match self {
            Self::OverviewGrowth => "overview_growth",
            Self::Masteries => "masteries",
            Self::Arts => "arts",
            Self::Traits => "traits",
            Self::Carried => "carried",
            Self::Advanced => "advanced",
        }
    }

    /// Locale key that gives the section its own translated label.
    #[must_use]
    pub const fn locale_key(self) -> &'static str {
        match self {
            Self::OverviewGrowth => "units.section_overview_growth",
            Self::Masteries => "units.section_masteries",
            Self::Arts => "units.section_arts",
            Self::Traits => "units.section_traits",
            Self::Carried => "units.section_carried",
            Self::Advanced => "units.section_advanced",
        }
    }

    /// Moves keyboard focus through the persistent local navigation with wrap-around.
    #[must_use]
    pub const fn step(self, forward: bool) -> Self {
        let index = match self {
            Self::OverviewGrowth => 0,
            Self::Masteries => 1,
            Self::Arts => 2,
            Self::Traits => 3,
            Self::Carried => 4,
            Self::Advanced => 5,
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
            (UnitSection::OverviewGrowth, UnitSection::OverviewGrowth)
                | (UnitSection::Masteries, UnitSection::Masteries)
                | (UnitSection::Arts, UnitSection::Arts)
                | (UnitSection::Traits, UnitSection::Traits)
                | (UnitSection::Carried, UnitSection::Carried)
                | (UnitSection::Advanced, UnitSection::Advanced)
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
    pub hp: u32,
    pub max_hp: u32,
}

/// Builds roster rows from the DTO records.  The name resolver belongs to the UI adapter and may
/// use the active locale without affecting the stable row identity.
#[must_use]
pub fn roster_rows(
    records: &[UnitRecordView],
    mut name: impl FnMut(u32, usize) -> String,
    mut class_name: impl FnMut(u32) -> String,
) -> Vec<UnitRosterRow> {
    records
        .iter()
        .enumerate()
        .map(|(ordinal, record)| UnitRosterRow {
            record_id: record.record_id,
            person_id: record.person_id,
            ordinal,
            name: name(record.person_id, ordinal),
            class_name: class_name(record.active_class),
            level: record.level,
            hp: record.hp,
            max_hp: record.max_hp,
        })
        .collect()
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

/// Maps a WP02 capability to the shared read-only presentation state.  A missing capability is
/// intentionally evidence-gated so callers never turn an absent profile into an editable field.
#[must_use]
pub fn capability_state(
    capability: Option<&ActionCapability>,
    subject: impl Into<String>,
) -> ReadOnlyState {
    let subject = subject.into();
    let Some(capability) = capability else {
        return ReadOnlyState::EvidenceRequired {
            reason: EvidenceReason::Field { subject },
        };
    };
    if capability.access() == CapabilityAccess::Writable && capability.allows_write() {
        ReadOnlyState::Editable
    } else {
        ReadOnlyState::EvidenceRequired {
            reason: EvidenceReason::Field { subject },
        }
    }
}

/// Builds an evidence-gated field state with a localized subject.
#[must_use]
pub fn unit_evidence_state(state: &AppState, subject_key: &str) -> ReadOnlyState {
    ReadOnlyState::EvidenceRequired {
        reason: EvidenceReason::Field {
            subject: state.t(subject_key),
        },
    }
}

/// Localized labels and localizer used by a units evidence row.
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
        ReadOnlyState::EvidenceRequired { reason } => match reason {
            EvidenceReason::FormatProfile { subject }
            | EvidenceReason::Scope { subject }
            | EvidenceReason::Field { subject }
            | EvidenceReason::Catalog { subject }
            | EvidenceReason::ReadBack { subject } => Some(subject),
        },
        ReadOnlyState::Editable => None,
    }
}

/// Builds units read-only copy from the active application locale.
#[must_use]
pub fn unit_readonly_copy(state: &AppState, read_only: &ReadOnlyState) -> UnitReadOnlyCopy {
    let editor = EditorTextContext::new(&state.i18n);
    let base = editor.readonly_state_localizer();
    let localizer: Rc<ReadOnlyStateLocalizer> = if let Some(subject) = read_only_subject(read_only)
    {
        let subject = subject.to_owned();
        Rc::new(move |key| base(key).map(|text| text.replace("{subject}", &subject)))
    } else {
        base
    };
    UnitReadOnlyCopy {
        labels: editor.readonly_state_labels(read_only),
        localizer,
    }
}

/// Renders the former overview advanced content as an ordinary read-only section.
pub fn render_unit_advanced(state: Stored<AppState>, unit_idx: usize) -> impl IntoElement {
    let (title, description, read_only) = state.with(|app| {
        (
            app.t("units.advanced_title"),
            app.t("units.advanced_desc"),
            app.t("units.advanced_read_only"),
        )
    });
    let rows = state.with(|app| {
        let mut rows = Vec::new();
        if let Some(unit) = app
            .save_file
            .as_ref()
            .and_then(|file| file.unit_at(unit_idx).ok())
        {
            rows.push((app.t("units.pid"), format!("0x{:08X}", unit.person_id)));
            rows.push((
                app.t("units.active_class"),
                format!("0x{:08X}", unit.active_class),
            ));
            rows.push((
                app.t("units.advanced_range"),
                format!("0x{:04X}..0x{:04X}", unit.start, unit.end),
            ));
            rows.push((
                app.t("units.advanced_flags"),
                format!("0x{:04X}", unit.flags),
            ));
            rows.push((
                app.t("units.advanced_progress"),
                unit.progress
                    .iter()
                    .map(|byte| format!("{byte:02X}"))
                    .collect::<Vec<_>>()
                    .join(" "),
            ));
            rows.push((
                app.t("units.advanced_class_entries"),
                unit.classes.len().to_string(),
            ));
            rows.push((
                app.t("units.advanced_masteries"),
                unit.masteries.len().to_string(),
            ));
            rows.push((app.t("units.advanced_items"), unit.items.len().to_string()));
            rows.push((
                app.t("units.advanced_skill_lists"),
                unit.skill_lists
                    .iter()
                    .map(|list| list.len().to_string())
                    .collect::<Vec<_>>()
                    .join(" / "),
            ));
            rows.push((
                format!("{} {}", app.t("units.current"), app.t("stats.hp")),
                format!("{} (evidence required)", unit.hp),
            ));
            if !unit.skill_list_ranges.is_empty() {
                rows.push((
                    app.t("units.advanced_skill_ranges"),
                    unit.skill_list_ranges
                        .iter()
                        .map(|(start, end, _)| format!("0x{start:04X}..0x{end:04X}"))
                        .collect::<Vec<_>>()
                        .join(" · "),
                ));
            }
        }
        rows
    });

    card_panel(
        title,
        Some(description),
        view()
            .flex_col()
            .gap(px(6.0))
            .children(
                rows.into_iter()
                    .map(|(label, value)| advanced_row(label, value)),
            )
            .child(text(read_only).text_xs().text_color(colors::TEXT_MUTED)),
    )
}

fn advanced_row(label: String, value: String) -> impl IntoElement {
    view()
        .flex_row()
        .items_start()
        .justify_between()
        .w_full()
        .gap(px(16.0))
        .child(text(label).text_xs().text_color(colors::TEXT_MUTED))
        .child(text(value).text_xs().text_color(colors::TEXT_PRIMARY))
}

/// Converts a section into its own localized label.
#[must_use]
pub fn section_label(state: &AppState, section: UnitSection) -> String {
    state.t(section.locale_key())
}

/// Renders the six local navigation controls.  The active section signal is owned by the parent
/// pane, which lets the same selection and draft table survive a section switch.
pub fn render_unit_section_nav(
    state: Stored<AppState>,
    active: Signal<UnitSection>,
    compact: bool,
) -> impl IntoElement {
    view()
        .flex_row()
        .flex_wrap()
        .w_full()
        .gap(px(4.0))
        .role(AccessibilityRole::Tablist)
        .children(UnitSection::ALL.into_iter().map(|section| {
            let label = state.with(|app| section_label(app, section));
            let selected = move || active.get() == section;
            let mut tab = view()
                .flex_row()
                .items_center()
                .justify_center()
                .px(px(10.0))
                .py(px(5.0))
                .rounded_md()
                .border(px(1.0))
                .border_color(move || {
                    if selected() {
                        colors::BORDER_DEFAULT
                    } else {
                        colors::TRANSPARENT
                    }
                })
                .bg(move || {
                    if selected() {
                        colors::BG_CARD
                    } else {
                        colors::TRANSPARENT
                    }
                })
                .hover(move |style| {
                    if selected() {
                        style
                    } else {
                        style.bg(colors::BG_BTN_SECONDARY_HOVER)
                    }
                })
                .active(|style| style.bg(colors::BG_BTN_PRIMARY_ACTIVE))
                .focus_visible(|style| style.outline(px(2.0)).outline_color(colors::BORDER_FOCUS))
                .role(AccessibilityRole::Tab)
                .label(label.clone())
                .accessibility_state(move || AccessibilityState {
                    selected: selected(),
                    ..AccessibilityState::default()
                })
                .test_id(&format!("unit-section-tab-{}", section.id()))
                .on_press(move |_: &()| active.set(section))
                .child(text(label).text_xs().font_weight(FontWeight::MEDIUM));
            if compact {
                tab = tab.flex_1().min_w(px(104.0));
            }
            tab
        }))
}

/// Fields that remain evidence-gated in the first units slice.
#[must_use]
pub const fn evidence_gated_field(field: NumericField) -> bool {
    matches!(
        field,
        NumericField::UnitHpCurrent
            | NumericField::UnitHpMax
            | NumericField::UnitStat(UnitStat::HpGained)
            | NumericField::UnitStat(UnitStat::Strength)
            | NumericField::UnitStat(UnitStat::Magic)
            | NumericField::UnitStat(UnitStat::Dexterity)
            | NumericField::UnitStat(UnitStat::Speed)
            | NumericField::UnitStat(UnitStat::Luck)
            | NumericField::UnitStat(UnitStat::Defense)
            | NumericField::UnitStat(UnitStat::Resistance)
            | NumericField::UnitStat(UnitStat::Charm)
            | NumericField::UnitMastery(_)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sections_keep_six_stable_ids() {
        assert_eq!(
            UnitSection::ALL.map(UnitSection::id),
            [
                "overview_growth",
                "masteries",
                "arts",
                "traits",
                "carried",
                "advanced"
            ]
        );
    }

    #[test]
    fn capability_without_profile_is_evidence_required() {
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
