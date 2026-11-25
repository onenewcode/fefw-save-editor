//! Workspace viewport routing the toolbar's selection to its document or directory pane.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use crate::application::workspace::identity::{FileId, SessionId, WorkspaceId};
use nsh_core::prelude::*;

use crate::app::EditorTextContext;
use crate::components::file_details::{FileDetailsLabels, file_details_pane};
use crate::state::{ActiveView, AppState, Tab};
use crate::theme::colors;
use crate::ui::ReadOnlyState;
use crate::views::convoy::{
    ConvoyViewProps, ConvoyViewStateKey, ConvoyViewStatePort, convoy_pane_with_state,
};
use crate::views::{
    SupportsViewState, economy_pane, flags_pane, history_pane, pending_changes_pane,
    supports_pane_with_state, units_pane,
};

#[derive(Clone)]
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
    pub convoy_view_state: Rc<dyn ConvoyViewStatePort>,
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
    pub supports_selected_char: Signal<Option<u32>>,
    pub supports_scroll_offset: Signal<f32>,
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
        convoy_view_state,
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
        supports_selected_char,
        supports_scroll_offset,
        lang_signal,
        file_revision,
        drafts_revision,
        history_search,
        history_sort_descending,
    } = props;

    effect(move || {
        let _ = file_revision.get();
        let _ = drafts_revision.get();
        if let Some((target, synced_unit_idx, synced_tab)) = state.with(|s| {
            s.pending_locate
                .take()
                .map(|t| (t, s.selected_unit_idx, s.active_tab))
        }) {
            match target {
                crate::state::DraftLocateTarget::Units { .. }
                | crate::state::DraftLocateTarget::Skills { .. } => {
                    selected_unit.set(synced_unit_idx);
                    roster_search.set(String::new());
                }
                crate::state::DraftLocateTarget::Convoy {
                    partition_index, ..
                } => {
                    convoy_category.set(partition_index);
                    convoy_page.set(0);
                }
                _ => {}
            }
            active_tab.set(synced_tab);
            active_view.set(ActiveView::Editor(synced_tab));
        }
    });

    dynamic(move || {
        let _ = lang_signal.get();
        let compact = window().width.0 < 1100.0;
        match active_view.get() {
            // File metadata is an attached detail surface reached from the single document
            // selector. Keep the legacy route value readable while the root migrates it to the
            // `file_details` component, and never render a second workspace file registry here.
            ActiveView::Files | ActiveView::FileContent => scroll()
                .flex_1()
                .p_4()
                .bg(colors::BG_APP)
                .child(file_details_pane(
                    state,
                    move || {
                        let editable = state.with(|s| s.save_file.is_some());
                        active_view.set(if editable {
                            ActiveView::Editor(active_tab.get_untracked())
                        } else {
                            ActiveView::FileContent
                        });
                    },
                    state.with(|s| FileDetailsLabels {
                        title: s.t("files.details_title"),
                        no_file: s.t("files.no_file"),
                        path_label: s.t("files.path_label"),
                        bytes_label: s.t("files.bytes_label"),
                        capability_label: s.t("files.capability_label"),
                        excluded_detail: s.t("files.global_metadata"),
                        close: s.t("files.details_close"),
                        read_only_state_labels: EditorTextContext::new(&s.i18n)
                            .readonly_state_labels(&ReadOnlyState::Editable),
                    }),
                ))
                .into_element(),
            ActiveView::PendingChanges => scroll()
                .flex_1()
                .p_4()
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
                .p_4()
                .bg(colors::BG_APP)
                .child(history_pane(
                    state,
                    status_text,
                    history_search,
                    history_sort_descending,
                    active_view,
                    is_dirty,
                    file_revision,
                    drafts_revision,
                ))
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
                Rc::clone(&convoy_view_state),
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
                supports_selected_char,
                supports_scroll_offset,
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
    convoy_view_state: Rc<dyn ConvoyViewStatePort>,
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
    supports_selected_char: Signal<Option<u32>>,
    supports_scroll_offset: Signal<f32>,
    lang_signal: Signal<String>,
    file_revision: Signal<u64>,
    drafts_revision: Signal<u64>,
    compact: bool,
) -> AnyElement {
    view()
        .flex_1()
        .flex_col()
        .min_w(px(0.0))
        .min_h(px(0.0))
        .w_full()
        .h_full()
        .p_4()
        .gap(px(if compact { 12.0 } else { 16.0 }))
        .bg(colors::BG_APP)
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
                        Tab::Convoy => {
                            let key = state.with(|state| {
                                ConvoyViewStateKey::from_state(state).unwrap_or_else(|| {
                                    ConvoyViewStateKey::new(WorkspaceId(0), SessionId(0), FileId(0))
                                })
                            });
                            convoy_pane_with_state(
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
                                ConvoyViewProps::new(Rc::clone(&convoy_view_state), key),
                            )
                            .into_element()
                        }
                        Tab::Economy => scroll()
                            .flex_1()
                            .child(economy_pane(state, status_text, is_dirty))
                            .into_element(),
                        Tab::Supports => supports_pane_with_state(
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
                            SupportsViewState {
                                selected_char: supports_selected_char,
                                scroll_offset: supports_scroll_offset,
                            },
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
                            is_dirty,
                        )
                        .into_element(),
                    }
                })),
        )
        .into_element()
}
