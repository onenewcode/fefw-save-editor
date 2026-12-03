//! Combat arts and passive skill lists for character units.
//!
//! The six raw lists have different meanings (EV-04):
//! - list 0 / list 1 are the equipped arts / traits;
//! - list 2 / list 3 are script-derived command lists and stay read-only;
//! - list 4 has no verified meaning and stays read-only;
//! - list 5 is the single shared learned collection.
//!
//! Arts and traits are separate destinations, but both learned projections read the same list 5.
//! No candidate is classified from its localized name.  The only category facts used here come
//! from a typed [`SkillCategoryIndex`] (built from the verified equipped lists in production) or
//! from an injected, verified index in contract tests.  A learned entry with no category stays
//! visible in the shared unclassified block and is never silently dropped.
//!
//! The view still uses the existing stable-record intents.  It does not add a new skill or
//! `0x61` extra writer, and successful in-editor read-back does not prove a valid game write.

use nsh_core::prelude::*;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use crate::state::{AppState, FeedbackStore, PreferencesStore, RecordBinding};
use crate::theme::colors;
use crate::ui::catalog_picker::{CatalogChoice, CatalogChoicesProps, catalog_choices};
use crate::ui::{
    BadgeVariant, ButtonSize, ButtonVariant, CandidateAvailability, CandidateUnknownReason,
    form_section_with_action, icon_close, ui_badge, ui_button, ui_icon_button, ui_sheet,
};

/// Number of equipped positions supported by each equipped list.
pub const EQUIPPED_SKILL_CAPACITY: usize = 5;
const SKILL_ROW_HEIGHT: f32 = crate::theme::layout::TABLE_ROW_HEIGHT;
const SKILL_LIST_VISIBLE_ROWS: usize = 6;
const SKILL_COLUMNS_MIN_WIDTH: f32 = 600.0;

/// The two user-facing skill destinations.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SkillDestination {
    Arts,
    Traits,
}

impl SkillDestination {
    pub const fn locale_key(self) -> &'static str {
        match self {
            Self::Arts => "units.section_arts",
            Self::Traits => "units.section_traits",
        }
    }

    /// The equipped list's localized heading key.
    pub const fn equipped_list_key(self) -> &'static str {
        match self {
            Self::Arts => "skill_lists.list_0",
            Self::Traits => "skill_lists.list_1",
        }
    }
}

/// Verified meaning of one raw skill list.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SkillListRole {
    EquippedArts,
    EquippedTraits,
    Derived,
    SharedLearned,
    Unknown,
}

impl SkillListRole {
    /// Maps a raw list index to its documented role.
    ///
    /// This is not a name or shape guess: indices 0, 1, 2, 3 and 5 are the fixed
    /// save-format meanings.  Any other index stays unknown and read-only.
    pub const fn from_index(index: usize) -> Self {
        match index {
            0 => Self::EquippedArts,
            1 => Self::EquippedTraits,
            2 | 3 => Self::Derived,
            5 => Self::SharedLearned,
            _ => Self::Unknown,
        }
    }

    pub const fn destination(self) -> Option<SkillDestination> {
        match self {
            Self::EquippedArts => Some(SkillDestination::Arts),
            Self::EquippedTraits => Some(SkillDestination::Traits),
            Self::Derived | Self::SharedLearned | Self::Unknown => None,
        }
    }

    /// Whether one existing entry may be replaced (never appended).
    pub const fn allows_replace(self) -> bool {
        matches!(self, Self::EquippedArts | Self::EquippedTraits)
    }

    /// Whether the list is the single shared learned collection.
    pub const fn is_shared_learned(self) -> bool {
        matches!(self, Self::SharedLearned)
    }

    /// Derived, unknown and equipped lists are never appended to or shrunk by this view.
    pub const fn allows_add_or_remove(self) -> bool {
        matches!(self, Self::SharedLearned)
    }

    /// Whether the list is displayed as an advanced raw list instead of a primary destination.
    pub const fn is_advanced_only(self) -> bool {
        matches!(self, Self::Derived | Self::Unknown)
    }
}

/// A typed category, supplied by verified metadata or by an equipped-list observation.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SkillCategory {
    Arts,
    Traits,
    Other,
}

impl SkillCategory {
    pub const fn destination(self) -> Option<SkillDestination> {
        match self {
            Self::Arts => Some(SkillDestination::Arts),
            Self::Traits => Some(SkillDestination::Traits),
            Self::Other => None,
        }
    }
}

/// Verified skill categories keyed by stable skill id.
#[derive(Clone, Default, PartialEq, Eq, Debug)]
pub struct SkillCategoryIndex {
    entries: BTreeMap<u32, SkillCategory>,
}

impl SkillCategoryIndex {
    pub fn new() -> Self {
        Self::default()
    }

    /// Builds the partial index observable from the two verified equipped lists.
    ///
    /// A skill that appears in both lists is contradictory, so it is left unclassified rather
    /// than letting one list overwrite the other.
    pub fn from_equipped(
        arts: impl IntoIterator<Item = u32>,
        traits: impl IntoIterator<Item = u32>,
    ) -> Self {
        let mut seen: BTreeMap<u32, Option<SkillCategory>> = BTreeMap::new();
        for id in arts {
            match seen.get_mut(&id) {
                Some(slot) if *slot != Some(SkillCategory::Arts) => *slot = None,
                Some(_) => {}
                None => {
                    seen.insert(id, Some(SkillCategory::Arts));
                }
            }
        }
        for id in traits {
            match seen.get_mut(&id) {
                Some(slot) if *slot != Some(SkillCategory::Traits) => *slot = None,
                Some(_) => {}
                None => {
                    seen.insert(id, Some(SkillCategory::Traits));
                }
            }
        }
        Self {
            entries: seen
                .into_iter()
                .filter_map(|(id, category)| category.map(|category| (id, category)))
                .collect(),
        }
    }

    /// Adds one verified category.  Used by metadata adapters and contract tests.
    pub fn insert(&mut self, skill_id: u32, category: SkillCategory) {
        self.entries.insert(skill_id, category);
    }

    pub fn category(&self, skill_id: u32) -> Option<SkillCategory> {
        self.entries.get(&skill_id).copied()
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

/// Complete identity used by one skill edit.
/// Complete identity used by one skill edit.
pub type SkillBinding = RecordBinding;

/// One entry of a skill list.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct SkillEntryDisplay {
    pub skill_id: u32,
    pub name: String,
}

/// One rendered raw skill list.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct SkillListDisplay {
    pub list_idx: usize,
    pub role: SkillListRole,
    pub title: String,
    pub skills: Vec<SkillEntryDisplay>,
}

/// Whether a section exists at all, exists empty, or carries entries.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SkillSectionState {
    Missing,
    Empty,
    Present(usize),
}

/// Converts full-width ASCII (used by the game's raw SID tags) to half-width.
fn halfwidth_ascii(text: &str) -> String {
    text.chars()
        .map(|character| {
            let code = character as u32;
            if (0xFF01..=0xFF5E).contains(&code) {
                char::from_u32(code - 0xFEE0).unwrap_or(character)
            } else if code == 0x3000 {
                ' '
            } else {
                character
            }
        })
        .collect()
}

/// Turns a raw catalog tag such as `SID_剣術ＬＶ１` into its readable form (`剣術LV1`).
fn clean_skill_name(name: &str) -> String {
    let stripped = name
        .strip_prefix("SID_")
        .or_else(|| name.strip_prefix("MJID_"))
        .unwrap_or(name);
    halfwidth_ascii(stripped)
        .replace('_', " ")
        .trim()
        .to_string()
}

fn is_unresolved_skill_name(name: &str) -> bool {
    let cleaned = clean_skill_name(name);
    cleaned.is_empty()
        || matches!(
            cleaned.as_str(),
            "Unknown skill" | "未知技能" | "不明なスキル"
        )
        || cleaned.starts_with("Skill 0x")
        || cleaned.starts_with("技能 0x")
        || cleaned.starts_with("スキル 0x")
}

