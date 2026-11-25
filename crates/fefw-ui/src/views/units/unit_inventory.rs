//! Six-slot carried-items editor for character units.
//!
//! The presentation layer owns no writer.  Every add, replacement or removal is first resolved
//! against a snapshot carrying the workspace/session/file/document/record identity and the
//! observed ordered entry list.  A picker result captured for one snapshot is rejected when the
//! binding, entry or item no longer matches.
//!
//! Capability boundaries for this batch:
//! - the six-slot capacity and the ordinary `0x41` entry contract are enforced;
//! - an entry carrying `0x61` extra state is never silently rewritten as an ordinary item:
//!   it can only be removed through the explicit extra-loss confirmation;
//! - a catalog identity that cannot be named by the active catalog is displayed but not edited.

use std::collections::BTreeSet;
use std::rc::Rc;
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
    ConfirmDialogProps, DialogVariant, card_panel, confirm_dialog, form_dialog,
    search_input_box_auto_focus_fluid, ui_badge, ui_button,
};

/// Number of carried item positions the game record supports.
pub const CARRIED_ITEM_CAPACITY: usize = 6;
/// How many inline item results to render at once.
const ITEM_RESULT_LIMIT: usize = 60;
/// The result list scrolls instead of growing the whole inventory card.
const ITEM_RESULT_HEIGHT: f32 = 180.0;

/// Complete identity used by one carried-item edit.
///
/// The fields are public only so headless contract tests can construct observed snapshots; the
/// production capture path reads them from [`AppState`] and the active document binding.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct InventoryBinding {
    pub workspace_id: WorkspaceId,
    pub session_id: SessionId,
    pub folder_generation: FolderGeneration,
    pub file_id: FileId,
    pub document_generation: DocumentGeneration,
    pub document_revision: DocumentRevision,
    pub record_id: OpaqueRecordId,
}

impl InventoryBinding {
    /// Captures the current document binding for `record_id`.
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

    /// Whether this binding still names the same live document and record.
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

/// One observed carried item, in record order.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct InventoryEntry {
    pub entry_index: usize,
    pub item_id: u32,
    pub tag: u8,
    pub extra: [u8; 8],
}

impl InventoryEntry {
    /// Whether this entry carries the record's extended runtime state.
    pub const fn has_extra_state(self) -> bool {
        self.tag == 0x61
    }

    /// Only the two verified ordinary/extended tags carry a known record shape.
    pub const fn has_known_tag(self) -> bool {
        matches!(self.tag, 0x41 | 0x61)
    }
}

/// The ordered carried-item list observed with one binding.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct InventorySnapshot {
    pub binding: InventoryBinding,
    pub entries: Vec<InventoryEntry>,
    pub capacity: usize,
}

impl InventorySnapshot {
    /// Captures the active record's ordered carried items.
    pub fn capture(state: &AppState, unit_idx: usize) -> Option<Self> {
        let record_id = state.unit_record_id(unit_idx)?;
        let binding = InventoryBinding::capture(state, unit_idx, record_id)?;
        let entries = state
            .save_file
            .as_ref()?
            .unit_at(unit_idx)
            .ok()?
            .items
            .iter()
            .enumerate()
            .map(|(entry_index, item)| InventoryEntry {
                entry_index,
                item_id: item.id,
                tag: item.tag,
                extra: item.extra,
            })
            .collect();
        Some(Self {
            binding,
            entries,
            capacity: CARRIED_ITEM_CAPACITY,
        })
    }

    pub fn is_full(&self) -> bool {
        self.entries.len() >= self.capacity
    }

    pub fn entry(&self, entry_index: usize) -> Option<InventoryEntry> {
        self.entries.get(entry_index).copied()
    }

    /// The next physical append position.  Empty presentation cells never create a hole.
    pub fn append_index(&self) -> usize {
        self.entries.len()
    }
}

/// A typed carried-item action.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum InventoryIntent {
    Add { item_id: u32 },
    Replace { entry_index: usize, item_id: u32 },
    Remove { entry_index: usize },
}

/// Exact reason a carried-item action is refused before any writer runs.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum InventoryPlanError {
    StaleBinding,
    Capacity,
    MissingEntry,
    UnknownItem { item_id: u32 },
    UnknownTag { entry_index: usize, tag: u8 },
    UnverifiedExtra { entry_index: usize },
    ExtraLossNotPreviewed { entry_index: usize },
}

impl InventoryPlanError {
    /// Stable reason used by tests and status projection.
    pub const fn label(self) -> &'static str {
        match self {
            Self::StaleBinding => "stale inventory binding",
            Self::Capacity => "carried-item capacity is full",
            Self::MissingEntry => "carried-item entry no longer exists",
            Self::UnknownItem { .. } => "item identity is not in the active catalog",
            Self::UnknownTag { .. } => "carried-item tag has no verified record shape",
            Self::UnverifiedExtra { .. } => {
                "replacing an entry with extra state would discard unverified data"
            }
            Self::ExtraLossNotPreviewed { .. } => {
                "removing an entry with extra state requires an explicit extra-loss preview"
            }
        }
    }
}

/// Why a carried-item target cannot publish a write in this scope.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum InventoryWriteBlock {
    ReadOnlyFile,
}

/// Format-safety write capability for carried-item mutations.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct InventoryWriteGate {
    pub blocked: Option<InventoryWriteBlock>,
}

impl InventoryWriteGate {
    pub fn for_state(state: &AppState) -> Self {
        if state.save_file.is_some() {
            Self { blocked: None }
        } else {
            Self {
                blocked: Some(InventoryWriteBlock::ReadOnlyFile),
            }
        }
    }

