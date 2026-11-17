//! Main workspace shell coordinating active views and responsive domain navigation.
//!
//! Follows NSH Design Guides & Architecture Specification (04-nsh-interface.md §2.1 & §4.1):
//! - Fixed layout shell preserving view state across switches
//! - Clean dispatch to Files, PendingChanges, History, Recovery, and Editor domains
//! - Domain navigation in the page header instead of a permanent side column
//! - Dynamic tab headers and tab pane routing

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use nsh_core::prelude::*;

use crate::components::render_domain_nav;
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
    pub roster_search: Signal<String>,
    pub roster_sort: Signal<usize>,
    /// The roster's scroll offset per file, so a return lands where the user left.
    pub roster_scrolls: Signal<Rc<RefCell<HashMap<u64, f32>>>>,
    pub convoy_query: Signal<String>,
    pub convoy_category: Signal<usize>,
    pub convoy_page: Signal<usize>,
    pub convoy_page_size: Signal<usize>,
    pub convoy_sort: Signal<usize>,
    pub flags_query: Signal<String>,
    pub flags_category: Signal<usize>,
    pub flags_page: Signal<usize>,
    pub flags_page_size: Signal<usize>,
    pub flags_sort: Signal<usize>,
    pub supports_query: Signal<String>,
    pub supports_rank: Signal<usize>,
    pub supports_page: Signal<usize>,
    pub supports_page_size: Signal<usize>,
    pub supports_sort: Signal<usize>,
    pub lang_signal: Signal<String>,
    pub file_revision: Signal<u64>,
    pub drafts_revision: Signal<u64>,
    /// History's filter and order, kept at the app root so a tab switch restores them.
    pub history_search: Signal<String>,
    pub history_sort_descending: Signal<bool>,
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
        roster_search,
        roster_sort,
        roster_scrolls,
        convoy_query,
        convoy_category,
        convoy_page,
        convoy_page_size,
        convoy_sort,
        flags_query,
        flags_category,
        flags_page,
        flags_page_size,
        flags_sort,
        supports_query,
        supports_rank,
        supports_page,
        supports_page_size,
        supports_sort,
        lang_signal,
        file_revision,
        drafts_revision,
        history_search,
        history_sort_descending,
    } = props;

    dynamic(move || {
        let _ = lang_signal.get();
        let compact = window().width.0 < 1100.0;
        match active_view.get() {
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
                    drafts_revision,
                    file_revision,
                ))
                .into_element(),
            ActiveView::History => scroll()
                .flex_1()
                .p(px(20.0))
                .bg(colors::BG_APP)
                .child(history_pane(
                    state,
                    status_text,
                    history_search,
                    history_sort_descending,
                ))
                .into_element(),
            ActiveView::Recovery => scroll()
                .flex_1()
                .p(px(20.0))
                .bg(colors::BG_APP)
                .child(recovery_pane(state, status_text, active_view))
                .into_element(),
            ActiveView::Editor(_) => render_editor_workspace(
                state,
                status_text,
                active_tab,
                is_dirty,
                selected_unit,
                roster_search,
                roster_sort,
                roster_scrolls,
                convoy_query,
                convoy_category,
                convoy_page,
                convoy_page_size,
                convoy_sort,
                flags_query,
                flags_category,
                flags_page,
                flags_page_size,
                flags_sort,
                supports_query,
                supports_rank,
                supports_page,
                supports_page_size,
                supports_sort,
                lang_signal,
                file_revision,
                drafts_revision,
                compact,
            ),
        }
    })
}

#[allow(clippy::too_many_arguments)]
fn render_editor_workspace(
    state: Stored<AppState>,
    status_text: Signal<Option<(String, bool)>>,
    active_tab: Signal<Tab>,
    is_dirty: Signal<bool>,
    selected_unit: Signal<usize>,
    roster_search: Signal<String>,
    roster_sort: Signal<usize>,
    roster_scrolls: Signal<Rc<RefCell<HashMap<u64, f32>>>>,
    convoy_query: Signal<String>,
    convoy_category: Signal<usize>,
    convoy_page: Signal<usize>,
    convoy_page_size: Signal<usize>,
    convoy_sort: Signal<usize>,
    flags_query: Signal<String>,
    flags_category: Signal<usize>,
    flags_page: Signal<usize>,
    flags_page_size: Signal<usize>,
    flags_sort: Signal<usize>,
    supports_query: Signal<String>,
    supports_rank: Signal<usize>,
    supports_page: Signal<usize>,
    supports_page_size: Signal<usize>,
    supports_sort: Signal<usize>,
    lang_signal: Signal<String>,
    file_revision: Signal<u64>,
    drafts_revision: Signal<u64>,
    compact: bool,
) -> AnyElement {
    let title = view()
        .flex_col()
        .min_w(px(0.0))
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
        );
    let navigation = render_domain_nav(active_tab, state, lang_signal, compact);
    let header = if compact {
        view()
            .flex_col()
            .w_full()
            .items_start()
            .gap(px(8.0))
            .child(title)
            .child(navigation)
            .into_element()
    } else {
        view()
            .flex_row()
            .w_full()
            .items_center()
            .justify_between()
            .gap(px(20.0))
            .child(title)
            .child(navigation)
            .into_element()
    };

    view()
        .flex_1()
        .flex_col()
        .min_w(px(0.0))
        .min_h(px(0.0))
        .w_full()
        .h_full()
        .p(px(if compact { 16.0 } else { 20.0 }))
        .gap(px(if compact { 12.0 } else { 16.0 }))
        .bg(colors::BG_APP)
        .child(header)
        .child(
            view()
                .flex_1()
                .min_w(px(0.0))
                .min_h(px(0.0))
                .child(dynamic(move || {
                    let _ = file_revision.get();
                    let _ = lang_signal.get();
                    match active_tab.get() {
                        Tab::Units => units_pane(
                            state,
                            status_text,
                            selected_unit,
                            roster_search,
                            roster_sort,
                            roster_scrolls,
                            is_dirty,
                            drafts_revision,
                            compact,
                        )
                        .into_element(),
                        Tab::Convoy => convoy_pane(
                            state,
                            status_text,
                            is_dirty,
                            drafts_revision,
                            compact,
                            convoy_query,
                            convoy_category,
                            convoy_page,
                            convoy_page_size,
                            convoy_sort,
                        )
                        .into_element(),
                        Tab::Economy => scroll()
                            .flex_1()
                            .child(economy_pane(state, status_text, is_dirty))
                            .into_element(),
                        Tab::Supports => supports_pane(
                            state,
                            status_text,
                            is_dirty,
                            drafts_revision,
                            compact,
                            supports_query,
                            supports_rank,
                            supports_page,
                            supports_page_size,
                            supports_sort,
                        )
                        .into_element(),
                        Tab::Flags => flags_pane(
                            state,
                            status_text,
                            compact,
                            flags_query,
                            flags_category,
                            flags_page,
                            flags_page_size,
                            flags_sort,
                        )
                        .into_element(),
                    }
                })),
        )
        .into_element()
}