fn display_skill_name(name: &str) -> String {
    clean_skill_name(name)
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// Collects the unit's raw skill lists with their verified role and localized names.
///
/// Only a genuinely present list is returned; a list the record does not carry is absent rather
/// than synthesised as an empty one.  The shared learned list is retained even when empty.
pub fn collect_skill_lists(state: &AppState, unit_idx: usize) -> Vec<SkillListDisplay> {
    let lists = state
        .active_save()
        .and_then(|save| save.unit_at(unit_idx).ok())
        .map(|unit| unit.skill_lists)
        .unwrap_or_default();
    lists
        .into_iter()
        .enumerate()
        .map(|(slot, skills)| SkillListDisplay {
            list_idx: slot,
            role: SkillListRole::from_index(slot),
            title: skill_list_title(state, slot),
            skills: skills
                .into_iter()
                .map(|skill_id| SkillEntryDisplay {
                    skill_id,
                    name: state.skill_name(skill_id),
                })
                .collect(),
        })
        .collect()
}

fn skill_list_title(state: &AppState, list_idx: usize) -> String {
    // The advanced block supplies the "Skill lists" heading and read-only state. Keeping the
    // per-list localized title here makes the old list-3 wording visible only as raw data,
    // never as a primary learned destination.
    state.t(&format!("skill_lists.list_{list_idx}"))
}

/// Distinguishes a missing section from a present but empty list.
pub fn skill_section_state(lists: &[SkillListDisplay], list_idx: usize) -> SkillSectionState {
    match lists.iter().find(|list| list.list_idx == list_idx) {
        None => SkillSectionState::Missing,
        Some(list) if list.skills.is_empty() => SkillSectionState::Empty,
        Some(list) => SkillSectionState::Present(list.skills.len()),
    }
}

/// One learned entry projected into a destination or the unclassified block.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct LearnedEntry {
    pub entry_index: usize,
    pub skill_id: u32,
    pub category: Option<SkillCategory>,
}

/// The shared list 5 entries, in record order.
pub fn shared_learned_entries(lists: &[SkillListDisplay]) -> Vec<LearnedEntry> {
    lists
        .iter()
        .find(|list| list.role.is_shared_learned())
        .map(|list| {
            list.skills
                .iter()
                .enumerate()
                .map(|(entry_index, entry)| LearnedEntry {
                    entry_index,
                    skill_id: entry.skill_id,
                    category: None,
                })
                .collect()
        })
        .unwrap_or_default()
}

/// Projects the same shared learned list into one destination.
pub fn project_learned_for_destination(
    learned: &[LearnedEntry],
    index: &SkillCategoryIndex,
    destination: SkillDestination,
) -> Vec<LearnedEntry> {
    learned
        .iter()
        .filter_map(|entry| {
            let category = index.category(entry.skill_id)?;
            (category.destination() == Some(destination)).then_some(LearnedEntry {
                category: Some(category),
                ..*entry
            })
        })
        .collect()
}

/// Learned entries whose category is not verified.  They stay visible instead of disappearing.
pub fn unclassified_learned_entries(
    learned: &[LearnedEntry],
    index: &SkillCategoryIndex,
) -> Vec<LearnedEntry> {
    learned
        .iter()
        .copied()
        .filter(|entry| index.category(entry.skill_id).is_none())
        .collect()
}

/// Whether `skill_id` is currently equipped in either verified equipped list.
pub fn equipped_skill_ids(lists: &[SkillListDisplay]) -> BTreeSet<u32> {
    lists
        .iter()
        .filter(|list| list.role.allows_replace())
        .flat_map(|list| list.skills.iter().map(|entry| entry.skill_id))
        .collect()
}

fn learned_ids_from_displays(lists: &[SkillListDisplay]) -> BTreeSet<u32> {
    lists
        .iter()
        .find(|list| list.role.is_shared_learned())
        .map(|list| list.skills.iter().map(|entry| entry.skill_id).collect())
        .unwrap_or_default()
}

/// A typed skill edit target captured when the picker opens.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SkillEditAction {
    ReplaceEquipped { entry_index: usize, current_id: u32 },
    AddLearned,
}

/// One open picker's stable target.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct SkillTarget {
    pub binding: SkillBinding,
    pub destination: SkillDestination,
    pub action: SkillEditAction,
    pub list_idx: usize,
    pub request_id: u64,
}

/// A closed picker's focus request.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct SkillFocusTarget {
    pub binding: SkillBinding,
    pub destination: SkillDestination,
    pub list_idx: usize,
    pub entry_idx: Option<usize>,
}

pub fn skill_focus_matches(
    requested: Option<SkillFocusTarget>,
    binding: SkillBinding,
    destination: SkillDestination,
    list_idx: usize,
    entry_idx: Option<usize>,
) -> bool {
    requested
        == Some(SkillFocusTarget {
            binding,
            destination,
            list_idx,
            entry_idx,
        })
}

/// One candidate before it is offered to the picker.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct SkillCandidate {
    pub skill_id: u32,
    pub category: Option<SkillCategory>,
    pub learned: bool,
}

/// Candidate availability for the open action.
pub fn skill_candidate_availability(
    candidate: SkillCandidate,
    index: &SkillCategoryIndex,
    destination: SkillDestination,
    action: SkillEditAction,
    learned_ids: &BTreeSet<u32>,
) -> CandidateAvailability {
    match action {
        SkillEditAction::AddLearned => {
            if learned_ids.contains(&candidate.skill_id) {
                CandidateAvailability::Disabled
            } else if candidate.category.is_none() {
                CandidateAvailability::Unknown(CandidateUnknownReason::MissingMetadata)
            } else {
                CandidateAvailability::Available
            }
        }
        SkillEditAction::ReplaceEquipped { current_id, .. } => {
            if candidate.skill_id == current_id {
                return CandidateAvailability::Disabled;
            }
            match index.category(candidate.skill_id) {
                None => CandidateAvailability::Unknown(CandidateUnknownReason::MissingMetadata),
                Some(category) if category.destination() == Some(destination) => {
                    CandidateAvailability::Available
                }
                Some(SkillCategory::Other) => CandidateAvailability::Disabled,
                Some(_) => CandidateAvailability::Disabled,
            }
        }
    }
}

/// Exact reason a skill action is refused before a writer runs.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SkillPlanError {
    StaleBinding,
    MissingList { list_idx: usize },
    DerivedList { list_idx: usize },
    MissingEntry,
    Duplicate,
    EquippedLinked { entry_index: usize },
}

impl SkillPlanError {
    pub const fn locale_key(self) -> &'static str {
        match self {
            Self::StaleBinding => "editor.action_error.stale.binding_changed",
            Self::MissingList { .. } => "units.skills_error_missing_list",
            Self::DerivedList { .. } => "units.skills_error_derived_list",
            Self::MissingEntry => "units.skills_error_missing_entry",
            Self::Duplicate => "units.skills_error_duplicate",
            Self::EquippedLinked { .. } => "units.skills_error_equipped",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::StaleBinding => "stale skill binding",
            Self::MissingList { .. } => "skill list does not exist",
            Self::DerivedList { .. } => "derived or unknown skill list is read-only",
            Self::MissingEntry => "skill entry no longer exists",
            Self::Duplicate => "skill is already in the shared learned list",
            Self::EquippedLinked { .. } => {
                "learned skill is still equipped and has no verified linked plan"
            }
        }
    }
}

/// Why a skill target cannot publish a write in this scope.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SkillWriteBlock {
    ReadOnlyFile,
    SectionMissing,
    UnsupportedCapacity,
}

/// Format-safety write capability for skill edits.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct SkillWriteGate {
    pub blocked: Option<SkillWriteBlock>,
}

impl SkillWriteGate {
    pub const fn editable() -> Self {
        Self { blocked: None }
    }

    pub fn for_state(state: &AppState, lists: &[SkillListDisplay], list_idx: usize) -> Self {
        if state.active_save().is_none() {
            return Self {
                blocked: Some(SkillWriteBlock::ReadOnlyFile),
            };
        }
        if lists.get(list_idx).is_none() && list_idx != 5 {
            return Self {
                blocked: Some(SkillWriteBlock::SectionMissing),
            };
        }
        if lists
            .iter()
            .find(|list| list.list_idx == list_idx)
            .is_some_and(|list| {
                list.role.allows_replace() && list.skills.len() > EQUIPPED_SKILL_CAPACITY
            })
        {
            return Self {
                blocked: Some(SkillWriteBlock::UnsupportedCapacity),
            };
        }
        Self { blocked: None }
    }

