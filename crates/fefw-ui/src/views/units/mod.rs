//! Master-detail Units Studio workstation layout coordinating roster and detail panels.
//!
//! Follows NSH Design Guides & the redesign specification (03 §3.1, §3.3):
//! - Compact roster column paired with a dense, fully visible detail grid
//! - Detail areas split by task: identity, stats, masteries, arts & skills, items
//! - No page tabs and no single long page: at the 1280×840 baseline every area is on screen
//! - Selection changes re-bind every area synchronously, without stale values
//! - A save with zero character records shows one centered empty state, never placeholder fields

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

pub mod new_unit;
pub mod roster_list;
pub mod unit_inventory;
pub mod unit_masteries;
pub mod unit_overview;
pub mod unit_skills;
pub mod unit_stats;

use fefw_core::app::workspace::{FieldId, OpaqueRecordId};
use nsh_core::prelude::*;

use crate::state::AppState;
use crate::theme::colors;
use crate::ui::DraftCallback;
use roster_list::render_roster_list;
use unit_inventory::render_unit_inventory;
use unit_masteries::render_unit_masteries;
use unit_overview::render_unit_overview;
use unit_skills::render_unit_skills;
use unit_stats::render_unit_stats;

/// Stable draft-table key for one numeric field of one unit record.
pub(crate) fn unit_draft_key(
    state: Stored<AppState>,
    record_id: Option<OpaqueRecordId>,
    field: &str,
) -> Option<String> {
    let record_id = record_id?;
    let file = state.with(|s| s.current_file_id)?;
    Some(format!("unit:{}:{}:{field}", file.0, record_id.0))
}

/// Stores a unit numeric field draft in the shared table until Enter commits or steppers settle.
pub(crate) fn unit_draft_callback(
    state: Stored<AppState>,
    is_dirty: Signal<bool>,
    drafts_revision: Signal<u64>,
    key: Option<String>,
    record_id: Option<OpaqueRecordId>,
    field_id: &str,
) -> DraftCallback {
    let field_id = FieldId::new(field_id);
    Box::new(move |opt_text, is_invalid| {
        let (Some(key), Some(record_id)) = (key.as_deref(), record_id) else {
            return;
        };
        let dirty = state.with(|s| {
            let validation_error = is_invalid.then(|| s.t("units.invalid_draft"));
            if let Some(text) = opt_text {
                if let Some(file_id) = s.current_file_id {
                    s.drafts.set_unit_text(
                        key,
                        file_id,
                        record_id,
                        field_id.clone(),
                        text.to_string(),
                        false,
                    );
                }
                if let (Some(error), Some(draft)) = (validation_error, s.drafts.drafts.get_mut(key))
                {
                    draft.validation_error = Some(error);
                }
            } else {
                s.drafts.remove(key);
            }
            s.is_dirty()
        });
        is_dirty.set(dirty);
        drafts_revision.update(|revision| *revision = revision.wrapping_add(1));
    })
}