    pub const fn allows_write(self) -> bool {
        self.blocked.is_none()
    }
}

/// A validated plan.  Construction does not write anything.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct InventoryPlan {
    pub binding: InventoryBinding,
    pub intent: InventoryIntent,
}

/// Validates one action against the observed snapshot.
pub fn plan_inventory_action(
    snapshot: &InventorySnapshot,
    intent: InventoryIntent,
    catalog_known: impl Fn(u32) -> bool,
) -> Result<InventoryPlan, InventoryPlanError> {
    match intent {
        InventoryIntent::Add { item_id } => {
            if snapshot.is_full() {
                return Err(InventoryPlanError::Capacity);
            }
            if !catalog_known(item_id) {
                return Err(InventoryPlanError::UnknownItem { item_id });
            }
        }
        InventoryIntent::Replace {
            entry_index,
            item_id,
        } => {
            let entry = snapshot
                .entry(entry_index)
                .ok_or(InventoryPlanError::MissingEntry)?;
            if !entry.has_known_tag() {
                return Err(InventoryPlanError::UnknownTag {
                    entry_index,
                    tag: entry.tag,
                });
            }
            if !catalog_known(item_id) {
                return Err(InventoryPlanError::UnknownItem { item_id });
            }
            if entry.has_extra_state() {
                return Err(InventoryPlanError::UnverifiedExtra { entry_index });
            }
        }
        InventoryIntent::Remove { entry_index } => {
            let entry = snapshot
                .entry(entry_index)
                .ok_or(InventoryPlanError::MissingEntry)?;
            if !entry.has_known_tag() {
                return Err(InventoryPlanError::UnknownTag {
                    entry_index,
                    tag: entry.tag,
                });
            }
            if entry.has_extra_state() {
                return Err(InventoryPlanError::ExtraLossNotPreviewed { entry_index });
            }
        }
    }
    Ok(InventoryPlan {
        binding: snapshot.binding,
        intent,
    })
}

/// Applies a plan to an in-memory copy after rechecking the live binding.
///
/// This is the mock/read-model path used by contract tests.  Production code validates with the
/// same plan and then routes the accepted action through the existing typed intent; failure
/// leaves the supplied entries untouched.
pub fn apply_inventory_plan(
    snapshot: &InventorySnapshot,
    current_binding: InventoryBinding,
    intent: InventoryIntent,
    catalog_known: impl Fn(u32) -> bool,
) -> Result<Vec<InventoryEntry>, InventoryPlanError> {
    if snapshot.binding != current_binding {
        return Err(InventoryPlanError::StaleBinding);
    }
    let plan = plan_inventory_action(snapshot, intent, catalog_known)?;
    let mut entries = snapshot.entries.clone();
    match plan.intent {
        InventoryIntent::Add { item_id } => {
            let entry_index = entries.len();
            entries.push(InventoryEntry {
                entry_index,
                item_id,
                tag: 0x41,
                extra: [0; 8],
            });
        }
        InventoryIntent::Replace {
            entry_index,
            item_id,
        } => {
            let entry = entries
                .get_mut(entry_index)
                .ok_or(InventoryPlanError::MissingEntry)?;
            // A verified ordinary replacement is a new ordinary instance.  Extended state is
            // never carried over because its bytes have no verified conversion.
            *entry = InventoryEntry {
                entry_index,
                item_id,
                tag: 0x41,
                extra: [0; 8],
            };
        }
        InventoryIntent::Remove { entry_index } => {
            if entry_index >= entries.len() {
                return Err(InventoryPlanError::MissingEntry);
            }
            entries.remove(entry_index);
            for (index, entry) in entries.iter_mut().enumerate() {
                entry.entry_index = index;
            }
        }
    }
    Ok(entries)
}

/// One searchable catalog candidate, independent of the held set.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct ItemCandidate {
    pub item_id: u32,
    pub name: String,
    pub held: bool,
}

/// Filters the complete catalog.  An empty query browses the directory; it never fabricates an
/// unknown identity and never restricts the result to items already held.
pub fn filter_item_candidates(
    catalog: &[(u32, String)],
    held_ids: &BTreeSet<u32>,
    query: &str,
    limit: usize,
) -> Vec<ItemCandidate> {
    let raw = query.trim().to_lowercase();
    let hex_query = raw
        .strip_prefix("0x")
        .map(str::to_owned)
        .unwrap_or_else(|| raw.clone());
    let hex_mode = !hex_query.is_empty()
        && hex_query.chars().all(|c| c.is_ascii_hexdigit())
        && (raw.starts_with("0x") || hex_query.len() == 8);
    let mut matches: Vec<ItemCandidate> = catalog
        .iter()
        .filter(|(id, name)| {
            if raw.is_empty() {
                true
            } else if hex_mode {
                format!("{id:08x}").contains(&hex_query)
            } else {
                name.to_lowercase().contains(&raw)
            }
        })
        .map(|(item_id, name)| ItemCandidate {
            item_id: *item_id,
            name: name.clone(),
            held: held_ids.contains(item_id),
        })
        .collect();
    matches.sort_by(|left, right| {
        left.name
            .to_lowercase()
            .cmp(&right.name.to_lowercase())
            .then_with(|| left.item_id.cmp(&right.item_id))
    });
    matches.truncate(limit);
    matches
}

/// The picker action and its stable target.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ItemAction {
    Add,
    Replace { entry_index: usize },
}

