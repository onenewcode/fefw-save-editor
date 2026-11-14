//! Main workspace shell coordinating active views, center content, and responsive sidebars.
//!
//! Follows NSH Design Guides & Architecture Specification (04-nsh-interface.md §2.1 & §4.1):
//! - Fixed layout shell preserving view state across switches
//! - Clean dispatch to Files, PendingChanges, History, Recovery, and Editor domains
//! - Dynamic tab headers and tab pane routing

use nsh_core::prelude::*;

use crate::components::render_sidebar;
use crate::state::{ActiveView, AppState, Tab};
use crate::theme::colors;
use crate::views::{
    convoy_pane, economy_pane, file_content_pane, files_list_pane, flags_pane, history_pane,
    pending_changes_pane, recovery_pane, supports_pane, units_pane,
};

#[derive(Clone, Copy)]
pub struct WorkspaceShellProps {
    pub active_view: Signal<ActiveView>,
    pub active_tab: Signal<Tab>,
    pub is_dirty: Signal<bool>,
    pub selected_unit: Signal<usize>,
    pub lang_signal: Signal<String>,
    pub file_revision: Signal<u64>,
}

pub fn render_workspace_shell(
    state: Stored<AppState>,
    status_text: Signal<Option<(String, bool)>>,
    props: WorkspaceShellProps,
) -> impl IntoElement {
    let WorkspaceShellProps {
        active_view,
        active_tab,
        is_dirty,
        selected_unit,
        lang_signal,
        file_revision,
    } = props;

    dynamic(move || match active_view.get() {
        ActiveView::Files => scroll()
            .flex_1()
            .p(px(20.0))
            .bg(colors::BG_APP)
            .child(files_list_pane(
                state,
                status_text,
                active_view,
                file_revision,
            ))
            .into_element(),
        ActiveView::FileContent => scroll()
            .flex_1()
            .p(px(20.0))
            .bg(colors::BG_APP)
            .child(file_content_pane(state, active_view))
            .into_element(),
        ActiveView::PendingChanges => scroll()
            .flex_1()
            .p(px(20.0))
            .bg(colors::BG_APP)
            .child(pending_changes_pane(
                state,
                status_text,
                is_dirty,
                active_view,
            ))
            .into_element(),
        ActiveView::History => scroll()
            .flex_1()
            .p(px(20.0))
            .bg(colors::BG_APP)
            .child(history_pane(state, status_text))
            .into_element(),
        ActiveView::Recovery => scroll()
            .flex_1()
            .p(px(20.0))
            .bg(colors::BG_APP)
            .child(recovery_pane(state, status_text, active_view))
            .into_element(),
        ActiveView::Editor(_) => view()
            .flex_1()
            .flex_row()
            .w_full()
            .h_full()
            // Left Navigation Sidebar
            .child(render_sidebar(active_tab, state, lang_signal))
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
                                text(move || {
                                    let _ = lang_signal.get();
                                    let key = match active_tab.get() {
                                        Tab::Units => "tab_headers.units_title",
                                        Tab::Convoy => "tab_headers.convoy_title",
                                        Tab::Economy => "tab_headers.economy_title",
                                        Tab::Supports => "tab_headers.supports_title",
                                        Tab::Flags => "tab_headers.flags_title",
                                    };
                                    state.with(|s| s.t(key))
                                })
                                .text_xl()
                                .font_weight(FontWeight::BOLD)
                                .text_color(colors::TEXT_HEADING),
                            )
                            .child(
                                text(move || {
                                    let _ = lang_signal.get();
                                    let key = match active_tab.get() {
                                        Tab::Units => "tab_headers.units_desc",
                                        Tab::Convoy => "tab_headers.convoy_desc",
                                        Tab::Economy => "tab_headers.economy_desc",
                                        Tab::Supports => "tab_headers.supports_desc",
                                        Tab::Flags => "tab_headers.flags_desc",
                                    };
                                    state.with(|s| s.t(key))
                                })
                                .text_xs()
                                .text_color(colors::TEXT_MUTED),
                            ),
                    )
                    // Dynamic Tab Panes via NSH dynamic(...)
                    .child(dynamic(move || {
                        let _ = file_revision.get();
                        match active_tab.get() {
                            Tab::Units => {
                                units_pane(state, status_text, selected_unit).into_element()
                            }
                            Tab::Convoy => convoy_pane(state, status_text).into_element(),
                            Tab::Economy => economy_pane(state, status_text).into_element(),
                            Tab::Supports => supports_pane(state, status_text).into_element(),
                            Tab::Flags => flags_pane(state, status_text).into_element(),
                        }
                    })),
            )
            .into_element(),
    })
}