    pub const fn allows_write(self) -> bool {
        self.blocked.is_none()
    }
}

/// A skill mutation requested by the picker or row menu.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SkillIntent {
    ReplaceEquipped {
        list_idx: usize,
        entry_index: usize,
        current_id: u32,
        skill_id: u32,
    },
    AddLearned {
        skill_id: u32,
    },
    RemoveLearned {
        entry_index: usize,
    },
}

/// A validated, minimal write.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct SkillWrite {
    pub list_idx: usize,
    pub entry_index: Option<usize>,
    pub skill_id: u32,
}

/// Validates one intent against the observed raw lists and binding.
pub fn plan_skill_action(
    binding: SkillBinding,
    current_binding: SkillBinding,
    lists: &[Vec<u32>],
    intent: SkillIntent,
) -> Result<SkillWrite, SkillPlanError> {
    if binding != current_binding {
        return Err(SkillPlanError::StaleBinding);
    }
    let equipped = |id: u32| {
        lists.first().is_some_and(|list| list.contains(&id))
            || lists.get(1).is_some_and(|list| list.contains(&id))
    };
    match intent {
        SkillIntent::ReplaceEquipped {
            list_idx,
            entry_index,
            current_id,
            skill_id,
        } => {
            if !SkillListRole::from_index(list_idx).allows_replace() {
                return Err(SkillPlanError::DerivedList { list_idx });
            }
            let list = lists
                .get(list_idx)
                .ok_or(SkillPlanError::MissingList { list_idx })?;
            if entry_index >= list.len() {
                return Err(SkillPlanError::MissingEntry);
            }
            if list[entry_index] != current_id {
                return Err(SkillPlanError::MissingEntry);
            }
            Ok(SkillWrite {
                list_idx,
                entry_index: Some(entry_index),
                skill_id,
            })
        }
        SkillIntent::AddLearned { skill_id } => {
            let list_idx = 5usize;
            let list = lists
                .get(list_idx)
                .ok_or(SkillPlanError::MissingList { list_idx })?;
            if list.contains(&skill_id) {
                return Err(SkillPlanError::Duplicate);
            }
            Ok(SkillWrite {
                list_idx,
                entry_index: None,
                skill_id,
            })
        }
        SkillIntent::RemoveLearned { entry_index } => {
            let list_idx = 5usize;
            let list = lists
                .get(list_idx)
                .ok_or(SkillPlanError::MissingList { list_idx })?;
            let skill_id = *list.get(entry_index).ok_or(SkillPlanError::MissingEntry)?;
            if equipped(skill_id) {
                return Err(SkillPlanError::EquippedLinked { entry_index });
            }
            Ok(SkillWrite {
                list_idx,
                entry_index: Some(entry_index),
                skill_id,
            })
        }
    }
}

/// Applies a validated skill mutation to an in-memory copy.  Failures leave the input untouched.
pub fn apply_skill_plan(
    binding: SkillBinding,
    current_binding: SkillBinding,
    lists: &[Vec<u32>],
    intent: SkillIntent,
) -> Result<Vec<Vec<u32>>, SkillPlanError> {
    let write = plan_skill_action(binding, current_binding, lists, intent)?;
    let mut next = lists.to_vec();
    if next.len() <= write.list_idx {
        next.resize_with(write.list_idx + 1, Vec::new);
    }
    match intent {
        SkillIntent::ReplaceEquipped {
            list_idx,
            entry_index,
            skill_id,
            ..
        } => {
            let entry = next
                .get_mut(list_idx)
                .and_then(|list| list.get_mut(entry_index))
                .ok_or(SkillPlanError::MissingEntry)?;
            *entry = skill_id;
        }
        SkillIntent::AddLearned { skill_id } => {
            next[write.list_idx].push(skill_id);
        }
        SkillIntent::RemoveLearned { entry_index } => {
            if entry_index >= next[write.list_idx].len() {
                return Err(SkillPlanError::MissingEntry);
            }
            next[write.list_idx].remove(entry_index);
        }
    }
    Ok(next)
}

fn skill_write_block_message(state: &AppState, gate: SkillWriteGate) -> String {
    match gate.blocked {
        None => String::new(),
        Some(SkillWriteBlock::ReadOnlyFile) => state.t("editor.readonly.read_only"),
        Some(SkillWriteBlock::SectionMissing) => state
            .t("editor.readonly.unknown_reason.missing_metadata")
            .replace("{subject}", &state.t("units.skills_title")),
        Some(SkillWriteBlock::UnsupportedCapacity) => state.t("catalog.skill_capacity_readonly"),
    }
}

/// Renders one or more independent skill destinations for `unit_idx`.
#[allow(clippy::too_many_arguments)]
fn render_unit_skills_inner(
    state: Stored<AppState>,
    feedback: FeedbackStore,
    is_dirty: Signal<bool>,
    unit_idx: usize,
    _wide: bool,
    target: Signal<Option<SkillTarget>>,
    query: Signal<String>,
    restore_focus: Signal<Option<SkillFocusTarget>>,
) -> impl IntoElement {
    let preferences = PreferencesStore::for_state(state);
    let skills_rev = signal(0u64);
    let columns = signal(1u16);

    view().flex_col().w_full().child(dynamic(move || {
        let _ = skills_rev.get();
        let lists = state.with(|s| collect_skill_lists(s, unit_idx));
        let record_id = state.with(|s| s.unit_record_id(unit_idx));
        let binding = state.with(|s| {
            record_id.and_then(|record_id| SkillBinding::capture(s, unit_idx, record_id))
        });
        let total: usize = lists.iter().map(|list| list.skills.len()).sum();

        let index = SkillCategoryIndex::from_equipped(
            lists
                .iter()
                .find(|list| list.role == SkillListRole::EquippedArts)
                .into_iter()
                .flat_map(|list| list.skills.iter().map(|entry| entry.skill_id)),
            lists
                .iter()
                .find(|list| list.role == SkillListRole::EquippedTraits)
                .into_iter()
                .flat_map(|list| list.skills.iter().map(|entry| entry.skill_id)),
        );
        let learned = shared_learned_entries(&lists);
        let equipped = equipped_skill_ids(&lists);
        let unclassified = unclassified_learned_entries(&learned, &index);

        let body = if lists.is_empty() {
            view()
                .flex_col()
                .gap_2()
                .child(
                    text(move || preferences.text("units.skills_empty"))
                        .text_xs()
                        .text_color(colors::TEXT_MUTED),
                )
                .into_element()
        } else {
            let mut content = view()
                .grid()
                .grid_cols(move || columns.get())
                .w_full()
                .gap_4()
                .on_layout(move |bounds: &Bounds<Points>| {
                    let next = if bounds.size.width.0 >= SKILL_COLUMNS_MIN_WIDTH {
                        2
                    } else {
                        1
                    };
                    if columns.get_untracked() != next {
                        columns.set(next);
                    }
                });
            for destination in [SkillDestination::Arts, SkillDestination::Traits] {
                content = content.child(render_destination(
                    state,
                    feedback,
                    is_dirty,
                    skills_rev,
                    unit_idx,
                    binding,
                    &lists,
                    &learned,
                    &index,
                    &equipped,
                    destination,
                    target,
                    query,
                    restore_focus,
                ));
            }
            let mut body = view().flex_col().w_full().gap_2();
            if total == 0 {
                body = body.child(
                    text(move || preferences.text("units.skills_empty"))
                        .text_xs()
                        .text_color(colors::TEXT_MUTED),
                );
            }
            body = body.child(content);
            if !unclassified.is_empty() {
                body = body.child(render_unclassified_block(
                    state,
                    feedback,
                    is_dirty,
                    skills_rev,
                    unit_idx,
                    binding,
                    &lists,
                    &index,
                    &equipped,
                    target,
                    query,
                    restore_focus,
                ));
            }
            let advanced: Vec<_> = lists
                .iter()
                .filter(|list| list.role.is_advanced_only())
                .cloned()
                .collect();
            if !advanced.is_empty() {
                body = body.child(render_advanced_lists(state, &advanced));
            }
            view()
                .flex_col()
                .gap_2()
                .child(body)
                .child(
                    text(move || preferences.text("units.skills_edit_hint"))
                        .text_xs()
                        .text_color(colors::TEXT_MUTED),
                )
                .into_element()
        };

        view()
            .flex_col()
            .w_full()
            .child(form_section_with_action(
                move || preferences.text("units.skills_title"),
                move || {
                    preferences
                        .text("units.skills_count")
                        .replace("{count}", &total.to_string())
                },
                view(),
                body,
            ))
            .child(render_skill_picker_modal(
                state,
                feedback,
                is_dirty,
                skills_rev,
                target,
                query,
                restore_focus,
                unit_idx,
                lists,
                index,
            ))
    }))
}

