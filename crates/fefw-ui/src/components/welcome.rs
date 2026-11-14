//! Welcome Screen & Empty State for FEFW Save Editor.
//!
//! Follows ergonomic design standards:
//! - Visual prominence: Clean dropzone area with static vector folder icon
//! - Primary call-to-action: Browse and open save file
//! - Clear safety communication: Explains atomic write, virgin .bak, and snapshots
//! - Dynamic reactivity: Instantly re-renders when language changes

use nsh_core::prelude::*;

use crate::state::AppState;
use crate::theme::colors;
use crate::ui::{BadgeVariant, ButtonSize, ButtonVariant, icon_folder, ui_badge, ui_button};

pub fn render_welcome_screen(
    state: Stored<AppState>,
    status_text: Signal<Option<(String, bool)>>,
    has_save: Signal<bool>,
    is_dirty: Signal<bool>,
    lang_signal: Signal<String>,
) -> impl IntoElement {
    view()
        .flex_1()
        .flex_col()
        .items_center()
        .justify_center()
        .p(px(32.0))
        .gap(px(24.0))
        .bg(colors::BG_APP)
        .child(dynamic(move || {
            let _ = lang_signal.get();
            let (title, desc, open_folder_lbl, open_file_lbl, g_title, g_atomic, g_snap, g_undo) =
                state.with(|s| {
                    (
                        s.t("empty_state.title"),
                        s.t("empty_state.desc"),
                        s.t("empty_state.open_folder_btn"),
                        s.t("empty_state.open_file_btn"),
                        s.t("empty_state.guarantees_title"),
                        s.t("empty_state.guarantee_atomic"),
                        s.t("empty_state.guarantee_snapshot"),
                        s.t("empty_state.guarantee_undo"),
                    )
                });

            view()
                .flex_col()
                .items_center()
                .gap(px(24.0))
                // 1. Central Hero Dropzone Card
                .child(
                    view()
                        .flex_col()
                        .items_center()
                        .justify_center()
                        .w(px(580.0))
                        .p(px(36.0))
                        .rounded_xl()
                        .bg(colors::BG_CARD)
                        .border(px(1.0))
                        .border_color(colors::BORDER_DEFAULT)
                        .gap(px(16.0))
                        // Icon
                        .child(
                            view()
                                .w(px(64.0))
                                .h(px(64.0))
                                .rounded_full()
                                .bg(colors::BG_CARD_SUBTLE)
                                .border(px(1.0))
                                .border_color(colors::BORDER_DEFAULT)
                                .flex_row()
                                .items_center()
                                .justify_center()
                                .child(icon_folder(32.0)),
                        )
                        // Title
                        .child(
                            text(title)
                                .text_xl()
                                .font_weight(FontWeight::BOLD)
                                .text_color(colors::TEXT_HEADING),
                        )
                        // Subtitle / Description
                        .child(
                            text(desc)
                                .text_sm()
                                .text_color(colors::TEXT_MUTED)
                                .text_center()
                                .w(px(460.0)),
                        )
                        // Action Buttons (Open Folder & Open File)
                        .child(
                            view()
                                .flex_row()
                                .items_center()
                                .gap(px(12.0))
                                .pt(px(8.0))
                                .child(ui_button(
                                    open_folder_lbl,
                                    ButtonVariant::Primary,
                                    ButtonSize::Lg,
                                    move || {
                                        let last_dir =
                                            state.with(|s| s.config.last_game_folder.clone());
                                        let mut dialog = rfd::FileDialog::new();
                                        if let Some(dir) = last_dir {
                                            dialog = dialog.set_directory(dir);
                                        }
                                        if let Some(folder) = dialog.pick_folder() {
                                            state.with(|s| {
                                                s.load_path(folder);
                                                status_text.set(s.status_message.clone());
                                                let loaded = s.save_file.is_some();
                                                has_save.set(loaded);
                                                is_dirty.set(false);
                                            });
                                        }
                                    },
                                ))
                                .child(ui_button(
                                    open_file_lbl,
                                    ButtonVariant::Secondary,
                                    ButtonSize::Lg,
                                    move || {
                                        let last_dir =
                                            state.with(|s| s.config.last_game_folder.clone());
                                        let mut dialog = rfd::FileDialog::new().add_filter(
                                            "FEFW Save Files",
                                            &["sav", "bin", "dat", "*"],
                                        );
                                        if let Some(dir) = last_dir {
                                            dialog = dialog.set_directory(dir);
                                        }
                                        if let Some(path) = dialog.pick_file() {
                                            state.with(|s| {
                                                s.load_path(path);
                                                status_text.set(s.status_message.clone());
                                                let loaded = s.save_file.is_some();
                                                has_save.set(loaded);
                                                is_dirty.set(false);
                                            });
                                        }
                                    },
                                )),
                        ),
                )
                // 2. Safety & Engineering Highlights
                .child(
                    view()
                        .flex_col()
                        .w(px(580.0))
                        .p(px(16.0))
                        .rounded_lg()
                        .bg(colors::BG_CARD_SUBTLE)
                        .border(px(1.0))
                        .border_color(colors::BORDER_SUBTLE)
                        .gap(px(10.0))
                        .child(
                            view()
                                .flex_row()
                                .items_center()
                                .gap(px(8.0))
                                .child(ui_badge("SAFETY", BadgeVariant::Success))
                                .child(
                                    text(g_title)
                                        .text_xs()
                                        .font_weight(FontWeight::BOLD)
                                        .text_color(colors::TEXT_HEADING),
                                ),
                        )
                        .child(
                            view()
                                .flex_col()
                                .gap(px(4.0))
                                .child(
                                    text(format!("• {g_atomic}"))
                                        .text_xs()
                                        .text_color(colors::TEXT_SECONDARY),
                                )
                                .child(
                                    text(format!("• {g_snap}"))
                                        .text_xs()
                                        .text_color(colors::TEXT_SECONDARY),
                                )
                                .child(
                                    text(format!("• {g_undo}"))
                                        .text_xs()
                                        .text_color(colors::TEXT_SECONDARY),
                                ),
                        ),
                )
        }))
}
