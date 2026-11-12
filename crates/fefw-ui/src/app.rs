//! FEFW Save Editor: Root Application Layout & UI Coordinator.

use nsh_core::prelude::*;

use crate::components::{render_diff_drawer, render_sidebar, render_status_bar, render_toolbar};
use crate::state::{AppState, Tab};
use crate::theme::colors;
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
        .child(render_toolbar(state, status_text, diff_open, diff_count))
        // 2. Status Strip
        .child(render_status_bar(status_text))
        // 3. Main Workspace: Navigation Sidebar + Tab Content + Diff Drawer
        .child(
            view()
                .flex_row()
                .w_full()
                .gap(px(1.0))
                // Left Navigation Sidebar
                .child(render_sidebar(active_tab))
                // Center Domain Content Area
                .child(
                    view()
                        .flex_col()
                        .p(px(16.0))
                        .gap(px(12.0))
                        .bg(colors::BG_APP)
                        // Dynamic Tab Header Title
                        .child(
                            text(move || match active_tab.get() {
                                Tab::Units => "👥 Characters & Unit Studio",
                                Tab::Convoy => "📦 Convoy Storage Warehouse (1,329 Slots)",
                                Tab::Economy => "💰 Economy, Rules & Game Progression",
                                Tab::Supports => "🤝 Support Matrix & Relationship Graph",
                                Tab::Flags => "🚩 Dynamic Flag Registry (4.17MB High-Speed Index)",
                            })
                            .text_xl()
                            .font_weight(FontWeight::BOLD)
                            .text_color(colors::TEXT_HEADING),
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
                .child(render_diff_drawer(diff_open, diff_count)),
        )
}