/// Availability of one candidate for the open action.
pub fn item_candidate_availability(
    _candidate: &ItemCandidate,
    action: ItemAction,
    snapshot: &InventorySnapshot,
    catalog_known: bool,
) -> CandidateAvailability {
    if !catalog_known {
        return CandidateAvailability::Unknown(CandidateUnknownReason::UnresolvedIdentity);
    }
    match action {
        ItemAction::Add => {
            if snapshot.is_full() {
                CandidateAvailability::Disabled
            } else {
                CandidateAvailability::Available
            }
        }
        ItemAction::Replace { entry_index } => {
            let Some(entry) = snapshot.entry(entry_index) else {
                return CandidateAvailability::Unknown(CandidateUnknownReason::UnresolvedIdentity);
            };
            if !entry.has_known_tag() || entry.has_extra_state() {
                CandidateAvailability::Disabled
            } else {
                CandidateAvailability::Available
            }
        }
    }
}

/// Which empty/occupied slot opened the item picker, and whether it replaces its item.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ItemTarget {
    pub binding: InventoryBinding,
    pub slot: usize,
    pub action: ItemAction,
    pub current_id: Option<u32>,
    pub current_tag: Option<u8>,
    pub request_id: u64,
}

/// A closed picker's request to return focus to the slot that opened it.  The full binding plus
/// the presentation slot keeps a same-shaped slot in another file or record from taking it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ItemFocusTarget {
    pub binding: InventoryBinding,
    pub slot: usize,
}

pub fn item_focus_matches(
    requested: Option<ItemFocusTarget>,
    binding: InventoryBinding,
    slot: usize,
) -> bool {
    requested == Some(ItemFocusTarget { binding, slot })
}

/// Items display the game identifier without its `IID_` namespace prefix.
fn display_item_name(name: &str) -> String {
    let name = name.strip_prefix("IID_").unwrap_or(name);
    let flat = name.split_whitespace().collect::<Vec<_>>().join(" ");
    if flat.chars().count() > 48 {
        let mut shortened: String = flat.chars().take(48).collect();
        shortened.push('…');
        shortened
    } else {
        flat
    }
}

fn is_unresolved_item_name(name: &str) -> bool {
    name.starts_with("Item 0x") || name.starts_with("道具 0x") || name.starts_with("アイテム 0x")
}

fn write_block_message(state: &AppState) -> String {
    if InventoryWriteGate::for_state(state).allows_write() {
        return String::new();
    }
    state.t("editor.readonly.read_only")
}

