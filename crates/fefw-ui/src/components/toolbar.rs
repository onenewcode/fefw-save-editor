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
    has_save: Signal<bool>,
    is_dirty: Signal<bool>,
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
                    text(move || {
                        if is_dirty.get() {
                            "* FEFW Save Editor"
                        } else {
                            "FEFW Save Editor"
                        }
                    })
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
                                let loaded = s.save_file.is_some();
                                has_save.set(loaded);
                                is_dirty.set(false);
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
                            let loaded = s.save_file.is_some();
                            has_save.set(loaded);
                            is_dirty.set(false);
                        });
                    },
                ))
                // Undo / Redo
                .child(ui_button(
                    "Undo",
                    ButtonVariant::Secondary,
                    ButtonSize::Sm,
                    move || {
                        if !has_save.get() {
                            status_text.set(Some(("No save file open.".to_string(), true)));
                            return;
                        }
                        state.with(|s| {
                            let _ = s.undo();
                            status_text.set(s.status_message.clone());
                            is_dirty.set(s.is_dirty());
                        });
                    },
                ))
                .child(ui_button(
                    "Redo",
                    ButtonVariant::Secondary,
                    ButtonSize::Sm,
                    move || {
                        if !has_save.get() {
                            status_text.set(Some(("No save file open.".to_string(), true)));
                            return;
                        }
                        state.with(|s| {
                            let _ = s.redo();
                            status_text.set(s.status_message.clone());
                            is_dirty.set(s.is_dirty());
                        });
                    },
                ))
                // Visual Diff Drawer Toggle
                .child(ui_button(
                    "Review Diff",
                    ButtonVariant::Secondary,
                    ButtonSize::Sm,
                    move || {
                        if !has_save.get() {
                            status_text.set(Some(("No save file open.".to_string(), true)));
                            return;
                        }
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
                    move || {
                        if is_dirty.get() {
                            "Save Changes *"
                        } else {
                            "Save Changes"
                        }
                    },
                    ButtonVariant::Primary,
                    ButtonSize::Sm,
                    move || {
                        if !has_save.get() {
                            status_text.set(Some(("No save file open.".to_string(), true)));
                            return;
                        }
                        state.with(|s| {
                            s.save_current();
                            status_text.set(s.status_message.clone());
                            is_dirty.set(s.is_dirty());
                        });
                    },
                )),
        )
}