/// Root view coordinator for the Characters & Unit Studio tab pane.
#[allow(clippy::too_many_arguments)]
pub fn units_pane(
    state: Stored<AppState>,
    status_text: Signal<Option<(String, bool)>>,
    selected_unit: Signal<usize>,
    search_text: Signal<String>,
    sort_mode: Signal<usize>,
    scroll_offsets: Signal<Rc<RefCell<HashMap<u64, f32>>>>,
    is_dirty: Signal<bool>,
    drafts_revision: Signal<u64>,
    compact: bool,
) -> impl IntoElement {
    // Dialog state lives at the pane so the inspector can keep background controls out of the
    // dialogs' Tab loops while a roster modal is open.
    let new_unit_open = signal(false);
    let confirm_delete_open = signal(false);
    let advanced_open = signal(false);
    let roster_modal_open = signal(false);
    effect(move || {
        roster_modal_open
            .set(new_unit_open.get() || confirm_delete_open.get() || advanced_open.get());
    });
    let roster_search_focused = signal(false);
    let roster_multi_select = signal(false);
    let roster_multi_selection = signal(Vec::<OpaqueRecordId>::new());
    // Home/End keep their text-caret meaning until Up/Down starts list navigation.
    let roster_nav_active = signal(false);
    effect(move || {
        let _ = search_text.get();
        roster_nav_active.set(false);
    });
    effect(move || {
        if !roster_search_focused.get() {
            roster_nav_active.set(false);
        }
    });
    // Pane-owned picker state: created once for the pane so a press on an entry's edit action
    // survives the re-render it triggers.
    let skill_target = signal(None::<crate::views::units::unit_skills::SkillTarget>);
    let skill_query = signal(String::new());
    // Pane-owned too: after the inline picker closes, the row whose Change button opened it
    // takes focus back once its picker-height layout has gone.
    let skill_restore_focus = signal(None::<crate::views::units::unit_skills::SkillFocusTarget>);
    // Carried-item picker: the empty slot it fills and its search text, owned by the pane.
    let item_target = signal(None::<crate::views::units::unit_inventory::ItemTarget>);
    let item_query = signal(String::new());
    // After the item picker closes, the slot that opened it takes focus back.
    let item_restore_focus = signal(None::<crate::views::units::unit_inventory::ItemFocusTarget>);
    // A pending focus request is scoped to the record it was made for; selecting another unit
    // cancels it instead of letting a same-shaped row steal focus later.
    effect(move || {
        let _ = selected_unit.get();
        skill_restore_focus.set(None);
        item_target.set(None);
        item_query.set(String::new());
        item_restore_focus.set(None);
    });
    // A new record is appended at the end of the roster; this asks that exact row to reveal
    // itself once it has a layout. Carrying the index keeps a stale request from scrolling a
    // different row selected later.
    let reveal_selected = signal(None::<usize>);
    let restore_anchor = signal(true);
    effect(move || {
        let selected = selected_unit.get();
        if reveal_selected
            .get()
            .is_some_and(|target| target != selected)
        {
            reveal_selected.set(None);
        }
    });
    // Roster mutations change how many records exist; the inspector and roster chrome must
    // re-evaluate even when the selected index stays 0 (for example, deleting the last unit).
    let units_rev = signal(0usize);
    effect(move || {
        let _ = search_text.get();
        roster_multi_selection.set(Vec::new());
    });
    let last_roster_count = signal(usize::MAX);
    effect(move || {
        // Roster add/delete changes what the batch actions target; clear the stable-identity
        // selection when the count changes. A same-count revision (for example a level batch)
        // leaves a retained failed selection intact.
        let _ = units_rev.get();
        let count = state.with(|s| s.save_file.as_ref().map_or(0, |f| f.unit_count()));
        if last_roster_count.get() != usize::MAX && last_roster_count.get() != count {
            roster_multi_selection.set(Vec::new());
        }
        last_roster_count.set(count);
    });

    let inspector = scroll()
        .flex_1()
        .min_w(px(0.0))
        .min_h(px(0.0))
        .child(dynamic(move || {
            let idx = selected_unit.get();
            render_unit_inspector(
                state,
                status_text,
                is_dirty,
                drafts_revision,
                idx,
                compact,
                skill_target,
                skill_query,
                skill_restore_focus,
                item_target,
                item_query,
                item_restore_focus,
                units_rev,
                roster_modal_open,
                advanced_open,
            )
        }))
        .into_element();
    let roster = render_roster_list(
        state,
        status_text,
        selected_unit,
        search_text,
        sort_mode,
        scroll_offsets,
        is_dirty,
        compact,
        units_rev,
        drafts_revision,
        reveal_selected,
        roster_search_focused,
        roster_nav_active,
        new_unit_open,
        confirm_delete_open,
        roster_multi_select,
        roster_multi_selection,
        roster_modal_open,
        restore_anchor,
    );
    if compact {
        view()
            .flex_col()
            .w_full()
            .h_full()
            .gap(px(12.0))
            .child(roster)
            .child(inspector)
    } else {
        view()
            .flex_row()
            .w_full()
            .h_full()
            .gap(px(14.0))
            .child(roster)
            .child(inspector)
    }
}