/// Renders the six-slot carried items panel for `unit_idx`.
#[allow(clippy::too_many_arguments)]
pub fn render_unit_inventory(
    state: Stored<AppState>,
    status_text: Signal<Option<(String, bool)>>,
    unit_idx: usize,
    _compact: bool,
    target: Signal<Option<ItemTarget>>,
    query: Signal<String>,
    units_rev: Signal<usize>,
    is_dirty: Signal<bool>,
    restore_focus: Signal<Option<ItemFocusTarget>>,
) -> impl IntoElement {
    let pending_extra_remove = signal(None::<(InventoryBinding, usize, u32)>);
    let extra_remove_open = signal(false);
    effect(move || {
        extra_remove_open.set(pending_extra_remove.get().is_some());
    });
    let empty_slot_lbl = state.with(|s| s.t("units.empty_slot"));
    let empty_lbl_clone = empty_slot_lbl.clone();
    let snapshot = state.with(|s| InventorySnapshot::capture(s, unit_idx));

    // The complete directory is read once per render; the picker filters this list on each
    // keystroke.  This is not the set of held items.
    let catalog_items: Vec<(u32, String)> = state.with(|s| {
        s.known_item_ids()
            .into_iter()
            .map(|id| (id, display_item_name(&s.item_name(id))))
            .collect()
    });
    let known_ids: Rc<BTreeSet<u32>> = Rc::new(catalog_items.iter().map(|(id, _)| *id).collect());
    let held_ids: Rc<BTreeSet<u32>> = Rc::new(
        snapshot
            .as_ref()
            .map(|snapshot| snapshot.entries.iter().map(|entry| entry.item_id).collect())
            .unwrap_or_default(),
    );

    let (
        title_text,
        slot_template,
        extra_state_label,
        item_label,
        add_label,
        delete_label,
        replace_label,
        search_label,
        capacity_text,
    ) = state.with(|s| {
        (
            s.t("units.inventory_title"),
            s.t("units.slot_number"),
            s.t("units.inventory_extra_state"),
            s.t("catalog.item_id"),
            s.t("units.inventory_add"),
            s.t("units.inventory_delete"),
            s.t("units.inventory_replace"),
            s.t("units.inventory_search"),
            s.t("units.inventory_capacity"),
        )
    });
    let columns = 3;
    let capacity_note = snapshot.as_ref().map_or_else(String::new, |snapshot| {
        capacity_text
            .replace("{occupied}", &snapshot.entries.len().to_string())
            .replace("{total}", &snapshot.capacity.to_string())
    });

    let cells: Vec<_> = (0..CARRIED_ITEM_CAPACITY)
        .map(|slot_num| {
            let slot_template = slot_template.clone();
            let extra_state_label = extra_state_label.clone();
            let item_label = item_label.clone();
            let add_label = add_label.clone();
            let delete_label = delete_label.clone();
            let replace_label = replace_label.clone();
            let empty_lbl = empty_lbl_clone.clone();
            let cell_state = state;
            let cell_status = status_text;
            let slot_ref = element_ref();
            let focus_snapshot = snapshot.clone();
            let slot_known_ids = Rc::clone(&known_ids);
            effect(move || {
                if let Some(current) = focus_snapshot.as_ref()
                    && item_focus_matches(restore_focus.get(), current.binding, slot_num)
                {
                    restore_focus.set(None);
                    let slot_ref = slot_ref;
                    spawn(async move {
                        timer(Duration::from_millis(0)).await;
                        slot_ref.focus();
                    });
                }
            });

            view()
                .min_w(px(0.0))
                .p(px(6.0))
                .rounded_md()
                .bg(colors::BG_CARD_SUBTLE)
                .border(px(1.0))
                .border_color(colors::BORDER_SUBTLE)
                .flex_col()
                .gap(px(3.0))
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .child(ui_badge(
                            slot_template.replace("{number}", &(slot_num + 1).to_string()),
                            BadgeVariant::Default,
                        ))
                        .child(dynamic({
                            let focus_snapshot = snapshot.clone();
                            move || {
                                let _ = units_rev.get();
                                let entry = focus_snapshot
                                    .as_ref()
                                    .and_then(|snapshot| snapshot.entry(slot_num));
                                if entry.is_some_and(|entry| entry.has_extra_state()) {
                                    ui_badge(extra_state_label.clone(), BadgeVariant::Accent)
                                        .into_element()
                                } else {
                                    view().into_element()
                                }
                            }
                        })),
                )
                .child(dynamic({
                    let cell_snapshot = snapshot.clone();
                    let cell_known_ids = Rc::clone(&slot_known_ids);
                    move || {
                        let _ = units_rev.get();
                        let entry = cell_snapshot
                            .as_ref()
                            .and_then(|snapshot| snapshot.entry(slot_num));
                        if let Some(entry) = entry {
                            let name =
                                display_item_name(&cell_state.with(|s| s.item_name(entry.item_id)));
                            let name_is_unresolved = is_unresolved_item_name(&name);
                            let catalog_known = cell_known_ids.contains(&entry.item_id);
                            let replace_blocked =
                                !catalog_known || !entry.has_known_tag() || entry.has_extra_state();
                            let mut actions =
                                view().flex_row().items_center().w_full().gap(px(4.0));
                            if let Some(binding) = cell_snapshot.as_ref().map(|s| s.binding) {
                                let open_query = query;
                                let open_target = target;
                                let request_slot = slot_num;
                                actions = actions.child(
                                    ui_button(
                                        replace_label.clone(),
                                        ButtonVariant::Ghost,
                                        ButtonSize::Sm,
                                        move || {
                                            open_query.set(String::new());
                                            open_target.set(Some(ItemTarget {
                                                binding,
                                                slot: request_slot,
                                                action: ItemAction::Replace {
                                                    entry_index: entry.entry_index,
                                                },
                                                current_id: Some(entry.item_id),
                                                current_tag: Some(entry.tag),
                                                request_id: 1,
                                            }));
                                        },
                                    )
                                    .disabled(replace_blocked)
                                    .accessibility_label({
                                        let label = replace_label.clone();
                                        move || Some(label.clone().into())
                                    })
                                    .element_ref(&slot_ref),
                                );
                                let remove_label = delete_label.clone();
                                let remove_state = cell_state;
                                let remove_status = cell_status;
                                let has_extra = entry.has_extra_state();
                                let remove_entry_idx = entry.entry_index;
                                let remove_item_id = entry.item_id;
                                actions = actions.child(
                                    ui_button(
                                        delete_label.clone(),
                                        ButtonVariant::DangerGhost,
                                        ButtonSize::Sm,
                                        move || {
                                            if has_extra {
                                                pending_extra_remove.set(Some((
                                                    binding,
                                                    remove_entry_idx,
                                                    remove_item_id,
                                                )));
                                                return;
                                            }
                                            let result = remove_state.with(|s| {
                                                let Some(current) =
                                                    InventorySnapshot::capture(s, unit_idx)
                                                else {
                                                    return Err(s.t("units.inventory_edit_failed"));
                                                };
                                                if current.binding != binding {
                                                    return Err(s.t(
                                                        "editor.action_error.stale.binding_changed",
                                                    ));
                                                }
                                                s.remove_unit_item(
                                                    binding.record_id,
                                                    remove_entry_idx,
                                                )
                                            });
                                            is_dirty.set(remove_state.with(|s| s.is_dirty()));
                                            match result {
                                                Ok(()) => {
                                                    restore_focus.set(Some(ItemFocusTarget {
                                                        binding,
                                                        slot: remove_entry_idx,
                                                    }));
                                                    remove_status.set(Some((
                                                        remove_state.with(|s| {
                                                            s.t("units.inventory_updated")
                                                        }),
                                                        false,
                                                    )));
                                                    units_rev.update(|r| *r = r.wrapping_add(1));
                                                }
                                                Err(msg) => {
                                                    remove_status.set(Some((msg, true)));
                                                }
                                            }
                                        },
                                    )
                                    .accessibility_label(move || Some(remove_label.clone().into())),
                                );
                            }
                            return view()
                                .flex_col()
                                .gap(px(2.0))
                                .child(
                                    text(name)
                                        .min_w(px(0.0))
                                        .truncate()
                                        .text_sm()
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(colors::TEXT_PRIMARY),
                                )
                                .child(when(move || name_is_unresolved, {
                                    let item_label = item_label.clone();
                                    move || {
                                        text(
                                            item_label.replace(
                                                "{id}",
                                                &format!("{:#010x}", entry.item_id),
                                            ),
                                        )
                                        .text_xs()
                                        .text_color(colors::TEXT_MUTED)
                                    }
                                }))
                                .child(actions)
                                .into_element();
                        }
                        let add_actionable = cell_snapshot
                            .as_ref()
                            .is_some_and(|snapshot| slot_num == snapshot.append_index());
                        let binding = cell_snapshot.as_ref().map(|snapshot| snapshot.binding);
                        let open_query = query;
                        let open_target = target;
                        let add_state = cell_state;
                        let add_status = cell_status;
                        view()
                            .flex_col()
                            .gap(px(2.0))
                            .child(
                                text(empty_lbl.clone())
                                    .text_sm()
                                    .text_color(colors::TEXT_MUTED),
                            )
                            .child(text("--").text_xs().text_color(colors::TEXT_MUTED))
                            .child(
                                view().flex_row().justify_end().child(
                                    ui_button(
                                        add_label.clone(),
                                        ButtonVariant::Secondary,
                                        ButtonSize::Sm,
                                        move || {
                                            let Some(binding) = binding else {
                                                add_status.set(Some((
                                                add_state.with(|s| {
                                                    s.t("editor.action_error.stale.binding_changed")
                                                }),
                                                true,
                                            )));
                                                return;
                                            };
                                            open_query.set(String::new());
                                            open_target.set(Some(ItemTarget {
                                                binding,
                                                slot: slot_num,
                                                action: ItemAction::Add,
                                                current_id: None,
                                                current_tag: None,
                                                request_id: 1,
                                            }));
                                        },
                                    )
                                    .disabled(!add_actionable)
                                    .accessibility_label({
                                        let label = add_label.clone();
                                        move || Some(label.clone().into())
                                    })
                                    .element_ref(&slot_ref),
                                ),
                            )
                            .into_element()
                    }
                }))
                .into_element()
        })
        .collect();

    let card = card_panel(
        title_text,
        Some(if capacity_note.is_empty() {
            String::new()
        } else {
            capacity_note
        }),
        view()
            .grid()
            .grid_cols(columns)
            .w_full()
            .gap(px(6.0))
            .children(cells),
    );
    view()
        .flex_col()
        .w_full()
        .child(card)
        .child(render_item_picker_dialog(
            state,
            status_text,
            is_dirty,
            units_rev,
            unit_idx,
            target,
            query,
            catalog_items,
            held_ids,
            known_ids,
            search_label,
            restore_focus,
        ))
        .child(confirm_dialog(
            extra_remove_open,
            move || {
                let (title, desc_tmpl, warn_lbl, confirm_lbl, cancel_lbl, item_name) =
                    state.with(|s| {
                        let name = pending_extra_remove
                            .get()
                            .map(|(_, _, id)| display_item_name(&s.item_name(id)))
                            .unwrap_or_default();
                        (
                            s.t("units.inventory_remove_extra_title"),
                            s.t("units.inventory_remove_extra_desc"),
                            s.t("dialog.warning"),
                            s.t("units.inventory_delete"),
                            s.t("action.cancel"),
                            name,
                        )
                    });
                ConfirmDialogProps {
                    title,
                    message: desc_tmpl.replace("{item}", &item_name),
                    variant: DialogVariant::Warning,
                    badge_text: warn_lbl,
                    confirm_text: confirm_lbl,
                    cancel_text: cancel_lbl,
                }
            },
            move || {
                let Some((binding, entry_idx, _)) = pending_extra_remove.get() else {
                    return;
                };
                pending_extra_remove.set(None);
                let result = state.with(|s| {
                    let Some(current) = InventorySnapshot::capture(s, unit_idx) else {
                        return Err(s.t("units.inventory_edit_failed"));
                    };
                    if current.binding != binding {
                        return Err(s.t("editor.action_error.stale.binding_changed"));
                    }
                    s.remove_unit_item(binding.record_id, entry_idx)
                });
                is_dirty.set(state.with(|s| s.is_dirty()));
                match result {
                    Ok(()) => {
                        restore_focus.set(Some(ItemFocusTarget {
                            binding,
                            slot: entry_idx,
                        }));
                        status_text.set(Some((
                            state.with(|s| s.t("units.inventory_updated")),
                            false,
                        )));
                        units_rev.update(|r| *r = r.wrapping_add(1));
                    }
                    Err(msg) => {
                        status_text.set(Some((msg, true)));
                    }
                }
            },
            move || {
                pending_extra_remove.set(None);
            },
        ))
}

