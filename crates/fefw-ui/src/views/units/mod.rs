//! Master-Detail Units Studio workstation layout coordinating roster, stats, masteries, and inventory.
//!
//! Follows NSH Design Guides & Impeccable Standards:
//! - Split view layout: 280px Left Master Roster + Responsive Flex Right Detail Inspector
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
) -> impl IntoElement {
    let search_text = signal(String::new());

    view()
        .flex_row()
        .w_full()
        .h_full()
        .gap(px(14.0))
        // 1. Left Master: Dynamic Character Roster (280px)
        .child(render_roster_list(
            state,
            status_text,
            selected_unit,
            search_text,
        ))
        // 2. Right Detail: Inspector Scroll Area (flex-1)
        .child(
            scroll()
                .flex_1()
                .gap(px(12.0))
                // A. Top Overview Strip
                .child(render_unit_overview(state, status_text, selected_unit))
                // B. Core Data Split: Left 9 Stats, Right 13 Masteries
                .child(
                    view()
                        .flex_row()
                        .w_full()
                        .gap(px(12.0))
                        .child(view().flex_1().child(render_unit_stats(
                            state,
                            status_text,
                            selected_unit,
                        )))
                        .child(view().flex_1().child(render_unit_masteries(
                            state,
                            status_text,
                            selected_unit,
                        ))),
                )
                // C. Bottom Equipment & Inventory
                .child(render_unit_inventory(state, status_text, selected_unit)),
        )
}
