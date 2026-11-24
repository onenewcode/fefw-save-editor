//! Raw-file route using the same bounded inspector as the attached details Sheet.

use crate::i18n::EditorLabels;
use nsh_core::prelude::*;

use crate::components::file_details::{FileDetailsLabels, file_details_pane};
use crate::state::{ActiveView, AppState};

pub fn file_content_pane(
    state: Stored<AppState>,
    active_view: Signal<ActiveView>,
) -> impl IntoElement {
    file_content_details(state, move || active_view.set(ActiveView::Files))
}

/// Reads one current FileId; excluded root metadata is never opened as raw bytes.
pub fn file_content_details(
    state: Stored<AppState>,
    on_close: impl Fn() + 'static,
) -> impl IntoElement {
    let labels = state.with(|app| FileDetailsLabels {
        title: app.t("files.content_title"),
        no_file: app.t("files.no_file"),
        path_label: app.t("files.path_label"),
        bytes_label: app.t("files.bytes_label"),
        capability_label: app.t("files.capability_label"),
        excluded_detail: app.t("files.global_metadata"),
        close: app.t("files.back"),
        read_only_state_labels: EditorLabels::new(&app.i18n).readonly_labels(),
    });
    file_details_pane(state, on_close, labels)
}