/// Centered item search dialog used by both `Add` and `Swap`.
#[allow(clippy::too_many_arguments)]
fn render_item_picker_dialog(
    state: Stored<AppState>,
    status_text: Signal<Option<(String, bool)>>,
    is_dirty: Signal<bool>,
    units_rev: Signal<usize>,
    unit_idx: usize,
    target: Signal<Option<ItemTarget>>,
    query: Signal<String>,
    catalog_items: Vec<(u32, String)>,
    held_ids: Rc<BTreeSet<u32>>,
    known_ids: Rc<BTreeSet<u32>>,
    search_label: String,
    restore_focus: Signal<Option<ItemFocusTarget>>,
) -> impl IntoElement {
    let title = state.with(|s| s.t("units.inventory_picker_title"));
    let cancel = state.with(|s| s.t("action.cancel"));
    when(
        move || target.get().is_some(),
        move || {
            let title = title.clone();
            let cancel = cancel.clone();
            let items_for_picker = catalog_items.clone();
            let label_for_picker = search_label.clone();
            let close_target = target;
            let close_query = query;
            form_dialog(title.clone(), move || {
                if let Some(picked) = close_target.get() {
                    restore_focus.set(Some(ItemFocusTarget {
                        binding: picked.binding,
                        slot: picked.slot,
                    }));
                }
                close_target.set(None);
                close_query.set(String::new());
            })
            .child(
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
                                move || {
                                    if let Some(picked) = close_target.get() {
                                        restore_focus.set(Some(ItemFocusTarget {
                                            binding: picked.binding,
                                            slot: picked.slot,
                                        }));
                                    }
                                    close_target.set(None);
                                    close_query.set(String::new());
                                },
                            )),
                    )
                    .child(render_item_picker(
                        state,
                        status_text,
                        is_dirty,
                        units_rev,
                        unit_idx,
                        target,
                        query,
                        items_for_picker,
                        Rc::clone(&held_ids),
                        Rc::clone(&known_ids),
                        label_for_picker,
                        restore_focus,
                    )),
            )
        },
    )
}

