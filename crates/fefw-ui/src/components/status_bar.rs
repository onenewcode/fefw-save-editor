//! Bottom Status Bar displaying operational notifications and file load paths.

use nsh_core::prelude::*;

use crate::theme::colors;

pub fn render_status_bar(status_text: Signal<Option<(String, bool)>>) -> impl IntoElement {
    view().px(px(16.0)).py(px(4.0)).bg(colors::BG_STATUS).child(
        text(move || {
            if let Some((msg, is_err)) = status_text.get() {
                if is_err {
                    format!("❌ {msg}")
                } else {
                    format!("✓ {msg}")
                }
            } else {
                "Ready. Load a save file (.sav) to begin.".to_string()
            }
        })
        .text_xs()
        .text_color(colors::TEXT_SECONDARY),
    )
}