/// Renders both verified skill destinations with one shared catalog inspector.
#[allow(clippy::too_many_arguments)]
pub fn render_unit_skills(
    state: Stored<AppState>,
    feedback: FeedbackStore,
    is_dirty: Signal<bool>,
    unit_idx: usize,
    wide: bool,
    target: Signal<Option<SkillTarget>>,
    query: Signal<String>,
    restore_focus: Signal<Option<SkillFocusTarget>>,
) -> impl IntoElement {
    render_unit_skills_inner(
        state,
        feedback,
        is_dirty,
        unit_idx,
        wide,
        target,
        query,
        restore_focus,
    )
}

/// One destination card: its verified equipped list plus the shared learned projection.
#[allow(clippy::too_many_arguments)]
fn render_destination(
    state: Stored<AppState>,
    feedback: FeedbackStore,
    is_dirty: Signal<bool>,
    skills_rev: Signal<u64>,
    unit_idx: usize,
    binding: Option<SkillBinding>,
    lists: &[SkillListDisplay],
    learned: &[LearnedEntry],
    index: &SkillCategoryIndex,
    equipped: &BTreeSet<u32>,
    destination: SkillDestination,
    target: Signal<Option<SkillTarget>>,
    query: Signal<String>,
    restore_focus: Signal<Option<SkillFocusTarget>>,
) -> impl IntoElement {
    let preferences = PreferencesStore::for_state(state);
    let equipped_key = destination.equipped_list_key();
    let projected = project_learned_for_destination(learned, index, destination);
    let equipped_list = lists
        .iter()
        .find(|list| list.role.destination() == Some(destination));
    let equipped_count = equipped_list.map_or(0, |list| list.skills.len());
    let capacity = format!("{equipped_count}/{EQUIPPED_SKILL_CAPACITY}");

    let equipped_rows = match equipped_list {
        Some(list) if list.skills.len() > EQUIPPED_SKILL_CAPACITY => {
            let list_idx = list.list_idx;
            let entries = Rc::new(list.skills.clone());
            let keys = entries
                .iter()
                .enumerate()
                .map(|(index, entry)| (index, entry.skill_id))
                .collect::<Vec<_>>();
            view()
                .test_id(match destination {
                    SkillDestination::Arts => "unit-equipped-arts",
                    SkillDestination::Traits => "unit-equipped-traits",
                })
                .flex_col()
                .flex_none()
                .h(px(EQUIPPED_SKILL_CAPACITY as f32 * SKILL_ROW_HEIGHT))
                .child(
                    crate::ui::ui_virtual_list(equipped_count, move |position| {
                        let entries = Rc::clone(&entries);
                        dynamic(move || {
                            let entry_idx = position.index();
                            render_skill_row(
                                state,
                                feedback,
                                is_dirty,
                                skills_rev,
                                unit_idx,
                                binding,
                                target,
                                query,
                                restore_focus,
                                destination,
                                list_idx,
                                entry_idx,
                                entries[entry_idx].clone(),
                                false,
                                false,
                                false,
                            )
                        })
                    })
                    .keys(move || keys.clone())
                    .test_id(match destination {
                        SkillDestination::Arts => "unit-equipped-arts-scroll",
                        SkillDestination::Traits => "unit-equipped-traits-scroll",
                    })
                    .estimated_item_size(px(SKILL_ROW_HEIGHT)),
                )
                .into_element()
        }
        Some(list) if !list.skills.is_empty() => view()
            .flex_col()
            .children(list.skills.iter().enumerate().map(|(entry_idx, entry)| {
                render_skill_row(
                    state,
                    feedback,
                    is_dirty,
                    skills_rev,
                    unit_idx,
                    binding,
                    target,
                    query,
                    restore_focus,
                    destination,
                    list.list_idx,
                    entry_idx,
                    entry.clone(),
                    true,
                    false,
                    false,
                )
            }))
            .into_element(),
        Some(_) => text(move || preferences.text("editor.readonly.unknown"))
            .text_xs()
            .text_color(colors::TEXT_MUTED)
            .into_element(),
        None => text(move || {
            preferences
                .text("editor.readonly.unknown_reason.missing_metadata")
                .replace("{subject}", &preferences.text(equipped_key))
        })
        .text_xs()
        .text_color(colors::STATUS_WARNING)
        .into_element(),
    };

    let learned_state = skill_section_state(lists, 5);
    let learned_rows = if projected.is_empty() {
        let note = move || match learned_state {
            SkillSectionState::Missing => preferences
                .text("editor.readonly.unknown_reason.missing_metadata")
                .replace("{subject}", &preferences.text("skill_lists.list_5")),
            _ => preferences.text("editor.readonly.unknown"),
        };
        text(note)
            .text_xs()
            .text_color(colors::TEXT_MUTED)
            .into_element()
    } else {
        let entries = Rc::new(projected);
        let keys = entries
            .iter()
            .map(|entry| (entry.entry_index, entry.skill_id))
            .collect::<Vec<_>>();
        let count = entries.len();
        let equipped = equipped.clone();
        view()
            .test_id(match destination {
                SkillDestination::Arts => "unit-learned-arts",
                SkillDestination::Traits => "unit-learned-traits",
            })
            .flex_col()
            .flex_none()
            .h(px(
                count.min(SKILL_LIST_VISIBLE_ROWS) as f32 * SKILL_ROW_HEIGHT
            ))
            .child(
                crate::ui::ui_virtual_list(count, move |position| {
                    let entries = Rc::clone(&entries);
                    let equipped = equipped.clone();
                    dynamic(move || {
                        let entry = &entries[position.index()];
                        let display = SkillEntryDisplay {
                            skill_id: entry.skill_id,
                            name: state.with(|s| s.skill_name(entry.skill_id)),
                        };
                        render_skill_row(
                            state,
                            feedback,
                            is_dirty,
                            skills_rev,
                            unit_idx,
                            binding,
                            target,
                            query,
                            restore_focus,
                            destination,
                            5,
                            entry.entry_index,
                            display,
                            false,
                            true,
                            equipped.contains(&entry.skill_id),
                        )
                    })
                })
                .keys(move || keys.clone())
                .estimated_item_size(px(SKILL_ROW_HEIGHT)),
            )
            .into_element()
    };

    let add = binding.filter(|_| learned_state != SkillSectionState::Missing);
    let add_ref = element_ref();
    effect(move || {
        if let Some(binding) = binding
            && skill_focus_matches(restore_focus.get(), binding, destination, 5, None)
        {
            restore_focus.set(None);
            add_ref.focus();
        }
    });
    let add_button = match add {
        Some(binding) => ui_button(
            move || preferences.text("units.skills_add"),
            ButtonVariant::Secondary,
            ButtonSize::Sm,
            move || {
                restore_focus.set(None);
                query.set(String::new());
                target.set(Some(SkillTarget {
                    binding,
                    destination,
                    action: SkillEditAction::AddLearned,
                    list_idx: 5,
                    request_id: 1,
                }));
            },
        )
        .element_ref(&add_ref)
        .into_element(),
        None => view().into_element(),
    };

    view()
        .test_id(match destination {
            SkillDestination::Arts => "unit-skills-arts",
            SkillDestination::Traits => "unit-skills-traits",
        })
        .flex_col()
        .min_w(px(0.0))
        .gap_2()
        .p_2()
        .rounded_md()
        .bg(colors::BG_CARD_SUBTLE)
        .border(px(1.0))
        .border_color(colors::BORDER_SUBTLE)
        .child(
            view()
                .flex_row()
                .items_center()
                .justify_between()
                .gap_2()
                .child(
                    text(move || preferences.text(destination.locale_key()))
                        .flex_1()
                        .min_w(px(0.0))
                        .truncate()
                        .text_base()
                        .font_weight(FontWeight::BOLD)
                        .text_color(colors::TEXT_HEADING),
                )
                .child(ui_badge(capacity, BadgeVariant::Default)),
        )
        .child(
            view().flex_row().items_center().justify_between().child(
                text(move || preferences.text(equipped_key))
                    .text_sm()
                    .font_weight(FontWeight::BOLD)
                    .text_color(colors::TEXT_SECONDARY),
            ),
        )
        .child(equipped_rows)
        .child(
            view()
                .flex_row()
                .items_center()
                .justify_between()
                .child(
                    text(move || preferences.text("skill_lists.list_5"))
                        .text_sm()
                        .font_weight(FontWeight::BOLD)
                        .text_color(colors::TEXT_SECONDARY),
                )
                .child(add_button),
        )
        .child(learned_rows)
        .into_element()
}

