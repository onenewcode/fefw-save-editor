//! FEFW Save Editor: Root Application Layout & UI Coordinator.
//!
//! Follows NSH Design Guides & Impeccable Design Standards:
//! - Primary Action Toolbar at Top
//! - Responsive Main Workspace: Sidebar + Scrollable Domain Pane + Sliding Diff Drawer
//! - Proper Bottom Status Strip anchored to window bottom

use nsh_core::prelude::*;

use crate::components::{render_diff_drawer, render_sidebar, render_status_bar, render_toolbar};
use crate::state::{AppState, Tab};
use crate::theme::colors;
use crate::ui::render_empty_state;
use crate::views::{convoy_pane, economy_pane, flags_pane, supports_pane, units_pane};

#[derive(Debug, Clone, PartialEq, Props)]
pub struct FefwSaveEditorAppProps {}

#[derive(Debug, Clone, PartialEq, Event)]
#[allow(dead_code)]
pub enum FefwSaveEditorAppEvent {
    Noop,
}

#[component]
pub fn FefwSaveEditorApp(
    _props: FefwSaveEditorAppProps,
    _cx: Scope<FefwSaveEditorAppEvent>,
) -> impl IntoElement {
    let state = stored(AppState::new());
    let has_save = signal(false);
    let is_dirty = signal(false);
    let active_tab = signal(Tab::Units);
    let diff_open = signal(false);
    let status_text = signal(Option::<(String, bool)>::None);
    let selected_unit = signal(0usize);
    let diff_count = signal(0usize);

    view()
        .flex_col()
        .w_full()
        .h_full()
        .bg(colors::BG_APP)
        .text_color(colors::TEXT_PRIMARY)
        // 1. Top Action Toolbar
        .child(render_toolbar(
            state,
            status_text,
            diff_open,
            diff_count,
            has_save,
            is_dirty,
        ))
        // 2. Main Workspace: Empty State onboarding when no save loaded, or full workbench when loaded
        .child(
            view()
                .flex_1()
                .w_full()
                .h_full()
                .child(when(
                    move || !has_save.get(),
                    move || render_empty_state(state, status_text, has_save, is_dirty),
                ))
                .child(when(
                    move || has_save.get(),
                    move || {
                        view()
                            .flex_row()
                            .w_full()
                            .h_full()
                            // Left Navigation Sidebar
                            .child(render_sidebar(active_tab))
                            // Center Domain Content Area with Scroll
                            .child(
                                scroll()
                                    .flex_1()
                                    .p(px(20.0))
                                    .gap(px(16.0))
                                    .bg(colors::BG_APP)
                                    // Dynamic Tab Header Title
                                    .child(
                                        view()
                                            .flex_col()
                                            .gap(px(4.0))
                                            .child(
                                                text(move || match active_tab.get() {
                                                    Tab::Units => "Characters & Unit Studio",
                                                    Tab::Convoy => "Convoy Storage Warehouse",
                                                    Tab::Economy => "Treasury, Rules & Progression",
                                                    Tab::Supports => "Social Relationship Matrix",
                                                    Tab::Flags => "Game Flag Registry",
                                                })
                                                .text_xl()
                                                .font_weight(FontWeight::BOLD)
                                                .text_color(colors::TEXT_HEADING),
                                            )
                                            .child(
                                                text(move || match active_tab.get() {
                                                    Tab::Units => {
                                                        "Inspect and modify unit stats, caps, proficiencies, and equipment."
                                                    }
                                                    Tab::Convoy => {
                                                        "Manage 1,329 inventory supply slots, stack quantities, and defragment storage."
                                                    }
                                                    Tab::Economy => {
                                                        "Adjust gold treasury, renown, karma shards, and campaign difficulty."
                                                    }
                                                    Tab::Supports => {
                                                        "View and adjust affinity points, unlock conversation milestones."
                                                    }
                                                    Tab::Flags => {
                                                        "Search and toggle story progression, recruitment, and event flags."
                                                    }
                                                })
                                                .text_xs()
                                                .text_color(colors::TEXT_MUTED),
                                            ),
                                    )
                                    // Dynamic Tab Panes via NSH when(...)
                                    .child(when(
                                        move || active_tab.get() == Tab::Units,
                                        move || units_pane(state, status_text, selected_unit),
                                    ))
                                    .child(when(
                                        move || active_tab.get() == Tab::Convoy,
                                        move || convoy_pane(state, status_text),
                                    ))
                                    .child(when(
                                        move || active_tab.get() == Tab::Economy,
                                        move || economy_pane(state, status_text),
                                    ))
                                    .child(when(
                                        move || active_tab.get() == Tab::Supports,
                                        move || supports_pane(state, status_text),
                                    ))
                                    .child(when(
                                        move || active_tab.get() == Tab::Flags,
                                        move || flags_pane(state, status_text),
                                    )),
                            )
                            // Right Pre-Save Diff Drawer
                            .child(render_diff_drawer(diff_open, diff_count))
                    },
                )),
        )
        // 3. Bottom Status Strip (proper desktop status bar)
        .child(render_status_bar(status_text, state))
}
