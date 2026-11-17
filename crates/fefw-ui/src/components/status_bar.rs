//! Bottom Status Bar displaying operational notifications and active file path.
//!
//! Follows NSH Design Guides & Impeccable Standards:
//! - Anchored cleanly at the bottom edge
//! - Dual-lane alignment: status notifications on left, active path & locale on right
//! - High-contrast semantic indicators for errors and success

use nsh_core::prelude::*;

use crate::state::{ActiveView, AppState};
use crate::theme::colors;

pub fn render_status_bar(
    status_text: Signal<Option<(String, bool)>>,
    has_save: Signal<bool>,
    lang_signal: Signal<String>,
    file_revision: Signal<u64>,
    state: Stored<AppState>,
    active_view: Signal<ActiveView>,
) -> impl IntoElement {
    view()
        .flex_row()
        .items_center()
        .justify_between()
        .px(px(16.0))
        .py(px(6.0))
        .bg(colors::BG_STATUS)
        .border_t(px(1.0))
        .border_color(colors::BORDER_DEFAULT)
        // Left: Operational message
        .child(
            view().flex_row().items_center().gap(px(6.0)).child(
                text(move || {
                    if let Some((msg, is_err)) = status_text.get() {
                        if is_err {
                            format!("✕ {msg}")
                        } else {
                            format!("✓ {msg}")
                        }
                    } else {
                        let workspace_loaded = has_save.get();
                        let editing = matches!(active_view.get(), ActiveView::Editor(_));
                        state.with(|s| {
                            s.t(match (workspace_loaded, editing) {
                                (false, _) => "status.no_workspace",
                                (true, true) => "status.workspace_ready",
                                (true, false) => "status.workspace_loaded",
                            })
                        })
                    }
                })
                .text_xs()
                .text_color(move || {
                    if let Some((_, is_err)) = status_text.get() {
                        if is_err {
                            colors::STATUS_ERROR
                        } else {
                            colors::STATUS_SUCCESS
                        }
                    } else {
                        colors::TEXT_SECONDARY
                    }
                }),
            ),
        )
        // Right: Active file path & locale
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(12.0))
                .child(
                    text(move || {
                        let _ = lang_signal.get();
                        let _ = file_revision.get();
                        state.with(|s| {
                            let label = s.t("status.file_label");
                            let path = s
                                .active_file_display_path()
                                .unwrap_or_else(|| s.t("status.no_file"));
                            format!("{label}: {path}")
                        })
                    })
                    .max_w(px(420.0))
                    .truncate()
                    .text_xs()
                    .text_color(colors::TEXT_MUTED),
                )
                .child(
                    text(move || state.with(|s| format!("[{}]", s.current_language)))
                        .text_xs()
                        .text_color(colors::TEXT_MUTED),
                ),
        )
}