/// The shared unclassified learned block keeps entries visible without inventing a category.
#[allow(clippy::too_many_arguments)]
fn render_unclassified_block(
    state: Stored<AppState>,
    feedback: FeedbackStore,
    is_dirty: Signal<bool>,
    skills_rev: Signal<u64>,
    unit_idx: usize,
    binding: Option<SkillBinding>,
    lists: &[SkillListDisplay],
    index: &SkillCategoryIndex,
    equipped: &BTreeSet<u32>,
    target: Signal<Option<SkillTarget>>,
    query: Signal<String>,
    restore_focus: Signal<Option<SkillFocusTarget>>,
) -> impl IntoElement {
    let preferences = PreferencesStore::for_state(state);
    let learned = shared_learned_entries(lists);
    let unclassified = unclassified_learned_entries(&learned, index);
    let count = unclassified.len();
    let keys = unclassified
        .iter()
        .map(|entry| (entry.entry_index, entry.skill_id))
        .collect::<Vec<_>>();
    let entries = Rc::new(unclassified);
    let equipped = equipped.clone();
    view()
        .flex_col()
        .w_full()
        .gap_1()
        .p_2()
        .rounded_md()
        .bg(colors::BG_CARD_SUBTLE)
        .border(px(1.0))
        .border_color(colors::BORDER_SUBTLE)
        .child(
            view()
                .flex_row()
                .items_center()
                .justify_between()
                .child(
                    text(move || preferences.text("skill_lists.list_5"))
                        .text_xs()
                        .font_weight(FontWeight::BOLD)
                        .text_color(colors::TEXT_SECONDARY),
                )
                .child(ui_badge(
                    move || preferences.text("editor.readonly.unknown"),
                    BadgeVariant::Default,
                )),
        )
        .child(
            text(move || {
                preferences
                    .text("editor.readonly.unknown_reason.unknown_value")
                    .replace("{subject}", &preferences.text("skill_lists.list_5"))
            })
            .text_xs()
            .text_color(colors::TEXT_MUTED),
        )
        .child(
            view()
                .test_id("unit-learned-unclassified")
                .flex_col()
                .flex_none()
                .h(px(
                    count.min(SKILL_LIST_VISIBLE_ROWS) as f32 * SKILL_ROW_HEIGHT
                ))
                .child(
                    crate::ui::ui_virtual_list(count, move |position| {
                        let entries = Rc::clone(&entries);
                        let equipped = equipped.clone();
                        dynamic(move || {
                            let entry = &entries[position.index()];
                            let display = SkillEntryDisplay {
                                skill_id: entry.skill_id,
                                name: state.with(|s| s.skill_name(entry.skill_id)),
                            };
                            render_skill_row(
                                state,
                                feedback,
                                is_dirty,
                                skills_rev,
                                unit_idx,
                                binding,
                                target,
                                query,
                                restore_focus,
                                SkillDestination::Arts,
                                5,
                                entry.entry_index,
                                display,
                                false,
                                true,
                                equipped.contains(&entry.skill_id),
                            )
                        })
                    })
                    .keys(move || keys.clone())
                    .estimated_item_size(px(SKILL_ROW_HEIGHT)),
                ),
        )
        .into_element()
}

/// Advanced raw lists: present for inspection only, with no add/remove entry point.
fn render_advanced_lists(state: Stored<AppState>, lists: &[SkillListDisplay]) -> impl IntoElement {
    let preferences = PreferencesStore::for_state(state);
    view()
        .flex_col()
        .w_full()
        .gap_1()
        .p_2()
        .rounded_md()
        .bg(colors::BG_CARD_SUBTLE)
        .border(px(1.0))
        .border_color(colors::BORDER_SUBTLE)
        .child(
            view()
                .flex_row()
                .items_center()
                .justify_between()
                .child(
                    text(move || preferences.text("units.advanced_skill_lists"))
                        .text_xs()
                        .font_weight(FontWeight::BOLD)
                        .text_color(colors::TEXT_SECONDARY),
                )
                .child(ui_badge(
                    move || preferences.text("editor.readonly.read_only"),
                    BadgeVariant::Warning,
                )),
        )
        .children(lists.iter().map(|list| {
            let list_idx = list.list_idx;
            let entries = Rc::new(list.skills.clone());
            let count = entries.len();
            let keys = entries
                .iter()
                .enumerate()
                .map(|(index, entry)| (index, entry.skill_id))
                .collect::<Vec<_>>();
            view()
                .flex_col()
                .w_full()
                .gap_1()
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .child(
                            text(move || preferences.text(&format!("skill_lists.list_{list_idx}")))
                                .text_xs()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(colors::TEXT_SECONDARY),
                        )
                        .child(ui_badge(
                            list.skills.len().to_string(),
                            BadgeVariant::Default,
                        )),
                )
                .child(
                    view()
                        .test_id(&format!("unit-raw-skill-list-{list_idx}"))
                        .flex_col()
                        .flex_none()
                        .h(px(
                            count.min(SKILL_LIST_VISIBLE_ROWS) as f32 * SKILL_ROW_HEIGHT
                        ))
                        .child(
                            crate::ui::ui_virtual_list(count, move |position| {
                                let entries = Rc::clone(&entries);
                                text(move || {
                                    preferences.language.get();
                                    let entry = &entries[position.index()];
                                    let raw = state.with(|app| app.skill_name(entry.skill_id));
                                    if is_unresolved_skill_name(&raw) {
                                        preferences.text("catalog.unknown_skill")
                                    } else {
                                        display_skill_name(&raw)
                                    }
                                })
                                .test_id(&format!("unit-raw-skill-{list_idx}-{}", position.index()))
                                .truncate()
                                .h(px(SKILL_ROW_HEIGHT))
                                .text_xs()
                                .text_color(colors::TEXT_MUTED)
                            })
                            .keys(move || keys.clone())
                            .estimated_item_size(px(SKILL_ROW_HEIGHT)),
                        ),
                )
        }))
        .into_element()
}