/// Inline item search: a stable search field plus a filtered, bounded result list.
#[allow(clippy::too_many_arguments)]
fn render_item_picker(
    state: Stored<AppState>,
    status_text: Signal<Option<(String, bool)>>,
    is_dirty: Signal<bool>,
    units_rev: Signal<usize>,
    unit_idx: usize,
    target: Signal<Option<ItemTarget>>,
    query: Signal<String>,
    catalog_items: Vec<(u32, String)>,
    held_ids: Rc<BTreeSet<u32>>,
    known_ids: Rc<BTreeSet<u32>>,
    search_label: String,
    restore_focus: Signal<Option<ItemFocusTarget>>,
) -> impl IntoElement {
    let picker_ref = element_ref();
    let picker_focused = signal(false);
    picker_ref.on_focus_in(move || picker_focused.set(true));
    picker_ref.on_focus_out(move || picker_focused.set(false));
    let highlight = signal(None::<usize>);
    let selected_item = signal(None::<ItemCandidate>);
    let visible: Signal<Vec<ItemCandidate>> = signal(Vec::new());
    effect(move || {
        query.get();
        highlight.set(None);
        selected_item.set(None);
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
                if let Some(picked) = close_target.get() {
                    restore_focus.set(Some(ItemFocusTarget {
                        binding: picked.binding,
                        slot: picked.slot,
                    }));
                }
                close_target.set(None);
                query.set(String::new());
            },
        );
    }
    {
        let highlight_known_ids = Rc::clone(&known_ids);
        let apply_highlight = move || {
            let Some(index) = highlight.get() else {
                return;
            };
            let Some(candidate) = visible.get().get(index).cloned() else {
                return;
            };
            let Some(picked) = target.get() else {
                return;
            };
            let available = state.with(|s| {
                InventorySnapshot::capture(s, unit_idx).is_some_and(|snapshot| {
                    item_candidate_availability(
                        &candidate,
                        picked.action,
                        &snapshot,
                        highlight_known_ids.contains(&candidate.item_id),
                    )
                    .is_available()
                })
            });
            if available {
                selected_item.set(Some(candidate));
            }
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
    let results = dynamic({
        let known_ids = Rc::clone(&known_ids);
        let items = catalog_items.clone();
        let held_ids = Rc::clone(&held_ids);
        let search_label = search_label.clone();
        move || {
            let raw = query.get();
            let matches = filter_item_candidates(&items, &held_ids, &raw, ITEM_RESULT_LIMIT);
            let total = matches.len();
            visible.set(matches.clone());
            let highlighted = highlight.get().filter(|index| *index < matches.len());
            if matches.is_empty() {
                let note = if raw.trim().is_empty() {
                    search_label.clone()
                } else {
                    state.with(|s| s.t("units.inventory_no_match"))
                };
                return text(note)
                    .text_xs()
                    .text_color(colors::TEXT_MUTED)
                    .into_element();
            }
            let action = target.get().map(|target| target.action);
            let snapshot = state.with(|s| InventorySnapshot::capture(s, unit_idx));
            let list = view().flex_col().w_full().gap(px(1.0)).children(
                matches.into_iter().enumerate().map(|(index, candidate)| {
                    let row_known_ids = Rc::clone(&known_ids);
                    let availability = snapshot.as_ref().map_or(
                        CandidateAvailability::Unknown(CandidateUnknownReason::UnresolvedIdentity),
                        |snapshot| {
                            action.map_or(
                                CandidateAvailability::Unknown(
                                    CandidateUnknownReason::UnresolvedIdentity,
                                ),
                                |action| {
                                    item_candidate_availability(
                                        &candidate,
                                        action,
                                        snapshot,
                                        row_known_ids.contains(&candidate.item_id),
                                    )
                                },
                            )
                        },
                    );
                    let available = availability.is_available();
                    let label = format!(
                        "{} 0x{:08X}{}{}",
                        candidate.name,
                        candidate.item_id,
                        if candidate.held { " · held" } else { "" },
                        if available {
                            String::new()
                        } else {
                            format!(" · {}", availability.detail())
                        }
                    );
                    let is_highlighted = highlighted == Some(index);
                    let candidate_for_press = candidate.clone();
                    view()
                        .w_full()
                        .min_w(px(0.0))
                        .flex_row()
                        .items_center()
                        .gap(px(6.0))
                        .focusable(false)
                        .role(AccessibilityRole::Button)
                        .label(label)
                        .test_id(&format!("item-option-{index}"))
                        .accessibility_state(move || AccessibilityState {
                            selected: is_highlighted,
                            disabled: !available,
                            ..AccessibilityState::default()
                        })
                        .px(px(8.0))
                        .py(px(3.0))
                        .rounded_md()
                        .border(px(1.0))
                        .border_color(if is_highlighted {
                            colors::BORDER_DEFAULT
                        } else {
                            colors::TRANSPARENT
                        })
                        .bg(if is_highlighted {
                            colors::BG_BTN_SECONDARY
                        } else {
                            colors::BG_HEADER
                        })
                        .hover(|style| style.bg(colors::BG_BTN_GHOST_HOVER))
                        .active(|style| style.bg(colors::BG_BTN_SECONDARY_ACTIVE))
                        .on_press(move |_: &()| {
                            if available {
                                selected_item.set(Some(candidate_for_press.clone()));
                            }
                        })
                        .child(
                            text(candidate.name)
                                .flex_1()
                                .min_w(px(0.0))
                                .truncate()
                                .text_xs()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(if available {
                                    colors::TEXT_SECONDARY
                                } else {
                                    colors::TEXT_MUTED
                                }),
                        )
                        .child(
                            text(format!("0x{:08X}", candidate.item_id))
                                .flex_none()
                                .text_xs()
                                .font_family("monospace")
                                .text_color(colors::TEXT_MUTED),
                        )
                }),
            );
            view()
                .flex_col()
                .w_full()
                .gap(px(2.0))
                .child(when(move || total >= ITEM_RESULT_LIMIT, {
                    let total = total.to_string();
                    move || {
                        text(
                            state
                                .with(|s| s.t("units.inventory_limit"))
                                .replace("{count}", &total),
                        )
                        .text_xs()
                        .text_color(colors::TEXT_MUTED)
                    }
                }))
                .child(
                    scroll()
                        .max_h(px(ITEM_RESULT_HEIGHT))
                        .flex_col()
                        .child(list),
                )
                .into_element()
        }
    });

    let preview_known_ids = Rc::clone(&known_ids);
    let preview = dynamic(move || {
        let Some(candidate) = selected_item.get() else {
            return view().into_element();
        };
        let (choose_label, add_label, replace_label, gate_reason, gate_ok) = state.with(|s| {
            let ok = InventoryWriteGate::for_state(s).allows_write();
            (
                s.t("editor.picker.choose"),
                s.t("units.inventory_add"),
                s.t("units.inventory_replace"),
                write_block_message(s),
                ok,
            )
        });
        let action_label = match target.get().map(|picked| picked.action) {
            Some(ItemAction::Replace { .. }) => replace_label,
            Some(ItemAction::Add) | None => add_label,
        };
        let preview_ids = Rc::clone(&preview_known_ids);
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
                text(format!("{} 0x{:08X}", candidate.name, candidate.item_id))
                    .text_xs()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(colors::TEXT_PRIMARY),
            )
            .child(
                text(if gate_ok {
                    action_label
                } else {
                    format!("{action_label} · {gate_reason}")
                })
                .text_xs()
                .text_color(if gate_ok {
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
                        let Some(picked) = target.get() else {
                            return;
                        };
                        let intent = match picked.action {
                            ItemAction::Add => InventoryIntent::Add {
                                item_id: candidate.item_id,
                            },
                            ItemAction::Replace { entry_index } => InventoryIntent::Replace {
                                entry_index,
                                item_id: candidate.item_id,
                            },
                        };
                        let result = state.with(|s| {
                            let Some(snap) = InventorySnapshot::capture(s, unit_idx) else {
                                return Err(s.t("units.inventory_edit_failed"));
                            };
                            if snap.binding != picked.binding {
                                return Err(s.t("editor.action_error.stale.binding_changed"));
                            }
                            if let Err(err) =
                                plan_inventory_action(&snap, intent, |id| preview_ids.contains(&id))
                            {
                                return Err(err.label().to_owned());
                            }
                            match intent {
                                InventoryIntent::Add { item_id } => {
                                    s.add_unit_item(picked.binding.record_id, item_id)
                                }
                                InventoryIntent::Replace {
                                    entry_index,
                                    item_id,
                                } => s.replace_unit_item(
                                    picked.binding.record_id,
                                    entry_index,
                                    item_id,
                                ),
                                InventoryIntent::Remove { entry_index } => {
                                    s.remove_unit_item(picked.binding.record_id, entry_index)
                                }
                            }
                        });
                        is_dirty.set(state.with(|s| s.is_dirty()));
                        match result {
                            Ok(()) => {
                                restore_focus.set(Some(ItemFocusTarget {
                                    binding: picked.binding,
                                    slot: picked.slot,
                                }));
                                target.set(None);
                                query.set(String::new());
                                status_text.set(Some((
                                    state.with(|s| s.t("units.inventory_updated")),
                                    false,
                                )));
                                units_rev.update(|r| *r = r.wrapping_add(1));
                            }
                            Err(msg) => {
                                status_text.set(Some((msg, true)));
                            }
                        }
                    },
                )
                .disabled(!gate_ok)
                .accessibility_label(move || {
                    if gate_ok {
                        Some(choose_label.clone().into())
                    } else {
                        Some(format!("{choose_label} — {gate_reason}").into())
                    }
                }),
            )
            .into_element()
    });

    view()
        .flex_col()
        .w_full()
        .min_w(px(0.0))
        .gap(px(4.0))
        .element_ref(&picker_ref)
        .child(search_input_box_auto_focus_fluid(search_label, query))
        .child(results)
        .child(preview)
        .into_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn binding(session: u64, revision: u64, record: u64) -> InventoryBinding {
        InventoryBinding {
            workspace_id: WorkspaceId(1),
            session_id: SessionId(session),
            folder_generation: FolderGeneration(1),
            file_id: FileId(7),
            document_generation: DocumentGeneration(1),
            document_revision: DocumentRevision(revision),
            record_id: OpaqueRecordId(record),
        }
    }

    fn snapshot(binding: InventoryBinding, ids: &[(u32, u8)]) -> InventorySnapshot {
        InventorySnapshot {
            binding,
            entries: ids
                .iter()
                .enumerate()
                .map(|(entry_index, (item_id, tag))| InventoryEntry {
                    entry_index,
                    item_id: *item_id,
                    tag: *tag,
                    extra: if *tag == 0x61 { [9; 8] } else { [0; 8] },
                })
                .collect(),
            capacity: CARRIED_ITEM_CAPACITY,
        }
    }

    #[test]
    fn old_picker_result_cannot_cross_a_session_or_record() {
        let open = binding(1, 1, 10);
        let snapshot = snapshot(open, &[(0x100, 0x41)]);
        let newer = binding(1, 2, 10);
        assert_eq!(
            apply_inventory_plan(
                &snapshot,
                newer,
                InventoryIntent::Add { item_id: 0x200 },
                |_| true
            ),
            Err(InventoryPlanError::StaleBinding)
        );
        let other_record = binding(1, 1, 11);
        assert_eq!(
            apply_inventory_plan(
                &snapshot,
                other_record,
                InventoryIntent::Remove { entry_index: 0 },
                |_| true
            ),
            Err(InventoryPlanError::StaleBinding)
        );
    }

    #[test]
    fn replacing_an_extra_entry_is_refused_without_data_loss() {
        let observed = binding(2, 5, 10);
        let snapshot = snapshot(observed, &[(0x100, 0x61), (0x200, 0x41)]);
        let original = snapshot.entries.clone();
        let result = apply_inventory_plan(
            &snapshot,
            observed,
            InventoryIntent::Replace {
                entry_index: 0,
                item_id: 0x300,
            },
            |_| true,
        );
        assert_eq!(
            result,
            Err(InventoryPlanError::UnverifiedExtra { entry_index: 0 })
        );
        assert_eq!(snapshot.entries, original);
        // Re-selecting the same IID must not silently normalise the extended entry.
        assert_eq!(
            plan_inventory_action(
                &snapshot,
                InventoryIntent::Replace {
                    entry_index: 0,
                    item_id: 0x100,
                },
                |_| true,
            ),
            Err(InventoryPlanError::UnverifiedExtra { entry_index: 0 })
        );
        assert_eq!(
            plan_inventory_action(
                &snapshot,
                InventoryIntent::Remove { entry_index: 0 },
                |_| true,
            ),
            Err(InventoryPlanError::ExtraLossNotPreviewed { entry_index: 0 })
        );
    }

    #[test]
    fn add_respects_capacity_and_uses_the_next_physical_position() {
        let observed = binding(2, 5, 10);
        let full = snapshot(
            observed,
            &[
                (1, 0x41),
                (2, 0x41),
                (3, 0x41),
                (4, 0x41),
                (5, 0x41),
                (6, 0x41),
            ],
        );
        assert_eq!(
            plan_inventory_action(&full, InventoryIntent::Add { item_id: 7 }, |_| true),
            Err(InventoryPlanError::Capacity)
        );
        let partial = snapshot(observed, &[(1, 0x41), (2, 0x41)]);
        let entries = apply_inventory_plan(
            &partial,
            observed,
            InventoryIntent::Add { item_id: 0x999 },
            |id| id == 0x999,
        )
        .expect("known ordinary item fits");
        assert_eq!(entries.len(), 3);
        assert_eq!(entries[2].entry_index, 2);
        assert_eq!(entries[2].tag, 0x41);
    }

    #[test]
    fn unknown_catalog_identity_is_not_created() {
        let observed = binding(2, 5, 10);
        let snapshot = snapshot(observed, &[]);
        assert_eq!(
            plan_inventory_action(
                &snapshot,
                InventoryIntent::Add {
                    item_id: 0xDEAD_BEEF
                },
                |_| { false }
            ),
            Err(InventoryPlanError::UnknownItem {
                item_id: 0xDEAD_BEEF
            })
        );
    }

    #[test]
    fn failed_remove_keeps_the_original_vector() {
        let observed = binding(2, 5, 10);
        let snapshot = snapshot(observed, &[(1, 0x41)]);
        assert_eq!(
            apply_inventory_plan(
                &snapshot,
                observed,
                InventoryIntent::Remove { entry_index: 4 },
                |_| true
            ),
            Err(InventoryPlanError::MissingEntry)
        );
        assert_eq!(snapshot.entries.len(), 1);
    }

    #[test]
    fn catalog_search_browses_unowned_items_and_matches_hash() {
        let catalog = vec![
            (0x0000_0001, "Iron Sword".to_owned()),
            (0xABCD_EF01, "Potion".to_owned()),
        ];
        let held: BTreeSet<u32> = [0x0000_0001].into_iter().collect();
        let browsed = filter_item_candidates(&catalog, &held, "", 20);
        assert_eq!(browsed.len(), 2);
        assert!(browsed.iter().any(|candidate| !candidate.held));
        let by_hash = filter_item_candidates(&catalog, &held, "0xabcdef01", 20);
        assert_eq!(by_hash[0].item_id, 0xABCD_EF01);
        assert!(filter_item_candidates(&catalog, &held, "no such item", 20).is_empty());
    }

    #[test]
    fn focus_request_is_scoped_to_the_observed_binding() {
        let requested = Some(ItemFocusTarget {
            binding: binding(3, 4, 5),
            slot: 2,
        });
        assert!(item_focus_matches(requested, binding(3, 4, 5), 2));
        assert!(!item_focus_matches(requested, binding(3, 4, 6), 2));
        assert!(!item_focus_matches(requested, binding(3, 5, 5), 2));
        assert!(!item_focus_matches(requested, binding(3, 4, 5), 1));
    }
}