#[allow(clippy::too_many_arguments)]
fn render_unit_inspector(
    state: Stored<AppState>,
    status_text: Signal<Option<(String, bool)>>,
    is_dirty: Signal<bool>,
    drafts_revision: Signal<u64>,
    unit_idx: usize,
    compact: bool,
    skill_target: Signal<Option<crate::views::units::unit_skills::SkillTarget>>,
    skill_query: Signal<String>,
    skill_restore_focus: Signal<Option<crate::views::units::unit_skills::SkillFocusTarget>>,
    item_target: Signal<Option<crate::views::units::unit_inventory::ItemTarget>>,
    item_query: Signal<String>,
    item_restore_focus: Signal<Option<crate::views::units::unit_inventory::ItemFocusTarget>>,
    units_rev: Signal<usize>,
    roster_modal_open: Signal<bool>,
    advanced_open: Signal<bool>,
) -> AnyElement {
    // Subscribe this render to record-count changes, including deletion of the last unit.
    let _ = units_rev.get();
    let empty_state = state.with(|s| match s.save_file.as_ref() {
        None => Some(("units.no_save_title", "units.no_save_desc")),
        Some(file) if file.unit_count() == 0 => {
            Some(("units.empty_roster_title", "units.empty_roster_desc"))
        }
        Some(_) => None,
    });
    if let Some((title_key, desc_key)) = empty_state {
        let (title, desc, hint) = state.with(|s| {
            let hint = if title_key == "units.empty_roster_title" {
                s.t("units.empty_roster_hint")
            } else {
                String::new()
            };
            (s.t(title_key), s.t(desc_key), hint)
        });
        // Fill the inspector and center one deliberate empty-state card instead of leaving a
        // large blank work area under a cramped panel.
        let mut card = view()
            .w(px(560.0))
            .max_w(relative(1.0))
            .p(px(22.0))
            .rounded_lg()
            .bg(colors::BG_CARD)
            .border(px(1.0))
            .border_color(colors::BORDER_DEFAULT)
            .flex_col()
            .gap(px(8.0))
            .child(
                text(title)
                    .text_lg()
                    .font_weight(FontWeight::BOLD)
                    .text_color(colors::TEXT_HEADING),
            )
            .child(text(desc).text_sm().text_color(colors::TEXT_SECONDARY));
        if !hint.is_empty() {
            card = card.child(text(hint).text_xs().text_color(colors::TEXT_MUTED));
        }
        return view()
            .w_full()
            .h_full()
            .flex()
            .items_center()
            .justify_center()
            .p(px(16.0))
            .child(card)
            .into_element();
    }

    let overview = render_unit_overview(
        state,
        status_text,
        is_dirty,
        drafts_revision,
        unit_idx,
        roster_modal_open,
        advanced_open,
    )
    .into_element();
    let stats = render_unit_stats(
        state,
        status_text,
        is_dirty,
        drafts_revision,
        units_rev,
        unit_idx,
        compact,
    )
    .into_element();
    let masteries = render_unit_masteries(
        state,
        status_text,
        is_dirty,
        drafts_revision,
        units_rev,
        unit_idx,
        compact,
    )
    .into_element();
    let skills = render_unit_skills(
        state,
        status_text,
        is_dirty,
        unit_idx,
        !compact,
        skill_target,
        skill_query,
        skill_restore_focus,
    )
    .into_element();
    let inventory = render_unit_inventory(
        state,
        status_text,
        unit_idx,
        compact,
        item_target,
        item_query,
        units_rev,
        is_dirty,
        item_restore_focus,
    )
    .into_element();

    if compact {
        // Narrow windows become one reversible column; each area keeps its own heading.
        view()
            .flex_col()
            .w_full()
            .gap(px(12.0))
            .child(overview)
            .child(stats)
            .child(masteries)
            .child(skills)
            .child(inventory)
            .into_element()
    } else {
        // Desktop: two balanced columns so every area stays visible without page scrolling.
        // Fields keep one line of sight per task, and neither column grows tall enough to
        // push the other below the fold.
        view()
            .flex_col()
            .w_full()
            .gap(px(12.0))
            .child(overview)
            .child(
                view()
                    .flex_row()
                    .w_full()
                    .gap(px(12.0))
                    // Left: the fields users edit most, in one aligned form column.
                    .child(
                        view()
                            .w(relative(0.56))
                            .min_w(px(0.0))
                            .flex_col()
                            .gap(px(12.0))
                            .child(stats)
                            .child(masteries),
                    )
                    // Right: reference content, which needs no editing space.
                    .child(
                        view()
                            .flex_1()
                            .min_w(px(0.0))
                            .flex_col()
                            .gap(px(12.0))
                            .child(skills)
                            .child(inventory),
                    ),
            )
            .into_element()
    }
}