/// One skill entry row: its localized name and the actions valid for its verified role.
#[allow(clippy::too_many_arguments)]
fn render_skill_row(
    state: Stored<AppState>,
    feedback: FeedbackStore,
    is_dirty: Signal<bool>,
    skills_rev: Signal<u64>,
    unit_idx: usize,
    binding: Option<SkillBinding>,
    target: Signal<Option<SkillTarget>>,
    query: Signal<String>,
    restore_focus: Signal<Option<SkillFocusTarget>>,
    destination: SkillDestination,
    list_idx: usize,
    entry_idx: usize,
    entry: SkillEntryDisplay,
    can_change: bool,
    show_remove: bool,
    is_equipped: bool,
) -> impl IntoElement {
    let preferences = PreferencesStore::for_state(state);
    let current_id = entry.skill_id;
    let name = move || {
        preferences.language.get();
        let raw = state.with(|app| app.skill_name(current_id));
        if is_unresolved_skill_name(&raw) {
            preferences.text("catalog.unknown_skill")
        } else {
            display_skill_name(&raw)
        }
    };
    let edit_ref = element_ref();
    effect(move || {
        if let Some(binding) = binding
            && skill_focus_matches(
                restore_focus.get(),
                binding,
                destination,
                list_idx,
                Some(entry_idx),
            )
        {
            restore_focus.set(None);
            edit_ref.focus();
        }
    });
    let is_editing = move || {
        binding.is_some_and(|binding| {
            target.get()
                == Some(SkillTarget {
                    binding,
                    destination,
                    action: SkillEditAction::ReplaceEquipped {
                        entry_index: entry_idx,
                        current_id,
                    },
                    list_idx,
                    request_id: 1,
                })
        })
    };
    let change_button = ui_button(
        move || {
            preferences.text(if is_editing() {
                "action.cancel"
            } else {
                "units.skills_edit"
            })
        },
        ButtonVariant::Ghost,
        ButtonSize::Sm,
        move || {
            if is_editing() {
                if let Some(binding) = binding {
                    restore_focus.set(Some(SkillFocusTarget {
                        binding,
                        destination,
                        list_idx,
                        entry_idx: Some(entry_idx),
                    }));
                }
                target.set(None);
            } else if let Some(binding) = binding {
                restore_focus.set(None);
                query.set(String::new());
                target.set(Some(SkillTarget {
                    binding,
                    destination,
                    action: SkillEditAction::ReplaceEquipped {
                        entry_index: entry_idx,
                        current_id,
                    },
                    list_idx,
                    request_id: 1,
                }));
            }
        },
    )
    .disabled(!can_change || binding.is_none());
    let remove = if show_remove && !is_equipped {
        Some(
            ui_icon_button(
                move || {
                    let remove_label = preferences.text("units.skills_delete");
                    if is_equipped {
                        let hint = preferences.text("units.skills_unequip_first");
                        format!("{remove_label} — {hint}")
                    } else {
                        remove_label
                    }
                },
                view()
                    .text_color(colors::TEXT_DANGER)
                    .child(icon_close(14.0)),
                move || {
                    let Some(expected_binding) = binding else {
                        feedback.error(state.with(|s| s.t("units.skills_edit_failed")));
                        return;
                    };
                    if is_equipped {
                        feedback.error(preferences.text("units.skills_unequip_first"));
                        return;
                    }
                    let result = state.with(|s| {
                        let current =
                            SkillBinding::capture(s, unit_idx, expected_binding.record_id());
                        if current != Some(expected_binding) {
                            return Err(s.t("editor.action_error.stale.binding_changed"));
                        }
                        let raw_lists: Vec<Vec<u32>> = s
                            .active_save()
                            .and_then(|f| f.unit_at(unit_idx).ok())
                            .map(|u| u.skill_lists.clone())
                            .unwrap_or_default();
                        if let Err(err) = plan_skill_action(
                            expected_binding,
                            expected_binding,
                            &raw_lists,
                            SkillIntent::RemoveLearned {
                                entry_index: entry_idx,
                            },
                        ) {
                            return Err(s.t(err.locale_key()));
                        }
                        s.remove_unit_skill(expected_binding.record_id(), list_idx, entry_idx)
                    });
                    is_dirty.set(state.with(|s| s.is_dirty()));
                    match result {
                        Ok(()) => {
                            feedback.success(state.with(|s| s.t("units.skills_updated")));
                            skills_rev.update(|r| *r = r.wrapping_add(1));
                        }
                        Err(msg) => {
                            tracing::warn!(error = %msg, "remove learned skill failed");
                            feedback.error(state.with(|state| state.t("units.skills_edit_failed")));
                        }
                    }
                },
            )
            .disabled(is_equipped || binding.is_none())
            .into_element(),
        )
    } else {
        None
    };

    view()
        .test_id(&format!("unit-skill-{list_idx}-{entry_idx}"))
        .flex_col()
        .w_full()
        .min_h(px(SKILL_ROW_HEIGHT))
        .justify_center()
        .gap_1()
        .border_b_1()
        .border_color(colors::BORDER_SUBTLE)
        .pb_1()
        .child(
            view()
                .flex_row()
                .items_center()
                .justify_between()
                .min_w(px(0.0))
                .gap_2()
                .child(
                    view().flex_col().flex_1().min_w(px(0.0)).child(
                        text(name)
                            .min_w(px(0.0))
                            .truncate()
                            .text_sm()
                            .text_color(colors::TEXT_PRIMARY),
                    ),
                )
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap_1()
                        .children(can_change.then(|| change_button.element_ref(&edit_ref)))
                        .children((show_remove && is_equipped).then(|| {
                            ui_badge(
                                move || preferences.text("units.skills_equipped_label"),
                                BadgeVariant::Default,
                            )
                        }))
                        .children(remove),
                ),
        )
}

/// One result row: pointer target plus arrow-key highlight, never an individual Tab stop.
#[allow(clippy::too_many_arguments)]
fn render_picker_preview(
    state: Stored<AppState>,
    feedback: FeedbackStore,
    is_dirty: Signal<bool>,
    skills_rev: Signal<u64>,
    unit_idx: usize,
    picked: SkillTarget,
    target: Signal<Option<SkillTarget>>,
    query: Signal<String>,
    restore_focus: Signal<Option<SkillFocusTarget>>,
    selected: Memo<Option<SkillCandidate>>,
    lists: Vec<SkillListDisplay>,
    category_index: SkillCategoryIndex,
) -> impl IntoElement {
    let preferences = PreferencesStore::for_state(state);
    dynamic(move || {
        preferences.language.get();
        let Some(candidate) = selected.get() else {
            return view().into_element();
        };
        let lists_for_apply = lists.clone();
        let availability = skill_candidate_availability(
            candidate,
            &category_index,
            picked.destination,
            picked.action,
            &learned_ids_from_displays(&lists),
        );
        let (name, action_label, choose_label, gate) = state.with(|s| {
            let raw = s.skill_name(candidate.skill_id);
            let name = if is_unresolved_skill_name(&raw) {
                s.t("catalog.unknown_skill")
            } else {
                display_skill_name(&raw)
            };
            let action_label = match picked.action {
                SkillEditAction::ReplaceEquipped { .. } => s.t("units.skills_edit"),
                SkillEditAction::AddLearned => s.t("units.skills_add"),
            };
            let gate = SkillWriteGate::for_state(s, &lists_for_apply, picked.list_idx);
            (name, action_label, s.t("editor.picker.choose"), gate)
        });
        let action_ready = gate.allows_write() && availability.is_available();
        let block_reason = state.with(|s| {
            if !gate.allows_write() {
                skill_write_block_message(s, gate)
            } else if !availability.is_available() {
                let key = crate::i18n::catalog_candidate_key(&availability);
                s.t(if key.is_empty() {
                    "editor.readonly.read_only"
                } else {
                    key
                })
            } else {
                String::new()
            }
        });
        view()
            .flex_col()
            .w_full()
            .gap_1()
            .p_2()
            .rounded_md()
            .bg(colors::BG_CARD_SUBTLE)
            .border(px(1.0))
            .border_color(colors::BORDER_SUBTLE)
            .child(
                text(name)
                    .text_sm()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(colors::TEXT_PRIMARY),
            )
            .child(
                text(if block_reason.is_empty() {
                    action_label
                } else {
                    format!("{action_label} · {block_reason}")
                })
                .text_xs()
                .text_color(if block_reason.is_empty() {
                    colors::TEXT_SECONDARY
                } else {
                    colors::STATUS_WARNING
                }),
            )
            .child(state.with(|app| {
                crate::ui::catalog_description(
                    app.skill_descriptions(candidate.skill_id),
                    app.t("catalog.no_description"),
                    app.t("catalog.parameters_unresolved"),
                )
            }))
            .child(
                ui_button(
                    choose_label.clone(),
                    ButtonVariant::Primary,
                    ButtonSize::Md,
                    move || {
                        if !action_ready {
                            return;
                        }
                        let result = state.with(|s| {
                            let current =
                                SkillBinding::capture(s, unit_idx, picked.binding.record_id());
                            if current != Some(picked.binding) {
                                return Err(s.t("editor.action_error.stale.binding_changed"));
                            }
                            let raw_lists: Vec<Vec<u32>> = s
                                .active_save()
                                .and_then(|f| f.unit_at(unit_idx).ok())
                                .map(|u| u.skill_lists.clone())
                                .unwrap_or_default();
                            let intent = match picked.action {
                                SkillEditAction::ReplaceEquipped {
                                    entry_index,
                                    current_id,
                                } => SkillIntent::ReplaceEquipped {
                                    list_idx: picked.list_idx,
                                    entry_index,
                                    current_id,
                                    skill_id: candidate.skill_id,
                                },
                                SkillEditAction::AddLearned => SkillIntent::AddLearned {
                                    skill_id: candidate.skill_id,
                                },
                            };
                            if let Err(err) = plan_skill_action(
                                picked.binding,
                                picked.binding,
                                &raw_lists,
                                intent,
                            ) {
                                return Err(s.t(err.locale_key()));
                            }
                            match picked.action {
                                SkillEditAction::ReplaceEquipped { entry_index, .. } => s
                                    .set_unit_skill(
                                        picked.binding.record_id(),
                                        picked.list_idx,
                                        entry_index,
                                        candidate.skill_id,
                                    ),
                                SkillEditAction::AddLearned => s.add_unit_skill(
                                    picked.binding.record_id(),
                                    5,
                                    candidate.skill_id,
                                ),
                            }
                        });
                        is_dirty.set(state.with(|s| s.is_dirty()));
                        match result {
                            Ok(()) => {
                                let focus_entry = match picked.action {
                                    SkillEditAction::ReplaceEquipped { entry_index, .. } => {
                                        Some(entry_index)
                                    }
                                    SkillEditAction::AddLearned => None,
                                };
                                restore_focus.set(Some(SkillFocusTarget {
                                    binding: picked.binding,
                                    destination: picked.destination,
                                    list_idx: picked.list_idx,
                                    entry_idx: focus_entry,
                                }));
                                target.set(None);
                                query.set(String::new());
                                feedback.success(state.with(|s| s.t("units.skills_updated")));
                                skills_rev.update(|r| *r = r.wrapping_add(1));
                            }
                            Err(msg) => {
                                tracing::warn!(error = %msg, "apply skill selection failed");
                                feedback
                                    .error(state.with(|state| state.t("units.skills_edit_failed")));
                            }
                        }
                    },
                )
                .disabled(!action_ready)
                .accessibility_label(move || {
                    if block_reason.is_empty() {
                        Some(choose_label.clone().into())
                    } else {
                        Some(format!("{choose_label} — {block_reason}").into())
                    }
                }),
            )
            .into_element()
    })
}

