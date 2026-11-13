//! Bottom Status Bar displaying operational notifications and active file path.
//!
//! Follows NSH Design Guides & Impeccable Standards:
//! - Anchored cleanly at the bottom edge
//! - Dual-lane alignment: status notifications on left, active path & locale on right
//! - High-contrast semantic indicators for errors and success

use nsh_core::prelude::*;

use crate::state::AppState;
use crate::theme::colors;

pub fn render_status_bar(
    status_text: Signal<Option<(String, bool)>>,
    state: Stored<AppState>,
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
                        "Ready. Load a save file (.sav) to begin.".to_string()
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
                        state.with(|s| {
                            if let Some(save) = &s.save_file {
                                if let Some(path) = &save.container().path {
                                    format!("File: {}", path.display())
                                } else {
                                    "File: [In-Memory Save]".to_string()
                                }
                            } else {
                                "No File Loaded".to_string()
                            }
                        })
                    })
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
