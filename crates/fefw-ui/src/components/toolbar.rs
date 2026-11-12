//! Top Application Toolbar following NSH Design Guides:
//! - Clear action hierarchy: single primary Save action, secondary utility actions
//! - Integrated language switcher for UI localization
//! - Full undo/redo CQRS command memento integration

use fefw_core::app::diff::SaveDiff;
use nsh_core::prelude::*;

use crate::state::AppState;
use crate::theme::colors;
use crate::ui::{ButtonSize, ButtonVariant, ui_badge, ui_button};

pub fn render_toolbar(
    state: Stored<AppState>,
    status_text: Signal<Option<(String, bool)>>,
    diff_open: Signal<bool>,
    diff_count: Signal<usize>,
) -> impl IntoElement {
    let cur_lang = state.with(|s| s.current_language.clone());
    let lang_signal = signal(cur_lang);

    view()
        .flex_row()
        .items_center()
        .justify_between()
        .w_full()
        .px(px(16.0))
        .py(px(10.0))
        .bg(colors::BG_HEADER)
        .border_b(px(1.0))
        .border_color(colors::BORDER_DEFAULT)
        // Left Branding & Identity
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(10.0))
                .child(
                    text("FEFW Save Editor")
                        .font_weight(FontWeight::BOLD)
                        .text_base()
                        .text_color(colors::TEXT_HEADING),
                )
                .child(ui_badge("STUDIO", crate::ui::BadgeVariant::Accent))
                .child(
                    text("Fire Emblem: Fortune's Weave")
                        .text_xs()
                        .text_color(colors::TEXT_MUTED),
                ),
        )
        // Right Action Cluster
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(8.0))
                // Language Switcher
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(4.0))
                        .child(ui_button(
                            move || match lang_signal.get().as_str() {
                                "zh-CN" => "🌐 中文",
                                "ja-JP" => "🌐 日本語",
                                _ => "🌐 English",
                            },
                            ButtonVariant::Ghost,
                            ButtonSize::Sm,
                            move || {
                                let next_locale = match lang_signal.get().as_str() {
                                    "en-US" => "zh-CN",
                                    "zh-CN" => "ja-JP",
                                    _ => "en-US",
                                };
                                lang_signal.set(next_locale.to_string());
                                state.with(|s| {
                                    s.set_app_language(next_locale);
                                    status_text.set(s.status_message.clone());
                                });
                            },
                        )),
                )
                .child(view().w(px(1.0)).h(px(16.0)).bg(colors::BORDER_DEFAULT))
                // Open File
                .child(ui_button(
                    "Open Save...",
                    ButtonVariant::Secondary,
                    ButtonSize::Sm,
                    move || {
                        if let Some(path) = rfd::FileDialog::new()
                            .add_filter("FEFW Save Files", &["sav", "bin", "dat", "*"])
                            .pick_file()
                        {
                            state.with(|s| {
                                s.load_file(path);
                                status_text.set(s.status_message.clone());
                            });
                        }
                    },
                ))
                // Detect Emulator
                .child(ui_button(
                    "Detect Emulator",
                    ButtonVariant::Secondary,
                    ButtonSize::Sm,
                    move || {
                        state.with(|s| {
                            s.detect_emulators();
                            status_text.set(s.status_message.clone());
                        });
                    },
                ))
                // Undo / Redo
                .child(ui_button(
                    "Undo",
                    ButtonVariant::Secondary,
                    ButtonSize::Sm,
                    move || {
                        state.with(|s| {
                            if let Some(save) = &mut s.save_file {
                                match s.undo_redo.undo(save) {
                                    Ok(Some(desc)) => {
                                        status_text.set(Some((format!("Undo: {desc}"), false)))
                                    }
                                    Ok(None) => status_text
                                        .set(Some(("Nothing to undo.".to_string(), false))),
                                    Err(e) => {
                                        status_text.set(Some((format!("Undo error: {e}"), true)))
                                    }
                                }
                            }
                        });
                    },
                ))
                .child(ui_button(
                    "Redo",
                    ButtonVariant::Secondary,
                    ButtonSize::Sm,
                    move || {
                        state.with(|s| {
                            if let Some(save) = &mut s.save_file {
                                match s.undo_redo.redo(save) {
                                    Ok(Some(desc)) => {
                                        status_text.set(Some((format!("Redo: {desc}"), false)))
                                    }
                                    Ok(None) => status_text
                                        .set(Some(("Nothing to redo.".to_string(), false))),
                                    Err(e) => {
                                        status_text.set(Some((format!("Redo error: {e}"), true)))
                                    }
                                }
                            }
                        });
                    },
                ))
                // Visual Diff Drawer Toggle
                .child(ui_button(
                    "Review Diff",
                    ButtonVariant::Secondary,
                    ButtonSize::Sm,
                    move || {
                        let cur = diff_open.get();
                        diff_open.set(!cur);
                        state.with(|s| {
                            if let (Some(init), Some(cur_save)) = (&s.initial_save, &s.save_file)
                                && let Ok(d) = SaveDiff::compute(init, cur_save)
                            {
                                diff_count.set(d.entries.len());
                            }
                        });
                    },
                ))
                // Save File (The Single Primary Action)
                .child(ui_button(
                    "Save Changes",
                    ButtonVariant::Primary,
                    ButtonSize::Sm,
                    move || {
                        state.with(|s| {
                            s.save_current();
                            status_text.set(s.status_message.clone());
                        });
                    },
                )),
        )
}
