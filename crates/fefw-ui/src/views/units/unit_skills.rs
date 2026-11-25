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

use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;

use nsh_core::keymap::When;
use nsh_core::prelude::*;

use crate::application::workspace::{
    DocumentGeneration, DocumentRevision, FileId, FolderGeneration, OpaqueRecordId, SessionId,
    WorkspaceId,
};

use crate::state::AppState;
use crate::theme::colors;
use crate::ui::{
    BadgeVariant, ButtonSize, ButtonVariant, CandidateAvailability, CandidateUnknownReason,
    card_panel, form_dialog, search_input_box_auto_focus_fluid, ui_badge, ui_button,
};

/// How many inline results to render at once.
const PICKER_RESULT_LIMIT: usize = 60;
/// The result list scrolls instead of growing the whole skill card.
const PICKER_RESULT_HEIGHT: f32 = 180.0;
/// Number of equipped positions supported by each equipped list.
pub const EQUIPPED_SKILL_CAPACITY: usize = 5;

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

    /// The verified equipped list index for this destination.
    pub const fn equipped_list_index(self) -> usize {
        match self {
            Self::Arts => 0,
            Self::Traits => 1,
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
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct SkillBinding {
    pub workspace_id: WorkspaceId,
    pub session_id: SessionId,
    pub folder_generation: FolderGeneration,
    pub file_id: FileId,
    pub document_generation: DocumentGeneration,
    pub document_revision: DocumentRevision,
    pub record_id: OpaqueRecordId,
}

impl SkillBinding {
    pub fn capture(state: &AppState, unit_idx: usize, record_id: OpaqueRecordId) -> Option<Self> {
        let file_id = state.current_file_id?;
        let session = state.session.as_ref()?;
        let binding = session.document_binding(file_id).ok()?;
        if session
            .get_document(file_id)?
            .record_index
            .get_idx(record_id)?
            != unit_idx
        {
            return None;
        }
        Some(Self {
            workspace_id: binding.workspace_id(),
            session_id: binding.session_id(),
            folder_generation: binding.folder_generation(),
            file_id: binding.file_id(),
            document_generation: binding.document_generation(),
            document_revision: binding.document_revision(),
            record_id,
        })
    }

    pub fn is_current(&self, state: &AppState) -> bool {
        let Some(session) = state.session.as_ref() else {
            return false;
        };
        let Ok(current) = session.document_binding(self.file_id) else {
            return false;
        };
        current.workspace_id() == self.workspace_id
            && current.session_id() == self.session_id
            && current.folder_generation() == self.folder_generation
            && current.document_generation() == self.document_generation
            && current.document_revision() == self.document_revision
            && session
                .get_document(self.file_id)
                .and_then(|document| document.record_index.get_idx(self.record_id))
                .is_some()
    }
}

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
        || cleaned.starts_with("Skill 0x")
        || cleaned.starts_with("技能 0x")
        || cleaned.starts_with("スキル 0x")
}

fn display_skill_name(name: &str) -> String {
    let flat = clean_skill_name(name)
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    if flat.chars().count() > 48 {
        let mut shortened: String = flat.chars().take(48).collect();
        shortened.push('…');
        shortened
    } else {
        flat
    }
}

fn is_short_skill_name(name: &str) -> bool {
    !name.contains('\n') && name.chars().count() <= 48
}

fn is_description_like(name: &str) -> bool {
    name.contains('\n')
        || name.contains('。')
        || name.contains('！')
        || name.contains('？')
        || name.trim_start().starts_with('[')
        || name.chars().count() > 48
        || name.trim_end().ends_with('.')
        || name.trim_end().ends_with('…')
}

/// Collects the unit's raw skill lists with their verified role and localized names.
///
/// Only a genuinely present list is returned; a list the record does not carry is absent rather
/// than synthesised as an empty one.  The shared learned list is retained even when empty.
pub fn collect_skill_lists(state: &AppState, unit_idx: usize) -> Vec<SkillListDisplay> {
    let lists = state
        .save_file
        .as_ref()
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
        if !state.save_file.is_some() {
            return Self {
                blocked: Some(SkillWriteBlock::ReadOnlyFile),
            };
        }
        if lists.get(list_idx).is_none() && list_idx != 5 {
            return Self {
                blocked: Some(SkillWriteBlock::SectionMissing),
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
    }
}

/// Renders one or more independent skill destinations for `unit_idx`.
#[allow(clippy::too_many_arguments)]
fn render_unit_skills_inner(
    state: Stored<AppState>,
    status_text: Signal<Option<(String, bool)>>,
    is_dirty: Signal<bool>,
    unit_idx: usize,
    wide: bool,
    target: Signal<Option<SkillTarget>>,
    query: Signal<String>,
    restore_focus: Signal<Option<SkillFocusTarget>>,
    destination: SkillDestination,
) -> impl IntoElement {
    let skills_rev = signal(0u64);
    let (title_text, empty_text, count_template, edit_hint) = state.with(|s| {
        (
            s.t("units.skills_title"),
            s.t("units.skills_empty"),
            s.t("units.skills_count"),
            s.t("units.skills_edit_hint"),
        )
    });

    view().flex_col().w_full().child(dynamic(move || {
        let _ = skills_rev.get();
        let lists = state.with(|s| collect_skill_lists(s, unit_idx));
        let record_id = state.with(|s| s.unit_record_id(unit_idx));
        let binding = state.with(|s| {
            record_id.and_then(|record_id| SkillBinding::capture(s, unit_idx, record_id))
        });
        let total: usize = lists.iter().map(|list| list.skills.len()).sum();
        let subtitle = count_template.replace("{count}", &total.to_string());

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
                .gap(px(6.0))
                .child(
                    text(empty_text.clone())
                        .text_xs()
                        .text_color(colors::TEXT_MUTED),
                )
                .into_element()
        } else {
            let mut content = view()
                .grid()
                .grid_cols(if wide { 2 } else { 1 })
                .w_full()
                .gap(px(8.0));
            content = content.child(render_destination(
                state,
                status_text,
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
            let mut body = view().flex_col().w_full().gap(px(8.0));
            if total == 0 {
                body = body.child(
                    text(empty_text.clone())
                        .text_xs()
                        .text_color(colors::TEXT_MUTED),
                );
            }
            body = body.child(content);
            if !unclassified.is_empty() {
                body = body.child(render_unclassified_block(
                    state,
                    status_text,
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
            scroll()
                .flex_col()
                .gap(px(8.0))
                .max_h(px(if wide { 420.0 } else { 330.0 }))
                .child(body)
                .child(
                    text(edit_hint.clone())
                        .text_xs()
                        .text_color(colors::TEXT_MUTED),
                )
                .into_element()
        };

        view()
            .flex_col()
            .w_full()
            .child(card_panel(title_text.clone(), Some(subtitle), body))
            .child(render_skill_picker_modal(
                state,
                status_text,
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

/// Production leaf entry for one skill destination.
///
/// The composition root passes the active `UnitSection::Arts` / `UnitSection::Traits` as the
/// matching [`SkillDestination`].  The picker remains a preview-only surface in this batch.
#[allow(clippy::too_many_arguments)]
pub fn render_skill_destination(
    state: Stored<AppState>,
    status_text: Signal<Option<(String, bool)>>,
    is_dirty: Signal<bool>,
    unit_idx: usize,
    wide: bool,
    destination: SkillDestination,
    target: Signal<Option<SkillTarget>>,
    query: Signal<String>,
    restore_focus: Signal<Option<SkillFocusTarget>>,
) -> impl IntoElement {
    render_unit_skills_inner(
        state,
        status_text,
        is_dirty,
        unit_idx,
        wide,
        target,
        query,
        restore_focus,
        destination,
    )
}

/// One destination card: its verified equipped list plus the shared learned projection.
#[allow(clippy::too_many_arguments)]
fn render_destination(
    state: Stored<AppState>,
    status_text: Signal<Option<(String, bool)>>,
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
    let destination_title = state.with(|s| s.t(destination.locale_key()));
    let equipped_key = destination.equipped_list_key();
    let equipped_title = state.with(|s| s.t(equipped_key));
    let learned_title = state.with(|s| s.t("skill_lists.list_5"));
    let add_label = state.with(|s| s.t("units.skills_add"));
    let missing_subject = state.with(|s| s.t(equipped_key));
    let learned_missing_subject = state.with(|s| s.t("skill_lists.list_5"));
    let projected = project_learned_for_destination(learned, index, destination);
    let equipped_list = lists
        .iter()
        .find(|list| list.role.destination() == Some(destination));
    let equipped_count = equipped_list.map_or(0, |list| list.skills.len());
    let capacity = format!("{equipped_count}/{EQUIPPED_SKILL_CAPACITY}");

    let equipped_rows = match equipped_list {
        Some(list) if !list.skills.is_empty() => view()
            .flex_col()
            .gap(px(2.0))
            .children(list.skills.iter().enumerate().map(|(entry_idx, entry)| {
                render_skill_row(
                    state,
                    status_text,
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
        Some(_) => text(state.with(|s| s.t("editor.readonly.unknown")))
            .text_xs()
            .text_color(colors::TEXT_MUTED)
            .into_element(),
        None => text(
            state
                .with(|s| s.t("editor.readonly.unknown_reason.missing_metadata"))
                .replace("{subject}", &missing_subject),
        )
        .text_xs()
        .text_color(colors::STATUS_WARNING)
        .into_element(),
    };

    let learned_state = skill_section_state(lists, 5);
    let learned_rows = if projected.is_empty() {
        let note = match learned_state {
            SkillSectionState::Missing => state
                .with(|s| s.t("editor.readonly.unknown_reason.missing_metadata"))
                .replace("{subject}", &learned_missing_subject),
            _ => state.with(|s| s.t("editor.readonly.unknown")),
        };
        text(note)
            .text_xs()
            .text_color(colors::TEXT_MUTED)
            .into_element()
    } else {
        view()
            .flex_col()
            .gap(px(2.0))
            .children(projected.into_iter().map(|entry| {
                let display = SkillEntryDisplay {
                    skill_id: entry.skill_id,
                    name: state.with(|s| s.skill_name(entry.skill_id)),
                };
                render_skill_row(
                    state,
                    status_text,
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
            }))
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
            add_label,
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
        .flex_col()
        .min_w(px(0.0))
        .gap(px(6.0))
        .p(px(8.0))
        .rounded_md()
        .bg(colors::BG_CARD_SUBTLE)
        .border(px(1.0))
        .border_color(colors::BORDER_SUBTLE)
        .child(
            view()
                .flex_row()
                .items_center()
                .justify_between()
                .gap(px(6.0))
                .child(
                    text(destination_title)
                        .flex_1()
                        .min_w(px(0.0))
                        .truncate()
                        .text_sm()
                        .font_weight(FontWeight::BOLD)
                        .text_color(colors::TEXT_HEADING),
                )
                .child(ui_badge(capacity, BadgeVariant::Default)),
        )
        .child(
            view()
                .flex_row()
                .items_center()
                .justify_between()
                .child(
                    text(equipped_title)
                        .text_xs()
                        .font_weight(FontWeight::BOLD)
                        .text_color(colors::TEXT_SECONDARY),
                )
                .child(ui_badge(equipped_count.to_string(), BadgeVariant::Default)),
        )
        .child(equipped_rows)
        .child(
            view()
                .flex_row()
                .items_center()
                .justify_between()
                .child(
                    text(learned_title)
                        .text_xs()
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
    status_text: Signal<Option<(String, bool)>>,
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
    let learned = shared_learned_entries(lists);
    let unclassified = unclassified_learned_entries(&learned, index);
    view()
        .flex_col()
        .w_full()
        .gap(px(3.0))
        .p(px(8.0))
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
                    text(state.with(|s| s.t("skill_lists.list_5")))
                        .text_xs()
                        .font_weight(FontWeight::BOLD)
                        .text_color(colors::TEXT_SECONDARY),
                )
                .child(ui_badge(
                    state.with(|s| s.t("editor.readonly.unknown")),
                    BadgeVariant::Default,
                )),
        )
        .child(
            text(
                state
                    .with(|s| s.t("editor.readonly.unknown_reason.unknown_value"))
                    .replace("{subject}", &state.with(|s| s.t("skill_lists.list_5"))),
            )
            .text_xs()
            .text_color(colors::TEXT_MUTED),
        )
        .child(
            view()
                .flex_col()
                .gap(px(2.0))
                .children(unclassified.into_iter().map(|entry| {
                    let display = SkillEntryDisplay {
                        skill_id: entry.skill_id,
                        name: state.with(|s| s.skill_name(entry.skill_id)),
                    };
                    render_skill_row(
                        state,
                        status_text,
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
                })),
        )
        .into_element()
}

/// Advanced raw lists: present for inspection only, with no add/remove entry point.
fn render_advanced_lists(state: Stored<AppState>, lists: &[SkillListDisplay]) -> impl IntoElement {
    view()
        .flex_col()
        .w_full()
        .gap(px(3.0))
        .p(px(8.0))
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
                    text(state.with(|s| s.t("units.advanced_skill_lists")))
                        .text_xs()
                        .font_weight(FontWeight::BOLD)
                        .text_color(colors::TEXT_SECONDARY),
                )
                .child(ui_badge(
                    state.with(|s| s.t("editor.readonly.read_only")),
                    BadgeVariant::Warning,
                )),
        )
        .children(lists.iter().map(|list| {
            view()
                .flex_col()
                .w_full()
                .gap(px(1.0))
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .child(
                            text(list.title.clone())
                                .text_xs()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(colors::TEXT_SECONDARY),
                        )
                        .child(ui_badge(
                            list.skills.len().to_string(),
                            BadgeVariant::Default,
                        )),
                )
                .children(list.skills.iter().map(|entry| {
                    let name = if is_unresolved_skill_name(&entry.name) {
                        state
                            .with(|s| s.t("catalog.skill_id"))
                            .replace("{id}", &format!("0x{:08X}", entry.skill_id))
                    } else {
                        display_skill_name(&entry.name)
                    };
                    text(format!("{name}  ·  0x{:08X}", entry.skill_id))
                        .text_xs()
                        .text_color(colors::TEXT_MUTED)
                }))
        }))
        .into_element()
}

/// One skill entry row: its localized name and the actions valid for its verified role.
#[allow(clippy::too_many_arguments)]
fn render_skill_row(
    state: Stored<AppState>,
    status_text: Signal<Option<(String, bool)>>,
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
    let current_id = entry.skill_id;
    let name_is_unresolved = is_unresolved_skill_name(&entry.name);
    let name = if name_is_unresolved {
        state.with(|s| {
            s.t("catalog.skill_id")
                .replace("{id}", &format!("0x{current_id:08X}"))
        })
    } else {
        display_skill_name(&entry.name)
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
            let edit_ref = edit_ref;
            spawn(async move {
                timer(Duration::from_millis(0)).await;
                edit_ref.focus();
            });
        }
    });
    let is_editing = binding.is_some_and(|binding| {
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
    });
    let change_label = if is_editing {
        state.with(|s| s.t("action.cancel"))
    } else {
        state.with(|s| s.t("units.skills_edit"))
    };
    let change_button = ui_button(
        change_label,
        ButtonVariant::Ghost,
        ButtonSize::Sm,
        move || {
            if is_editing {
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
    let remove_label = state.with(|s| s.t("units.skills_delete"));
    let unequip_first_hint = state.with(|s| s.t("units.skills_unequip_first"));
    let remove = if show_remove {
        Some(
            ui_button(
                "✕",
                ButtonVariant::DangerGhost,
                ButtonSize::Sm,
                move || {
                    let Some(expected_binding) = binding else {
                        status_text.set(Some((
                            state.with(|s| s.t("units.skills_edit_failed")),
                            true,
                        )));
                        return;
                    };
                    if is_equipped {
                        status_text.set(Some((unequip_first_hint.clone(), true)));
                        return;
                    }
                    let result = state.with(|s| {
                        let current =
                            SkillBinding::capture(s, unit_idx, expected_binding.record_id);
                        if current != Some(expected_binding) {
                            return Err(s.t("editor.action_error.stale.binding_changed"));
                        }
                        let raw_lists: Vec<Vec<u32>> = s
                            .save_file
                            .as_ref()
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
                            return Err(err.label().to_owned());
                        }
                        s.remove_unit_skill(expected_binding.record_id, list_idx, entry_idx)
                    });
                    is_dirty.set(state.with(|s| s.is_dirty()));
                    match result {
                        Ok(()) => {
                            status_text
                                .set(Some((state.with(|s| s.t("units.skills_updated")), false)));
                            skills_rev.update(|r| *r = r.wrapping_add(1));
                        }
                        Err(msg) => {
                            status_text.set(Some((msg, true)));
                        }
                    }
                },
            )
            .disabled(is_equipped || binding.is_none())
            .accessibility_label({
                let remove_label = remove_label.clone();
                let hint = state.with(|s| s.t("units.skills_unequip_first"));
                move || {
                    if is_equipped {
                        Some(format!("{remove_label} — {hint}").into())
                    } else {
                        Some(remove_label.clone().into())
                    }
                }
            })
            .into_element(),
        )
    } else {
        None
    };

    view().flex_col().w_full().gap(px(2.0)).child(
        view()
            .flex_row()
            .items_center()
            .justify_between()
            .min_w(px(0.0))
            .gap(px(6.0))
            .child(
                view().flex_col().flex_1().min_w(px(0.0)).child(
                    text(name)
                        .min_w(px(0.0))
                        .truncate()
                        .text_xs()
                        .text_color(colors::TEXT_PRIMARY),
                ),
            )
            .child(
                view()
                    .flex_row()
                    .items_center()
                    .gap(px(2.0))
                    .child(change_button.element_ref(&edit_ref))
                    .children(remove),
            ),
    )
}

/// One result row: pointer target plus arrow-key highlight, never an individual Tab stop.
#[allow(clippy::too_many_arguments)]
fn render_picker_preview(
    state: Stored<AppState>,
    status_text: Signal<Option<(String, bool)>>,
    is_dirty: Signal<bool>,
    skills_rev: Signal<u64>,
    unit_idx: usize,
    picked: SkillTarget,
    target: Signal<Option<SkillTarget>>,
    query: Signal<String>,
    restore_focus: Signal<Option<SkillFocusTarget>>,
    selected: Signal<Option<SkillCandidate>>,
    lists: Vec<SkillListDisplay>,
) -> impl IntoElement {
    dynamic(move || {
        let Some(candidate) = selected.get() else {
            return view().into_element();
        };
        let lists_for_apply = lists.clone();
        let (name, action_label, choose_label, gate) = state.with(|s| {
            let raw = s.skill_name(candidate.skill_id);
            let name = if is_unresolved_skill_name(&raw) {
                s.t("catalog.skill_id")
                    .replace("{id}", &format!("0x{:08X}", candidate.skill_id))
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
        let block_reason = state.with(|s| skill_write_block_message(s, gate));
        view()
            .flex_col()
            .w_full()
            .gap(px(3.0))
            .p(px(6.0))
            .rounded_md()
            .bg(colors::BG_CARD_SUBTLE)
            .border(px(1.0))
            .border_color(colors::BORDER_SUBTLE)
            .child(
                text(format!("{name} · 0x{:08X}", candidate.skill_id))
                    .text_xs()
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
            .child(
                ui_button(
                    choose_label.clone(),
                    ButtonVariant::Primary,
                    ButtonSize::Md,
                    move || {
                        let result = state.with(|s| {
                            let current =
                                SkillBinding::capture(s, unit_idx, picked.binding.record_id);
                            if current != Some(picked.binding) {
                                return Err(s.t("editor.action_error.stale.binding_changed"));
                            }
                            let raw_lists: Vec<Vec<u32>> = s
                                .save_file
                                .as_ref()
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
                                return Err(err.label().to_owned());
                            }
                            match picked.action {
                                SkillEditAction::ReplaceEquipped { entry_index, .. } => s
                                    .set_unit_skill(
                                        picked.binding.record_id,
                                        picked.list_idx,
                                        entry_index,
                                        candidate.skill_id,
                                    ),
                                SkillEditAction::AddLearned => s.add_unit_skill(
                                    picked.binding.record_id,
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
                                status_text.set(Some((
                                    state.with(|s| s.t("units.skills_updated")),
                                    false,
                                )));
                                skills_rev.update(|r| *r = r.wrapping_add(1));
                            }
                            Err(msg) => {
                                status_text.set(Some((msg, true)));
                            }
                        }
                    },
                )
                .disabled(!gate.allows_write())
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

/// One result row: pointer target plus arrow-key highlight, never an individual Tab stop.
fn picker_row(
    index: usize,
    name: String,
    id_text: Option<String>,
    availability: CandidateAvailability,
    highlighted: bool,
    on_press: impl Fn() + 'static,
) -> impl IntoElement {
    let available = availability.is_available();
    let text_color = if available {
        colors::TEXT_SECONDARY
    } else {
        colors::TEXT_MUTED
    };
    let base_label = match &id_text {
        Some(id) => format!("{name} {id}"),
        None => name.clone(),
    };
    let label = if available {
        base_label
    } else {
        format!("{base_label} · {}", availability.detail())
    };
    view()
        .w_full()
        .min_w(px(0.0))
        .flex_row()
        .items_center()
        .gap(px(6.0))
        .focusable(false)
        .role(AccessibilityRole::Button)
        .label(label)
        .test_id(&format!("skill-option-{index}"))
        .accessibility_state(move || AccessibilityState {
            selected: highlighted,
            disabled: !available,
            ..AccessibilityState::default()
        })
        .px(px(8.0))
        .py(px(3.0))
        .rounded_md()
        .border(px(1.0))
        .border_color(if highlighted {
            colors::BORDER_DEFAULT
        } else {
            colors::TRANSPARENT
        })
        .bg(if highlighted {
            colors::BG_BTN_SECONDARY
        } else {
            colors::BG_HEADER
        })
        .hover(|style| style.bg(colors::BG_BTN_GHOST_HOVER))
        .active(|style| style.bg(colors::BG_BTN_SECONDARY_ACTIVE))
        .on_press(move |_: &()| {
            if available {
                on_press();
            }
        })
        .child(
            text(name)
                .flex_1()
                .min_w(px(0.0))
                .truncate()
                .text_xs()
                .font_weight(FontWeight::MEDIUM)
                .text_color(text_color),
        )
        .child(match id_text {
            Some(id) => text(id)
                .flex_none()
                .text_xs()
                .font_family("monospace")
                .text_color(colors::TEXT_MUTED)
                .into_element(),
            None => view().into_element(),
        })
}

/// Modal skill search used by both `Change…` and the shared learned `Add…` action.
#[allow(clippy::too_many_arguments)]
fn render_skill_picker_modal(
    state: Stored<AppState>,
    status_text: Signal<Option<(String, bool)>>,
    is_dirty: Signal<bool>,
    skills_rev: Signal<u64>,
    target: Signal<Option<SkillTarget>>,
    query: Signal<String>,
    restore_focus: Signal<Option<SkillFocusTarget>>,
    unit_idx: usize,
    lists: Vec<SkillListDisplay>,
    category_index: SkillCategoryIndex,
) -> impl IntoElement {
    let title = state.with(|s| s.t("units.skills_picker_title"));
    let cancel = state.with(|s| s.t("action.cancel"));
    when(
        move || target.get().is_some(),
        move || {
            let title = title.clone();
            let cancel = cancel.clone();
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
            let escape_close = close.clone();
            on_key_with(
                "escape",
                KeyOptions {
                    when: When::Always,
                    pass_through: false,
                    ..KeyOptions::default()
                },
                move |_| escape_close(),
            );
            let dialog_close = close.clone();
            form_dialog(title.clone(), move || dialog_close()).child(
                view()
                    .flex_col()
                    .w(relative(0.9))
                    .max_w(px(560.0))
                    .max_h(relative(0.85))
                    .p(px(16.0))
                    .gap(px(10.0))
                    .bg(colors::BG_CARD)
                    .rounded_lg()
                    .border(px(1.0))
                    .border_color(colors::BORDER_DEFAULT)
                    .child(
                        view()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .child(
                                text(title.clone())
                                    .text_base()
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(colors::TEXT_HEADING),
                            )
                            .child(ui_button(
                                cancel.clone(),
                                ButtonVariant::Ghost,
                                ButtonSize::Sm,
                                {
                                    let close = close.clone();
                                    move || close()
                                },
                            )),
                    )
                    .child({
                        let picked = target.get();
                        picked.map_or_else(
                            || view().into_element(),
                            |picked| {
                                render_inline_picker(
                                    state,
                                    status_text,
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
                    }),
            )
        },
    )
}

#[allow(clippy::too_many_arguments)]
fn render_inline_picker(
    state: Stored<AppState>,
    status_text: Signal<Option<(String, bool)>>,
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
    let (placeholder, empty_text, limit_text, unknown_label) = state.with(|s| {
        (
            s.t("units.skills_picker_search"),
            s.t("units.skills_picker_empty"),
            s.t("units.skills_picker_limit"),
            s.t("editor.readonly.unknown"),
        )
    });

    let picker_ref = element_ref();
    let picker_focused = signal(false);
    picker_ref.on_focus_in(move || picker_focused.set(true));
    picker_ref.on_focus_out(move || picker_focused.set(false));
    let highlight = signal(None::<usize>);
    let selected_skill = signal(None::<SkillCandidate>);
    let visible = signal(Vec::<(SkillCandidate, String, String)>::new());
    effect(move || {
        query.get();
        highlight.set(None);
        selected_skill.set(None);
    });
    {
        on_key_with(
            "down",
            KeyOptions {
                when: When::Always,
                pass_through: true,
                ..KeyOptions::default()
            },
            move |_| {
                if !picker_focused.get() {
                    return;
                }
                let len = visible.get().len();
                if len > 0 {
                    highlight.update(|index| *index = Some(index.map_or(0, |i| (i + 1) % len)));
                }
            },
        );
        on_key_with(
            "up",
            KeyOptions {
                when: When::Always,
                pass_through: true,
                ..KeyOptions::default()
            },
            move |_| {
                if !picker_focused.get() {
                    return;
                }
                let len = visible.get().len();
                if len > 0 {
                    highlight.update(|index| {
                        *index = Some(index.map_or(len - 1, |i| (i + len - 1) % len))
                    });
                }
            },
        );
    }
    {
        let close_target = target;
        on_key_with(
            "escape",
            KeyOptions {
                when: When::Always,
                pass_through: true,
                ..KeyOptions::default()
            },
            move |_| {
                if !picker_focused.get() {
                    return;
                }
                restore_focus.set(Some(SkillFocusTarget {
                    binding: picked.binding,
                    destination: picked.destination,
                    list_idx: picked.list_idx,
                    entry_idx: match picked.action {
                        SkillEditAction::ReplaceEquipped { entry_index, .. } => Some(entry_index),
                        SkillEditAction::AddLearned => None,
                    },
                }));
                close_target.set(None);
                query.set(String::new());
            },
        );
    }
    {
        let highlight_category_index = category_index.clone();
        let apply_highlight = move || {
            let Some(index) = highlight.get() else {
                return;
            };
            let Some((candidate, _, _)) = visible.get().get(index).cloned() else {
                return;
            };
            let availability = state.with(|s| {
                let lists = s
                    .save_file
                    .as_ref()
                    .and_then(|save| save.unit_at(unit_idx).ok())
                    .map(|unit| unit.skill_lists)
                    .unwrap_or_default();
                let learned: BTreeSet<u32> = lists
                    .get(5)
                    .cloned()
                    .unwrap_or_default()
                    .into_iter()
                    .collect();
                skill_candidate_availability(
                    candidate,
                    &highlight_category_index,
                    picked.destination,
                    picked.action,
                    &learned,
                )
            });
            if !availability.is_available() {
                return;
            }
            selected_skill.set(Some(candidate));
        };
        on_key_with(
            "return",
            KeyOptions {
                when: When::Always,
                pass_through: true,
                ..KeyOptions::default()
            },
            move |_| {
                if !picker_focused.get() {
                    return;
                }
                apply_highlight();
            },
        );
    }

    let results = {
        let lists = lists.clone();
        let category_index = category_index.clone();
        let picker_state = state;
        dynamic(move || {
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
                s.known_skill_ids()
                    .into_iter()
                    .map(|id| {
                        let raw = s.skill_name(id);
                        let display = if is_unresolved_skill_name(&raw) {
                            s.t("catalog.skill_id")
                                .replace("{id}", &format!("0x{id:08X}"))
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
                            !is_unresolved_skill_name(name)
                                && !is_description_like(name)
                                && is_short_skill_name(name)
                        } else if hex_mode {
                            format!("{:08x}", candidate.skill_id).contains(&hex_query)
                        } else {
                            !is_unresolved_skill_name(name)
                                && !is_description_like(name)
                                && name.to_lowercase().contains(&raw)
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
            let total = entries.len();
            let truncated = total > PICKER_RESULT_LIMIT;
            entries.truncate(PICKER_RESULT_LIMIT);
            let shown = entries.len();
            visible.set(entries.clone());
            let highlighted = highlight.get().filter(|index| *index < shown);

            if entries.is_empty() {
                return view()
                    .flex_col()
                    .w_full()
                    .child(
                        text(empty_text.clone())
                            .text_xs()
                            .text_color(colors::TEXT_MUTED),
                    )
                    .into_element();
            }

            let list = view().flex_col().w_full().gap(px(1.0)).children(
                entries
                    .into_iter()
                    .enumerate()
                    .map(|(index, (candidate, raw_name, display))| {
                        let availability = skill_candidate_availability(
                            candidate,
                            &category_index,
                            picked.destination,
                            picked.action,
                            &learned,
                        );
                        let current_id = match picked.action {
                            SkillEditAction::ReplaceEquipped { current_id, .. } => current_id,
                            SkillEditAction::AddLearned => 0,
                        };
                        let is_current = candidate.skill_id == current_id;
                        let unresolved = is_unresolved_skill_name(&raw_name);
                        let display = display_skill_name(&display);
                        let mut name = if is_current {
                            format!("✓ {display}")
                        } else {
                            display
                        };
                        if candidate.category.is_none()
                            && matches!(picked.action, SkillEditAction::ReplaceEquipped { .. })
                        {
                            name = format!("{name} · {unknown_label}");
                        }
                        let id_text =
                            (!unresolved).then(|| format!("0x{:08X}", candidate.skill_id));
                        let candidate_for_press = candidate;
                        picker_row(
                            index,
                            name,
                            id_text,
                            availability,
                            highlighted == Some(index),
                            move || {
                                selected_skill.set(Some(candidate_for_press));
                            },
                        )
                    }),
            );
            let note = truncated.then(|| {
                limit_text
                    .replace("{shown}", &shown.to_string())
                    .replace("{total}", &total.to_string())
            });
            view()
                .flex_col()
                .w_full()
                .gap(px(2.0))
                .child(match note {
                    Some(note) => text(note).text_xs().text_color(colors::TEXT_MUTED),
                    None => text("").text_xs(),
                })
                .child(
                    scroll()
                        .max_h(px(PICKER_RESULT_HEIGHT))
                        .flex_col()
                        .child(list),
                )
                .into_element()
        })
    };

    view()
        .flex_col()
        .w_full()
        .min_w(px(0.0))
        .gap(px(4.0))
        .p(px(6.0))
        .rounded_md()
        .bg(colors::BG_INPUT)
        .border(px(1.0))
        .border_color(colors::BORDER_DEFAULT)
        .element_ref(&picker_ref)
        .child(search_input_box_auto_focus_fluid(placeholder, query))
        .child(results)
        .child(render_picker_preview(
            state,
            status_text,
            is_dirty,
            skills_rev,
            unit_idx,
            picked,
            target,
            query,
            restore_focus,
            selected_skill,
            lists,
        ))
        .into_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn binding(session: u64, revision: u64, record: u64) -> SkillBinding {
        SkillBinding {
            workspace_id: WorkspaceId(1),
            session_id: SessionId(session),
            folder_generation: FolderGeneration(1),
            file_id: FileId(7),
            document_generation: DocumentGeneration(1),
            document_revision: DocumentRevision(revision),
            record_id: OpaqueRecordId(record),
        }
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
