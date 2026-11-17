//! Version history, comparisons, restore previews, export packages, and note editing.

pub mod cleanup;
pub mod compare;
pub mod export;
pub mod list;
pub mod note;
pub mod restore;

use nsh_core::prelude::*;

use crate::state::AppState;
use crate::state::history::HistorySubMode;

pub use cleanup::history_cleanup_pane;
pub use compare::history_compare_pane;
pub use export::history_export_pane;
pub use list::history_list_pane;
pub use note::history_note_pane;
pub use restore::history_restore_pane;

pub fn history_pane(
    state: Stored<AppState>,
    status_text: Signal<Option<(String, bool)>>,
    search: Signal<String>,
    sort_descending: Signal<bool>,
) -> impl IntoElement {
    let sub_mode = signal(HistorySubMode::List);

    dynamic(move || match sub_mode.get() {
        HistorySubMode::List | HistorySubMode::RecycleBin => {
            history_list_pane(state, status_text, sub_mode, search, sort_descending).into_element()
        }
        HistorySubMode::Compare => history_compare_pane(state, sub_mode).into_element(),
        HistorySubMode::RestorePreview => {
            history_restore_pane(state, status_text, sub_mode).into_element()
        }
        HistorySubMode::Export => history_export_pane(state, status_text, sub_mode).into_element(),
        HistorySubMode::Note => history_note_pane(state, status_text, sub_mode).into_element(),
        HistorySubMode::CleanupPreview => {
            history_cleanup_pane(state, status_text, sub_mode).into_element()
        }
    })
}
