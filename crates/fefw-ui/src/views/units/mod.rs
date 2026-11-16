//! Master-detail Units Studio workstation layout coordinating roster and detail panels.
//!
//! Follows NSH Design Guides & the redesign specification (03 §3.1, §3.3):
//! - Compact roster column paired with a dense, fully visible detail grid
//! - Detail areas split by task: identity, stats, masteries, arts & skills, items
//! - No page tabs and no single long page: at the 1280×840 baseline every area is on screen
//! - Selection changes re-bind every area synchronously, without stale values
//! - A save with zero character records shows one centered empty state, never placeholder fields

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
pub fn units_pane(
    state: Stored<AppState>,
    status_text: Signal<Option<(String, bool)>>,
    selected_unit: Signal<usize>,
    is_dirty: Signal<bool>,
    drafts_revision: Signal<u64>,
    compact: bool,
) -> impl IntoElement {
    let search_text = signal(String::new());
    // Pane-owned picker state: created once for the pane so a press on an entry's edit action
    // survives the re-render it triggers.
    let skill_target = signal(None::<crate::views::units::unit_skills::SkillTarget>);
    let skill_query = signal(String::new());
    // Roster mutations change how many records exist; the inspector and roster chrome must
    // re-evaluate even when the selected index stays 0 (for example, deleting the last unit).
    let units_rev = signal(0usize);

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
                units_rev,
            )
        }))
        .into_element();
    let roster = render_roster_list(
        state,
        status_text,
        selected_unit,
        search_text,
        is_dirty,
        compact,
        units_rev,
        drafts_revision,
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
    units_rev: Signal<usize>,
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

    let overview = render_unit_overview(state, status_text, is_dirty, drafts_revision, unit_idx)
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
    )
    .into_element();
    let inventory = render_unit_inventory(state, status_text, unit_idx, compact).into_element();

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
