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

use nsh_core::prelude::*;
use std::collections::BTreeSet;
use std::rc::Rc;

use crate::state::{AppState, FeedbackStore, PreferencesStore, RecordBinding};
use crate::theme::colors;
use crate::ui::catalog_picker::{CatalogChoice, CatalogChoicesProps, catalog_choices};
use crate::ui::{
    BadgeVariant, ButtonSize, ButtonVariant, CandidateAvailability, CandidateUnknownReason,
    ConfirmDialogProps, DialogVariant, confirm_dialog, form_section_with_action, ui_badge,
    ui_button, ui_sheet,
};

/// Number of carried item positions the game record supports.
pub const CARRIED_ITEM_CAPACITY: usize = 6;
const SLOT_LABEL_WIDTH: f32 = 96.0;

/// Complete identity used by one carried-item edit.
///
/// The fields are public only so headless contract tests can construct observed snapshots; the
/// production capture path reads them from [`AppState`] and the active document binding.
/// Complete identity used by one carried-item edit.
pub type InventoryBinding = RecordBinding;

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
            .active_save()?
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
    pub const fn locale_key(self) -> &'static str {
        match self {
            Self::StaleBinding => "editor.action_error.stale.binding_changed",
            Self::Capacity => "units.inventory_error_capacity",
            Self::MissingEntry => "units.inventory_error_missing_entry",
            Self::UnknownItem { .. } => "units.inventory_error_unknown_item",
            Self::UnknownTag { .. } => "units.inventory_error_unknown_tag",
            Self::UnverifiedExtra { .. } => "units.inventory_error_extra",
            Self::ExtraLossNotPreviewed { .. } => "units.inventory_error_extra_preview",
        }
    }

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
        if state.active_save().is_some() {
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

/// Renders the six-slot carried items panel for `unit_idx`.
#[allow(clippy::too_many_arguments)]
pub fn render_unit_inventory(
    state: Stored<AppState>,
    feedback: FeedbackStore,
    unit_idx: usize,
    _compact: bool,
    target: Signal<Option<ItemTarget>>,
    query: Signal<String>,
    units_rev: Signal<usize>,
    is_dirty: Signal<bool>,
    restore_focus: Signal<Option<ItemFocusTarget>>,
) -> impl IntoElement {
    let preferences = PreferencesStore::for_state(state);
    let pending_extra_remove = signal(None::<(InventoryBinding, usize, u32)>);
    let extra_remove_open = signal(false);
    effect(move || {
        extra_remove_open.set(pending_extra_remove.get().is_some());
    });
    let snapshot = state.with(|s| InventorySnapshot::capture(s, unit_idx));

    let catalog_items: Vec<(u32, String)> = state.with(|s| {
        s.selectable_item_ids()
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

    let capacity = snapshot
        .as_ref()
        .map(|snapshot| (snapshot.entries.len(), snapshot.capacity));
    let capacity_note = move || {
        capacity.map_or_else(String::new, |(occupied, total)| {
            preferences
                .text("units.inventory_capacity")
                .replace("{occupied}", &occupied.to_string())
                .replace("{total}", &total.to_string())
        })
    };

    let cells: Vec<_> = (0..CARRIED_ITEM_CAPACITY)
        .map(|slot_num| {
            let cell_state = state;
            let cell_status = feedback;
            let slot_ref = element_ref();
            let focus_snapshot = snapshot.clone();
            let slot_known_ids = Rc::clone(&known_ids);
            effect(move || {
                if let Some(current) = focus_snapshot.as_ref()
                    && item_focus_matches(restore_focus.get(), current.binding, slot_num)
                {
                    restore_focus.set(None);
                    slot_ref.focus();
                }
            });

            view()
                .test_id(&format!("unit-inventory-slot-{slot_num}"))
                .min_w(px(0.0))
                .py_1()
                .min_h(px(crate::theme::layout::TABLE_ROW_HEIGHT))
                .border_b_1()
                .border_color(colors::BORDER_SUBTLE)
                .flex_row()
                .items_center()
                .gap_2()
                .child(
                    view()
                        .w(px(SLOT_LABEL_WIDTH))
                        .flex_none()
                        .items_start()
                        .child(ui_badge(
                            move || {
                                preferences
                                    .text("units.slot_number")
                                    .replace("{number}", &(slot_num + 1).to_string())
                            },
                            BadgeVariant::Default,
                        )),
                )
                .child(dynamic({
                    let cell_snapshot = snapshot.clone();
                    let cell_known_ids = Rc::clone(&slot_known_ids);
                    move || {
                        let _ = units_rev.get();
                        preferences.language.get();
                        let entry = cell_snapshot
                            .as_ref()
                            .and_then(|snapshot| snapshot.entry(slot_num));
                        if let Some(entry) = entry {
                            let name =
                                display_item_name(&cell_state.with(|s| s.item_name(entry.item_id)));
                            let catalog_known = cell_known_ids.contains(&entry.item_id);
                            let replace_blocked =
                                !catalog_known || !entry.has_known_tag() || entry.has_extra_state();
                            let mut actions = view().flex_row().items_center().flex_none().gap_1();
                            if let Some(binding) = cell_snapshot.as_ref().map(|s| s.binding) {
                                let open_query = query;
                                let open_target = target;
                                let request_slot = slot_num;
                                actions = actions.child(
                                    ui_button(
                                        move || preferences.text("units.inventory_replace"),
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
                                    .accessibility_label(move || {
                                        Some(preferences.text("units.inventory_replace").into())
                                    })
                                    .element_ref(&slot_ref),
                                );
                                let remove_state = cell_state;
                                let remove_status = cell_status;
                                let has_extra = entry.has_extra_state();
                                let remove_entry_idx = entry.entry_index;
                                let remove_item_id = entry.item_id;
                                actions = actions.child(
                                    ui_button(
                                        move || preferences.text("units.inventory_delete"),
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
                                                    binding.record_id(),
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
                                                    remove_status.success(remove_state.with(|s| {
                                                        s.t("units.inventory_updated")
                                                    }));
                                                    units_rev.update(|r| *r = r.wrapping_add(1));
                                                }
                                                Err(msg) => {
                                                    tracing::warn!(error = %msg, "remove carried item failed");
                                                    remove_status.error(remove_state.with(|state| {
                                                        state.t("units.inventory_edit_failed")
                                                    }));
                                                }
                                            }
                                        },
                                    )
                                    .accessibility_label(
                                        move || {
                                            Some(preferences.text("units.inventory_delete").into())
                                        },
                                    ),
                                );
                            }
                            return view()
                                .flex_row()
                                .items_center()
                                .flex_1()
                                .min_w(px(0.0))
                                .gap_2()
                                .child(
                                    text(name)
                                        .test_id(&format!("unit-inventory-name-{slot_num}"))
                                        .flex_1()
                                        .min_w(px(0.0))
                                        .truncate()
                                        .text_sm()
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(colors::TEXT_PRIMARY),
                                )
                                .children(entry.has_extra_state().then(|| {
                                    ui_badge(
                                        move || preferences.text("units.inventory_extra_state"),
                                        BadgeVariant::Accent,
                                    )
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
                            .flex_row()
                            .flex_1()
                            .min_w(px(0.0))
                            .items_center()
                            .gap_2()
                            .child(
                                text(move || preferences.text("units.empty_slot"))
                                    .test_id(&format!("unit-inventory-name-{slot_num}"))
                                    .flex_1()
                                    .text_sm()
                                    .text_color(colors::TEXT_MUTED),
                            )
                            .child(
                                view().flex_row().justify_end().child(
                                    ui_button(
                                        move || preferences.text("units.inventory_add"),
                                        ButtonVariant::Secondary,
                                        ButtonSize::Sm,
                                        move || {
                                            let Some(binding) = binding else {
                                                add_status.error(add_state.with(|s| {
                                                    s.t("editor.action_error.stale.binding_changed")
                                                }));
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
                                    .accessibility_label(move || {
                                        Some(preferences.text("units.inventory_add").into())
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

    let card = form_section_with_action(
        move || preferences.text("units.inventory_title"),
        capacity_note,
        view(),
        view().flex_col().w_full().children(cells),
    );
    view()
        .flex_col()
        .w_full()
        .child(card)
        .child(render_item_picker_dialog(
            state,
            feedback,
            is_dirty,
            units_rev,
            unit_idx,
            target,
            query,
            catalog_items,
            held_ids,
            known_ids,
            restore_focus,
        ))
        .child(confirm_dialog(
            extra_remove_open,
            move || {
                let (title, desc_tmpl, confirm_lbl, cancel_lbl, item_name) = state.with(|s| {
                    let name = pending_extra_remove
                        .get()
                        .map(|(_, _, id)| display_item_name(&s.item_name(id)))
                        .unwrap_or_default();
                    (
                        s.t("units.inventory_remove_extra_title"),
                        s.t("units.inventory_remove_extra_desc"),
                        s.t("units.inventory_delete"),
                        s.t("action.cancel"),
                        name,
                    )
                });
                ConfirmDialogProps {
                    title,
                    message: desc_tmpl.replace("{item}", &item_name),
                    variant: DialogVariant::Warning,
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
                    s.remove_unit_item(binding.record_id(), entry_idx)
                });
                is_dirty.set(state.with(|s| s.is_dirty()));
                match result {
                    Ok(()) => {
                        restore_focus.set(Some(ItemFocusTarget {
                            binding,
                            slot: entry_idx,
                        }));
                        feedback.success(state.with(|s| s.t("units.inventory_updated")));
                        units_rev.update(|r| *r = r.wrapping_add(1));
                    }
                    Err(msg) => {
                        tracing::warn!(error = %msg, "remove carried item failed");
                        feedback.error(state.with(|state| state.t("units.inventory_edit_failed")));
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
    feedback: FeedbackStore,
    is_dirty: Signal<bool>,
    units_rev: Signal<usize>,
    unit_idx: usize,
    target: Signal<Option<ItemTarget>>,
    query: Signal<String>,
    catalog_items: Vec<(u32, String)>,
    held_ids: Rc<BTreeSet<u32>>,
    known_ids: Rc<BTreeSet<u32>>,
    restore_focus: Signal<Option<ItemFocusTarget>>,
) -> impl IntoElement {
    let preferences = PreferencesStore::for_state(state);
    when(
        move || target.get().is_some(),
        move || {
            let items_for_picker = catalog_items.clone();
            ui_sheet(
                signal(true),
                move || preferences.text("units.inventory_picker_title"),
                move || preferences.text("action.cancel"),
                render_item_picker(
                    state,
                    feedback,
                    is_dirty,
                    units_rev,
                    unit_idx,
                    target,
                    query,
                    items_for_picker,
                    Rc::clone(&held_ids),
                    Rc::clone(&known_ids),
                    restore_focus,
                ),
                move || {
                    if let Some(picked) = target.get_untracked() {
                        restore_focus.set(Some(ItemFocusTarget {
                            binding: picked.binding,
                            slot: picked.slot,
                        }));
                    }
                    target.set(None);
                    query.set(String::new());
                },
            )
        },
    )
}

/// Inline item search: a stable search field plus a filtered, bounded result list.
#[allow(clippy::too_many_arguments)]
fn render_item_picker(
    state: Stored<AppState>,
    feedback: FeedbackStore,
    is_dirty: Signal<bool>,
    units_rev: Signal<usize>,
    unit_idx: usize,
    target: Signal<Option<ItemTarget>>,
    query: Signal<String>,
    catalog_items: Vec<(u32, String)>,
    held_ids: Rc<BTreeSet<u32>>,
    known_ids: Rc<BTreeSet<u32>>,
    restore_focus: Signal<Option<ItemFocusTarget>>,
) -> impl IntoElement {
    let selected_id = signal(None::<u32>);
    let preferences = PreferencesStore::for_state(state);
    let choices = computed({
        let known_ids = Rc::clone(&known_ids);
        let items = catalog_items.clone();
        let held_ids = Rc::clone(&held_ids);
        move || {
            preferences.language.get();
            let items = state.with(|app| {
                items
                    .iter()
                    .map(|(id, _)| (*id, display_item_name(&app.item_name(*id))))
                    .collect::<Vec<_>>()
            });
            let raw = query.get();
            let matches = filter_item_candidates(&items, &held_ids, &raw, usize::MAX);
            let action = target.get().map(|target| target.action);
            let snapshot = state.with(|s| InventorySnapshot::capture(s, unit_idx));
            matches
                .into_iter()
                .map(|candidate| {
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
                    CatalogChoice {
                        id: candidate.item_id,
                        label: candidate.name,
                        detail: String::new(),
                        availability,
                    }
                })
                .collect::<Vec<_>>()
        }
    });

    let preview_known_ids = Rc::clone(&known_ids);
    let preview = dynamic(move || {
        preferences.language.get();
        let Some(item_id) = selected_id.get() else {
            return view().into_element();
        };
        let availability = choices
            .get()
            .into_iter()
            .find(|choice| choice.id == item_id)
            .map(|choice| choice.availability);
        let (choose_label, add_label, replace_label, gate_reason, gate_ok) = state.with(|s| {
            let ok = InventoryWriteGate::for_state(s).allows_write()
                && availability
                    .as_ref()
                    .is_some_and(CandidateAvailability::is_available);
            (
                s.t("editor.picker.choose"),
                s.t("units.inventory_add"),
                s.t("units.inventory_replace"),
                if ok {
                    String::new()
                } else {
                    s.t("editor.readonly.read_only")
                },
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
            .gap_1()
            .p_2()
            .rounded_md()
            .bg(colors::BG_CARD_SUBTLE)
            .border(px(1.0))
            .border_color(colors::BORDER_SUBTLE)
            .child(
                text(state.with(|app| display_item_name(&app.item_name(item_id))))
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
            .child(state.with(|app| {
                crate::ui::catalog_description(
                    app.item_descriptions(item_id),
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
                        if !gate_ok {
                            return;
                        }
                        let Some(picked) = target.get() else {
                            return;
                        };
                        let intent = match picked.action {
                            ItemAction::Add => InventoryIntent::Add { item_id },
                            ItemAction::Replace { entry_index } => InventoryIntent::Replace {
                                entry_index,
                                item_id,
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
                                return Err(s.t(err.locale_key()));
                            }
                            match intent {
                                InventoryIntent::Add { item_id } => {
                                    s.add_unit_item(picked.binding.record_id(), item_id)
                                }
                                InventoryIntent::Replace {
                                    entry_index,
                                    item_id,
                                } => s.replace_unit_item(
                                    picked.binding.record_id(),
                                    entry_index,
                                    item_id,
                                ),
                                InventoryIntent::Remove { entry_index } => {
                                    s.remove_unit_item(picked.binding.record_id(), entry_index)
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
                                feedback.success(state.with(|s| s.t("units.inventory_updated")));
                                units_rev.update(|r| *r = r.wrapping_add(1));
                            }
                            Err(msg) => {
                                tracing::warn!(error = %msg, "apply carried item selection failed");
                                feedback.error(
                                    state.with(|state| state.t("units.inventory_edit_failed")),
                                );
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
        .flex_1()
        .min_h(px(0.0))
        .w_full()
        .min_w(px(0.0))
        .gap_1()
        .child(catalog_choices(CatalogChoicesProps {
            query,
            choices,
            selected: selected_id,
            search_label: (move || SharedString::from(preferences.text("units.inventory_search")))
                .into_reactive()
                .into(),
            empty_label: (move || {
                preferences.language.get();
                SharedString::from(
                    state.with(|app| app.catalog_choices_empty_text("units.inventory_no_match")),
                )
            })
            .into_reactive()
            .into(),
            test_prefix: "item-option",
            on_preview: None,
        }))
        .child(preview)
        .into_element()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::workspace::{
        DocumentGeneration, DocumentRevision, FileId, FolderGeneration, OpaqueRecordId, SessionId,
        WorkspaceId,
    };

    fn binding(session: u64, revision: u64, record: u64) -> InventoryBinding {
        InventoryBinding::from_observed(
            WorkspaceId(1),
            SessionId(session),
            FolderGeneration(1),
            FileId(7),
            DocumentGeneration(1),
            DocumentRevision(revision),
            OpaqueRecordId(record),
        )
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
