//! Master-detail Units Studio workstation layout coordinating roster and detail panels.
//!
//! Follows NSH Design Guides & Impeccable Standards:
//! - Compact roster column paired with a multi-column detail workspace
//! - All character fields visible together at the 1280x840 desktop baseline
//! - Real dynamic CQRS bindings for all character modifications
//! - Zero phantom states: selection changes synchronously re-bind all child views

pub mod roster_list;
pub mod unit_inventory;
pub mod unit_masteries;
pub mod unit_overview;
pub mod unit_stats;

use nsh_core::prelude::*;

use crate::state::AppState;
use roster_list::render_roster_list;
use unit_inventory::render_unit_inventory;
use unit_masteries::render_unit_masteries;
use unit_overview::render_unit_overview;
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

    let inspector = if compact {
        scroll()
            .flex_1()
            .min_w(px(0.0))
            .min_h(px(0.0))
            .child(dynamic(move || {
                let idx = selected_unit.get();
                render_unit_inspector(state, status_text, is_dirty, idx, true)
            }))
            .into_element()
    } else {
        view()
            .flex_1()
            .min_w(px(0.0))
            .min_h(px(0.0))
            .child(dynamic(move || {
                let idx = selected_unit.get();
                render_unit_inspector(state, status_text, is_dirty, idx, false)
            }))
            .into_element()
    };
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

fn render_unit_inspector(
    state: Stored<AppState>,
    status_text: Signal<Option<(String, bool)>>,
    is_dirty: Signal<bool>,
    unit_idx: usize,
    compact: bool,
) -> impl IntoElement {
    let overview = render_unit_overview(state, status_text, is_dirty, unit_idx).into_element();
    let stats = view()
        .flex_1()
        .min_w(px(0.0))
        .min_h(px(0.0))
        .child(render_unit_stats(
            state,
            status_text,
            is_dirty,
            unit_idx,
            compact,
        ))
        .into_element();
    let masteries = view()
        .flex_1()
        .min_w(px(0.0))
        .min_h(px(0.0))
        .child(render_unit_masteries(
            state,
            status_text,
            is_dirty,
            unit_idx,
            compact,
        ))
        .into_element();
    let inventory = render_unit_inventory(state, status_text, unit_idx, compact).into_element();

    if compact {
        view()
            .flex_col()
            .gap(px(12.0))
            .w_full()
            .child(overview)
            .child(stats)
            .child(masteries)
            .child(inventory)
    } else {
        view()
            .flex_col()
            .w_full()
            .h_full()
            .min_h(px(0.0))
            .gap(px(12.0))
            .child(overview)
            .child(
                view()
                    .flex_row()
                    .flex_1()
                    .w_full()
                    .min_h(px(0.0))
                    .gap(px(12.0))
                    .child(view().w(relative(0.43)).min_w(px(0.0)).child(stats))
                    .child(view().flex_1().min_w(px(0.0)).child(masteries)),
            )
            .child(inventory)
    }
}
