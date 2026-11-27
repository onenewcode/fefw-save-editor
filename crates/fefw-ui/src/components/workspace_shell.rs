//! Routed workspace content; viewport and locale updates never replace the canvas.

use crate::i18n::EditorLabels;

use nsh_core::prelude::*;

use crate::components::file_details::{FileDetailsLabels, file_details_pane};
use crate::state::{
    ActiveView, DraftsStore, FeedbackStore, NavigationStore, PreferencesStore, Tab, WorkspaceStore,
};
use crate::views::convoy::convoy_pane;
use crate::views::files::files_list_pane;
use crate::views::{
    economy_pane, flags_pane, history_pane, pending_changes_pane, supports_pane, units_pane,
};

/// Displays one route for one file identity with state owned outside the routed subtree.
pub fn render_workspace_shell() -> impl IntoElement {
    let workspace = WorkspaceStore::get();
    let navigation = NavigationStore::get();
    let drafts = DraftsStore::get();
    let feedback = FeedbackStore::get();
    view()
        .test_id("workspace-canvas")
        .flex_1()
        .min_w(px(0.0))
        .min_h(px(0.0))
        .p_4()
        .child(dynamic(move || {
            let route = navigation.active_view.get();
            let file = workspace.current_file.get();
            let _ = workspace.generation.get();
            untracked(move || {
                let state = workspace.state;
                let feedback = feedback;
                match route {
                    ActiveView::Files => {
                        files_list_pane(state, feedback, navigation.active_view, workspace.revision)
                            .into_element()
                    }
                    ActiveView::FileContent => {
                        scroll().flex_1().child(file_details()).into_element()
                    }
                    ActiveView::PendingChanges => pending_changes_pane(
                        state,
                        feedback,
                        drafts.dirty,
                        drafts.revision,
                        workspace.revision,
                    )
                    .into_element(),
                    ActiveView::History => history_pane(
                        state,
                        feedback,
                        navigation.history_query,
                        navigation.history_descending,
                        navigation.active_view,
                        drafts.dirty,
                        workspace.revision,
                        drafts.revision,
                    )
                    .into_element(),
                    ActiveView::Editor(tab) => {
                        let Some(file) = file else {
                            return view().into_element();
                        };
                        let document = navigation.document(file);
                        match tab {
                            Tab::Units => {
                                units_pane(state, feedback, document, drafts.dirty, drafts.revision)
                                    .into_element()
                            }
                            Tab::Convoy => {
                                convoy_pane(state, feedback, drafts.dirty, document).into_element()
                            }
                            Tab::Economy => scroll()
                                .flex_1()
                                .min_h(px(0.0))
                                .child(economy_pane(state, feedback, drafts.dirty))
                                .into_element(),
                            Tab::Supports => supports_pane(
                                state,
                                feedback,
                                drafts.dirty,
                                drafts.revision,
                                document,
                            )
                            .into_element(),
                            Tab::Flags => flags_pane(state, feedback, drafts.dirty, document.flags)
                                .into_element(),
                        }
                    }
                }
            })
        }))
}

/// File details shared by read-only file content and the global inspection Sheet.
pub fn file_details() -> impl IntoElement {
    let workspace = WorkspaceStore::get();
    let navigation = NavigationStore::get();
    let preferences = PreferencesStore::get();
    let labels = FileDetailsLabels {
        title: preferences.text("files.details_title"),
        no_file: preferences.text("files.no_file"),
        path_label: preferences.text("files.path_label"),
        bytes_label: preferences.text("files.bytes_label"),
        capability_label: preferences.text("files.capability_label"),
        excluded_detail: preferences.text("files.global_metadata"),
        close: preferences.text("files.details_close"),
        read_only_state_labels: workspace
            .state
            .with(|app| EditorLabels::new(&app.i18n).readonly_labels()),
    };
    file_details_pane(
        workspace.state,
        move || {
            navigation.details_open.set(false);
            workspace.restore_focus();
            if navigation.active_view.get_untracked() == ActiveView::FileContent
                && let Some(file) = workspace.current_file.get_untracked()
            {
                navigation.navigate(
                    if workspace.editable() {
                        ActiveView::Editor(navigation.document(file).active_tab.get_untracked())
                    } else {
                        ActiveView::Files
                    },
                    Some(file),
                );
            }
        },
        labels,
    )
}
