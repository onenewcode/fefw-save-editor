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
    lang_signal: Signal<String>,
    folder_dialog_open: Signal<bool>,
    folder_dialog_path: Signal<String>,
    folder_dialog_error: Signal<Option<String>>,
) -> impl IntoElement {
    // The hero button is the only folder affordance on this screen, so it owns the focus that
    // returns when the folder dialog closes.
    let hero_ref = element_ref();
    let hero_was_open = signal(false);
    effect(move || {
        let open = folder_dialog_open.get();
        if hero_was_open.get() && !open {
            hero_ref.focus();
        }
        hero_was_open.set(open);
    });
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
            let (title, desc, open_folder_lbl, g_title, g_atomic, g_snap, g_history, g_convoy) =
                state.with(|s| {
                    (
                        s.t("empty_state.title"),
                        s.t("empty_state.desc"),
                        s.t("empty_state.open_folder_btn"),
                        s.t("empty_state.guarantees_title"),
                        s.t("empty_state.guarantee_atomic"),
                        s.t("empty_state.guarantee_snapshot"),
                        s.t("empty_state.guarantee_history"),
                        s.t("empty_state.guarantee_convoy"),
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
                        // Action Button (Open Game Folder)
                        .child(
                            view()
                                .flex_row()
                                .items_center()
                                .justify_center()
                                .pt(px(8.0))
                                .child(
                                    ui_button(
                                        open_folder_lbl,
                                        ButtonVariant::Primary,
                                        ButtonSize::Lg,
                                        move || {
                                            folder_dialog_path.set(state.with(|s| {
                                                s.config
                                                    .last_game_folder
                                                    .as_ref()
                                                    .map(|path| path.display().to_string())
                                                    .unwrap_or_default()
                                            }));
                                            folder_dialog_error.set(None);
                                            folder_dialog_open.set(true);
                                        },
                                    )
                                    .element_ref(&hero_ref),
                                ),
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
                                .child(ui_badge(
                                    state.with(|s| s.t("empty_state.safety_badge")),
                                    BadgeVariant::Success,
                                ))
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
                                .child(guarantee_line(g_atomic))
                                .child(guarantee_line(g_snap))
                                .child(guarantee_line(g_history))
                                .child(guarantee_line(g_convoy)),
                        ),
                )
        }))
}

/// One guarantee bullet: the marker keeps its own column so wrapped lines indent under the
/// text instead of starting at the bullet.
fn guarantee_line(text_value: String) -> impl IntoElement {
    view()
        .flex_row()
        .items_start()
        .gap(px(6.0))
        .child(text("•").text_xs().text_color(colors::TEXT_SECONDARY))
        .child(
            text(text_value)
                .flex_1()
                .min_w(px(0.0))
                .text_xs()
                .text_color(colors::TEXT_SECONDARY),
        )
}
