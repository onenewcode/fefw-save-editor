//! Welcome Screen & Empty State for FEFW Save Editor.
//!
//! Follows ergonomic design standards:
//! - One clear primary action: choose the game's save folder in the system's folder picker
//! - Visual prominence: Clean dropzone area with static vector folder icon
//! - Dynamic reactivity: Instantly re-renders when language changes

use std::rc::Rc;

use nsh_core::prelude::*;

use crate::state::AppState;
use crate::theme::colors;
use crate::ui::{ButtonSize, ButtonVariant, icon_folder, ui_button};

pub fn render_welcome_screen(
    state: Stored<AppState>,
    lang_signal: Signal<String>,
    folder_dialog_open: Signal<bool>,
    open_folder: Rc<dyn Fn()>,
) -> impl IntoElement {
    // The hero button is the only folder affordance on this screen, so it owns the focus that
    // returns when the in-app fallback dialog closes.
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
            let (title, desc, open_folder_lbl) = state.with(|s| {
                (
                    s.t("empty_state.title"),
                    s.t("empty_state.desc"),
                    s.t("empty_state.open_folder_btn"),
                )
            });
            let open_folder = Rc::clone(&open_folder);

            view().flex_col().items_center().child(
                // Central Hero Card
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
                    // Primary action: the system's folder picker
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
                                    move || (*open_folder)(),
                                )
                                .element_ref(&hero_ref),
                            ),
                    ),
            )
        }))
}