/// Modal skill search used by both Change and the shared learned Add actions.
#[allow(clippy::too_many_arguments)]
fn render_skill_picker_modal(
    state: Stored<AppState>,
    feedback: FeedbackStore,
    is_dirty: Signal<bool>,
    skills_rev: Signal<u64>,
    target: Signal<Option<SkillTarget>>,
    query: Signal<String>,
    restore_focus: Signal<Option<SkillFocusTarget>>,
    unit_idx: usize,
    lists: Vec<SkillListDisplay>,
    category_index: SkillCategoryIndex,
) -> impl IntoElement {
    let preferences = PreferencesStore::for_state(state);
    when(
        move || target.get().is_some(),
        move || {
            let close: std::rc::Rc<dyn Fn()> = std::rc::Rc::new({
                let target = target;
                let query = query;
                let restore = restore_focus;
                move || {
                    if let Some(picked) = target.get() {
                        restore.set(Some(SkillFocusTarget {
                            binding: picked.binding,
                            destination: picked.destination,
                            list_idx: picked.list_idx,
                            entry_idx: match picked.action {
                                SkillEditAction::ReplaceEquipped { entry_index, .. } => {
                                    Some(entry_index)
                                }
                                SkillEditAction::AddLearned => None,
                            },
                        }));
                    }
                    target.set(None);
                    query.set(String::new());
                }
            });
            ui_sheet(
                signal(true),
                move || preferences.text("units.skills_picker_title"),
                move || preferences.text("action.cancel"),
                {
                    let picked = target.get();
                    picked.map_or_else(
                        || view().into_element(),
                        |picked| {
                            render_inline_picker(
                                state,
                                feedback,
                                is_dirty,
                                skills_rev,
                                picked,
                                target,
                                query,
                                restore_focus,
                                unit_idx,
                                lists.clone(),
                                category_index.clone(),
                            )
                            .into_element()
                        },
                    )
                },
                move || close(),
            )
        },
    )
}

