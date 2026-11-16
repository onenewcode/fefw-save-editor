//! Master-detail Units Studio workstation layout coordinating roster and detail panels.
//!
//! Follows NSH Design Guides & the redesign specification (03 §3.1, §3.3):
//! - Compact roster column paired with a dense, fully visible detail grid
//! - Detail areas split by task: identity, stats, masteries, arts & skills, items
//! - No page tabs and no single long page: at the 1280×840 baseline every area is on screen
//! - Selection changes re-bind every area synchronously, without stale values

pub mod new_unit;
pub mod roster_list;
pub mod unit_inventory;
pub mod unit_masteries;
pub mod unit_overview;
pub mod unit_skills;
pub mod unit_stats;

use nsh_core::prelude::*;

use crate::state::AppState;
use roster_list::render_roster_list;
use unit_inventory::render_unit_inventory;
use unit_masteries::render_unit_masteries;
use unit_overview::render_unit_overview;
use unit_skills::render_unit_skills;
use unit_stats::render_unit_stats;

/// Root view coordinator for the Characters & Unit Studio tab pane.
pub fn units_pane(
    state: Stored<AppState>,
    status_text: Signal<Option<(String, bool)>>,
    selected_unit: Signal<usize>,
    is_dirty: Signal<bool>,
    compact: bool,
) -> impl IntoElement {
    let search_text = signal(String::new());
    // Pane-owned picker state: created once for the pane so a press on an entry's edit action
    // survives the re-render it triggers.
    let skill_target = signal(None::<crate::views::units::unit_skills::SkillTarget>);
    let skill_query = signal(String::new());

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
                idx,
                compact,
                skill_target,
                skill_query,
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
    unit_idx: usize,
    compact: bool,
    skill_target: Signal<Option<crate::views::units::unit_skills::SkillTarget>>,
    skill_query: Signal<String>,
) -> impl IntoElement {
    let overview = render_unit_overview(state, status_text, is_dirty, unit_idx).into_element();
    let stats = render_unit_stats(state, status_text, is_dirty, unit_idx, compact).into_element();
    let masteries =
        render_unit_masteries(state, status_text, is_dirty, unit_idx, compact).into_element();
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
    }
}
