//! Version history: catalog list, comparison, restore preview, and export.

pub mod compare;
pub mod export;
pub mod history_delete;
pub mod list;
pub mod restore;

use nsh_core::prelude::*;

use crate::state::history::HistorySubMode;
use crate::state::{ActiveView, AppState, FeedbackStore};

pub use compare::history_compare_pane;
pub use export::history_export_pane;
pub use history_delete::HistoryDeleteConfirmation;
pub use list::history_list_pane;
pub use restore::history_restore_pane;

#[allow(clippy::too_many_arguments)]
pub fn history_pane(
    state: Stored<AppState>,
    feedback: FeedbackStore,
    search: Signal<String>,
    sort_descending: Signal<bool>,
    active_view: Signal<ActiveView>,
    is_dirty: Signal<bool>,
    file_revision: Signal<u64>,
    drafts_revision: Signal<u64>,
) -> impl IntoElement {
    let sub_mode = signal(HistorySubMode::List);

    dynamic(move || match sub_mode.get() {
        HistorySubMode::List => {
            history_list_pane(state, feedback, sub_mode, search, sort_descending).into_element()
        }
        HistorySubMode::Compare => history_compare_pane(state, sub_mode).into_element(),
        HistorySubMode::RestorePreview => scroll()
            .flex_1()
            .min_h(px(0.0))
            .child(history_restore_pane(
                state,
                feedback,
                sub_mode,
                active_view,
                is_dirty,
                file_revision,
                drafts_revision,
            ))
            .into_element(),
        HistorySubMode::Export => scroll()
            .flex_1()
            .min_h(px(0.0))
            .child(history_export_pane(state, feedback, sub_mode, is_dirty))
            .into_element(),
    })
}