#[allow(clippy::too_many_arguments)]
fn render_inline_picker(
    state: Stored<AppState>,
    feedback: FeedbackStore,
    is_dirty: Signal<bool>,
    skills_rev: Signal<u64>,
    picked: SkillTarget,
    target: Signal<Option<SkillTarget>>,
    query: Signal<String>,
    restore_focus: Signal<Option<SkillFocusTarget>>,
    unit_idx: usize,
    lists: Vec<SkillListDisplay>,
    category_index: SkillCategoryIndex,
) -> impl IntoElement {
    let preferences = PreferencesStore::for_state(state);
    let selected_id = signal(None::<u32>);
    let entries = {
        let lists = lists.clone();
        let category_index = category_index.clone();
        let picker_state = state;
        computed(move || {
            preferences.language.get();
            let raw = query.get().trim().to_lowercase();
            let hex_query = raw
                .strip_prefix("0x")
                .map(str::to_owned)
                .unwrap_or_else(|| raw.clone());
            let hex_mode = !hex_query.is_empty()
                && hex_query.chars().all(|c| c.is_ascii_hexdigit())
                && (raw.starts_with("0x") || hex_query.len() == 8);
            let learned = learned_ids_from_displays(&lists);
            let mut entries: Vec<(SkillCandidate, String, String)> = picker_state.with(|s| {
                s.selectable_skill_ids()
                    .into_iter()
                    .map(|id| {
                        let raw = s.skill_name(id);
                        let display = if is_unresolved_skill_name(&raw) {
                            s.t("catalog.unknown_skill")
                        } else {
                            raw.clone()
                        };
                        (
                            SkillCandidate {
                                skill_id: id,
                                category: category_index.category(id),
                                learned: learned.contains(&id),
                            },
                            raw,
                            display,
                        )
                    })
                    .filter(|(candidate, name, _)| {
                        if raw.is_empty() {
                            true
                        } else if hex_mode {
                            format!("{:08x}", candidate.skill_id).contains(&hex_query)
                        } else {
                            name.to_lowercase().contains(&raw)
                        }
                    })
                    .collect()
            });
            entries.sort_by(|a, b| {
                let a_name = a.1.to_lowercase();
                let b_name = b.1.to_lowercase();
                let a_prefix = !raw.is_empty() && a_name.starts_with(&raw);
                let b_prefix = !raw.is_empty() && b_name.starts_with(&raw);
                b_prefix.cmp(&a_prefix).then_with(|| a_name.cmp(&b_name))
            });
            entries
        })
    };
    let selected_skill = computed(move || {
        let id = selected_id.get()?;
        entries.with(|entries| {
            entries
                .iter()
                .find(|(candidate, _, _)| candidate.skill_id == id)
                .map(|(candidate, _, _)| *candidate)
        })
    });
    let learned = learned_ids_from_displays(&lists);
    let preview_category_index = category_index.clone();
    let choices = computed(move || {
        entries
            .get()
            .into_iter()
            .map(|(candidate, _, display)| {
                let availability = skill_candidate_availability(
                    candidate,
                    &category_index,
                    picked.destination,
                    picked.action,
                    &learned,
                );
                let reason = crate::i18n::catalog_candidate_key(&availability);
                let detail = if reason.is_empty() {
                    String::new()
                } else {
                    preferences.text(reason)
                };
                CatalogChoice {
                    id: candidate.skill_id,
                    label: display_skill_name(&display),
                    detail,
                    availability,
                }
            })
            .collect::<Vec<_>>()
    });
    view()
        .flex_col()
        .flex_1()
        .min_h(px(0.0))
        .w_full()
        .min_w(px(0.0))
        .gap_1()
        .p_2()
        .rounded_md()
        .bg(colors::BG_INPUT)
        .border(px(1.0))
        .border_color(colors::BORDER_DEFAULT)
        .child(catalog_choices(CatalogChoicesProps {
            query,
            choices,
            selected: selected_id,
            search_label: (move || {
                SharedString::from(preferences.text("units.skills_picker_search"))
            })
            .into_reactive()
            .into(),
            empty_label: (move || {
                preferences.language.get();
                SharedString::from(
                    state.with(|app| app.catalog_choices_empty_text("units.skills_picker_empty")),
                )
            })
            .into_reactive()
            .into(),
            test_prefix: "skill-option",
            on_preview: None,
        }))
        .child(render_picker_preview(
            state,
            feedback,
            is_dirty,
            skills_rev,
            unit_idx,
            picked,
            target,
            query,
            restore_focus,
            selected_skill,
            lists,
            preview_category_index,
        ))
        .into_element()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::workspace::{
        DocumentGeneration, DocumentRevision, FileId, FolderGeneration, OpaqueRecordId, SessionId,
        WorkspaceId,
    };

    fn binding(session: u64, revision: u64, record: u64) -> SkillBinding {
        SkillBinding::from_observed(
            WorkspaceId(1),
            SessionId(session),
            FolderGeneration(1),
            FileId(7),
            DocumentGeneration(1),
            DocumentRevision(revision),
            OpaqueRecordId(record),
        )
    }

    fn list_display(list_idx: usize, ids: &[u32]) -> SkillListDisplay {
        SkillListDisplay {
            list_idx,
            role: SkillListRole::from_index(list_idx),
            title: String::new(),
            skills: ids
                .iter()
                .map(|skill_id| SkillEntryDisplay {
                    skill_id: *skill_id,
                    name: String::new(),
                })
                .collect(),
        }
    }

    #[test]
    fn list_roles_follow_the_verified_meanings() {
        assert_eq!(SkillListRole::from_index(0), SkillListRole::EquippedArts);
        assert_eq!(SkillListRole::from_index(1), SkillListRole::EquippedTraits);
        assert_eq!(SkillListRole::from_index(2), SkillListRole::Derived);
        assert_eq!(SkillListRole::from_index(3), SkillListRole::Derived);
        assert_eq!(SkillListRole::from_index(4), SkillListRole::Unknown);
        assert_eq!(SkillListRole::from_index(5), SkillListRole::SharedLearned);
        assert!(!SkillListRole::from_index(3).allows_add_or_remove());
        assert!(SkillListRole::from_index(5).allows_add_or_remove());
    }

    #[test]
    fn missing_and_empty_sections_are_distinct() {
        let lists = vec![list_display(5, &[])];
        assert_eq!(skill_section_state(&lists, 5), SkillSectionState::Empty);
        assert_eq!(skill_section_state(&lists, 3), SkillSectionState::Missing);
    }

    #[test]
    fn the_two_destinations_project_one_shared_learned_list() {
        let lists = vec![
            list_display(0, &[10]),
            list_display(1, &[11]),
            list_display(5, &[10, 11, 12]),
        ];
        let learned = shared_learned_entries(&lists);
        assert_eq!(learned.len(), 3);
        let mut index = SkillCategoryIndex::new();
        index.insert(10, SkillCategory::Arts);
        index.insert(11, SkillCategory::Traits);
        let arts = project_learned_for_destination(&learned, &index, SkillDestination::Arts);
        let traits = project_learned_for_destination(&learned, &index, SkillDestination::Traits);
        assert_eq!(arts.iter().map(|e| e.skill_id).collect::<Vec<_>>(), [10]);
        assert_eq!(traits.iter().map(|e| e.skill_id).collect::<Vec<_>>(), [11]);
        let unclassified = unclassified_learned_entries(&learned, &index);
        assert_eq!(
            unclassified.iter().map(|e| e.skill_id).collect::<Vec<_>>(),
            [12]
        );
        // The projections reference the same list-5 source; no second learned store exists.
        assert_eq!(shared_learned_entries(&lists), learned);
    }

    #[test]
    fn art_candidates_do_not_mix_with_traits() {
        let mut index = SkillCategoryIndex::new();
        index.insert(1, SkillCategory::Arts);
        index.insert(2, SkillCategory::Traits);
        let learned = BTreeSet::new();
        let action = SkillEditAction::ReplaceEquipped {
            entry_index: 0,
            current_id: 0,
        };
        assert_eq!(
            skill_candidate_availability(
                SkillCandidate {
                    skill_id: 1,
                    category: Some(SkillCategory::Arts),
                    learned: false
                },
                &index,
                SkillDestination::Arts,
                action,
                &learned
            ),
            CandidateAvailability::Available
        );
        assert_eq!(
            skill_candidate_availability(
                SkillCandidate {
                    skill_id: 2,
                    category: Some(SkillCategory::Traits),
                    learned: false
                },
                &index,
                SkillDestination::Arts,
                action,
                &learned
            ),
            CandidateAvailability::Disabled
        );
        assert_eq!(
            skill_candidate_availability(
                SkillCandidate {
                    skill_id: 3,
                    category: None,
                    learned: false
                },
                &index,
                SkillDestination::Arts,
                action,
                &learned
            ),
            CandidateAvailability::Unknown(CandidateUnknownReason::MissingMetadata)
        );
    }

    #[test]
    fn learned_add_binds_to_the_shared_list_and_rejects_duplicates() {
        let observed = binding(1, 3, 9);
        let lists = vec![vec![], vec![], vec![], vec![], vec![], vec![10, 11]];
        let learned: BTreeSet<u32> = lists[5].iter().copied().collect();
        assert_eq!(
            skill_candidate_availability(
                SkillCandidate {
                    skill_id: 11,
                    category: None,
                    learned: true
                },
                &SkillCategoryIndex::new(),
                SkillDestination::Arts,
                SkillEditAction::AddLearned,
                &learned
            ),
            CandidateAvailability::Disabled
        );
        let next = apply_skill_plan(
            observed,
            observed,
            &lists,
            SkillIntent::AddLearned { skill_id: 12 },
        )
        .expect("new learned entry");
        assert_eq!(next[5], [10, 11, 12]);
    }

    #[test]
    fn stale_binding_and_derived_lists_are_refused() {
        let observed = binding(1, 3, 9);
        let lists = vec![vec![], vec![], vec![], vec![7], vec![], vec![10]];
        assert_eq!(
            plan_skill_action(
                observed,
                binding(1, 4, 9),
                &lists,
                SkillIntent::AddLearned { skill_id: 12 }
            ),
            Err(SkillPlanError::StaleBinding)
        );
        assert_eq!(
            plan_skill_action(
                observed,
                observed,
                &lists,
                SkillIntent::ReplaceEquipped {
                    list_idx: 3,
                    entry_index: 0,
                    current_id: 7,
                    skill_id: 12
                }
            ),
            Err(SkillPlanError::DerivedList { list_idx: 3 })
        );
    }

    #[test]
    fn removing_an_equipped_learned_entry_needs_a_linked_plan() {
        let observed = binding(1, 3, 9);
        let lists = vec![vec![10], vec![], vec![], vec![], vec![], vec![10, 11]];
        assert_eq!(
            plan_skill_action(
                observed,
                observed,
                &lists,
                SkillIntent::RemoveLearned { entry_index: 0 }
            ),
            Err(SkillPlanError::EquippedLinked { entry_index: 0 })
        );
        let next = apply_skill_plan(
            observed,
            observed,
            &lists,
            SkillIntent::RemoveLearned { entry_index: 1 },
        )
        .expect("unlinked learned entry can be removed");
        assert_eq!(next[5], [10]);
    }

    #[test]
    fn failed_plan_keeps_the_original_lists() {
        let observed = binding(1, 3, 9);
        let lists = vec![vec![], vec![], vec![], vec![], vec![], vec![10]];
        let original = lists.clone();
        assert_eq!(
            apply_skill_plan(
                observed,
                binding(1, 4, 9),
                &lists,
                SkillIntent::RemoveLearned { entry_index: 0 }
            ),
            Err(SkillPlanError::StaleBinding)
        );
        assert_eq!(lists, original);
    }
}
