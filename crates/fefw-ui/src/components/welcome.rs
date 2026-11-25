//! Welcome Screen & Empty State for FEFW Save Editor.
//!
//! Follows ergonomic design standards:
//! - One clear primary action: choose the game's save folder in the system's folder picker
//! - Visual prominence: Clean dropzone area with static vector folder icon
//! - Dynamic reactivity: Instantly re-renders when language changes

use std::path::PathBuf;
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
    open_recent: Rc<dyn Fn(PathBuf)>,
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
            let (title, desc, open_folder_lbl, recent_lbl, recent_folders) = state.with(|s| {
                (
                    s.t("empty_state.title"),
                    s.t("empty_state.desc"),
                    s.t("empty_state.open_folder_btn"),
                    s.t("empty_state.recent_folders"),
                    s.config
                        .recent_folders
                        .iter()
                        .filter(|p| p.exists())
                        .cloned()
                        .collect::<Vec<_>>(),
                )
            });
            let open_folder = Rc::clone(&open_folder);
            let open_recent = Rc::clone(&open_recent);

            view()
                .flex_col()
                .items_center()
                .gap(px(16.0))
                .child(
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
                .child(when(
                    {
                        let empty = recent_folders.is_empty();
                        move || !empty
                    },
                    move || {
                        let recent_rows = recent_folders
                            .iter()
                            .cloned()
                            .map(|folder| {
                                let cb = Rc::clone(&open_recent);
                                let name = folder
                                    .file_name()
                                    .map(|n| n.to_string_lossy().into_owned())
                                    .unwrap_or_else(|| folder.display().to_string());
                                let full_path = folder.display().to_string();
                                let action_folder = folder;
                                view()
                                    .flex_row()
                                    .items_center()
                                    .justify_between()
                                    .gap(px(12.0))
                                    .child(
                                        text(full_path)
                                            .text_xs()
                                            .text_color(colors::TEXT_MUTED)
                                            .flex_1()
                                            .truncate(),
                                    )
                                    .child(ui_button(
                                        name,
                                        ButtonVariant::Secondary,
                                        ButtonSize::Sm,
                                        move || (*cb)(action_folder.clone()),
                                    ))
                                    .into_element()
                            })
                            .collect::<Vec<_>>();
                        view()
                            .flex_col()
                            .w(px(580.0))
                            .p(px(16.0))
                            .rounded_lg()
                            .bg(colors::BG_CARD)
                            .border(px(1.0))
                            .border_color(colors::BORDER_SUBTLE)
                            .gap(px(8.0))
                            .child(
                                text(recent_lbl.clone())
                                    .text_xs()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(colors::TEXT_SECONDARY),
                            )
                            .children(recent_rows)
                    },
                ))
        }))
}
