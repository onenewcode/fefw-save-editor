//! Top Application Toolbar with Open, Save, Detect, Undo, Redo, and Diff buttons.

use fefw_core::app::diff::SaveDiff;
use nsh_core::prelude::*;

use crate::state::AppState;
use crate::theme::colors;

pub fn render_toolbar(
    state: Stored<AppState>,
    status_text: Signal<Option<(String, bool)>>,
    diff_open: Signal<bool>,
    diff_count: Signal<usize>,
) -> impl IntoElement {
    view()
        .flex_row()
        .w_full()
        .px(px(16.0))
        .py(px(12.0))
        .bg(colors::BG_HEADER)
        .gap(px(12.0))
        .child(
            text("🧵 FEFW Save Editor")
                .font_weight(FontWeight::BOLD)
                .text_lg()
                .text_color(colors::ACCENT_GOLD),
        )
        .child(
            text("Fire Emblem: Fortune's Weave Save Studio")
                .text_sm()
                .text_color(colors::TEXT_SECONDARY),
        )
        // Action Buttons Group
        .child(
            view()
                .flex_row()
                .gap(px(8.0))
                .child(
                    view()
                        .px(px(10.0))
                        .py(px(4.0))
                        .bg(colors::ACCENT_BLUE)
                        .rounded_md()
                        .child(text("📂 Open Save").text_sm().font_weight(FontWeight::BOLD))
                        .on_press(move |_: &()| {
                            if let Some(path) = rfd::FileDialog::new()
                                .add_filter("FEFW Save Files", &["sav", "bin", "dat", "*"])
                                .pick_file()
                            {
                                state.with(|s| {
                                    s.load_file(path);
                                    status_text.set(s.status_message.clone());
                                });
                            }
                        }),
                )
                .child(
                    view()
                        .px(px(10.0))
                        .py(px(4.0))
                        .bg(colors::ACCENT_GREEN)
                        .rounded_md()
                        .child(text("💾 Save").text_sm().font_weight(FontWeight::BOLD))
                        .on_press(move |_: &()| {
                            state.with(|s| {
                                s.save_current();
                                status_text.set(s.status_message.clone());
                            });
                        }),
                )
                .child(
                    view()
                        .px(px(10.0))
                        .py(px(4.0))
                        .bg(colors::ACCENT_INDIGO)
                        .rounded_md()
                        .child(text("🎮 Detect Emulator").text_sm())
                        .on_press(move |_: &()| {
                            state.with(|s| {
                                s.detect_emulators();
                                status_text.set(s.status_message.clone());
                            });
                        }),
                )
                .child(
                    view()
                        .px(px(10.0))
                        .py(px(4.0))
                        .bg(colors::BG_BTN_DEFAULT)
                        .rounded_md()
                        .child(text("↩ Undo").text_sm())
                        .on_press(move |_: &()| {
                            state.with(|s| {
                                if let Some(save) = &mut s.save_file {
                                    match s.undo_redo.undo(save) {
                                        Ok(Some(desc)) => {
                                            status_text.set(Some((format!("Undo: {desc}"), false)))
                                        }
                                        Ok(None) => status_text
                                            .set(Some(("Nothing to undo.".to_string(), false))),
                                        Err(e) => status_text
                                            .set(Some((format!("Undo error: {e}"), true))),
                                    }
                                }
                            });
                        }),
                )
                .child(
                    view()
                        .px(px(10.0))
                        .py(px(4.0))
                        .bg(colors::BG_BTN_DEFAULT)
                        .rounded_md()
                        .child(text("↪ Redo").text_sm())
                        .on_press(move |_: &()| {
                            state.with(|s| {
                                if let Some(save) = &mut s.save_file {
                                    match s.undo_redo.redo(save) {
                                        Ok(Some(desc)) => {
                                            status_text.set(Some((format!("Redo: {desc}"), false)))
                                        }
                                        Ok(None) => status_text
                                            .set(Some(("Nothing to redo.".to_string(), false))),
                                        Err(e) => status_text
                                            .set(Some((format!("Redo error: {e}"), true))),
                                    }
                                }
                            });
                        }),
                )
                .child(
                    view()
                        .px(px(10.0))
                        .py(px(4.0))
                        .bg(colors::ACCENT_PURPLE)
                        .rounded_md()
                        .child(
                            text("🔍 Visual Diff")
                                .text_sm()
                                .font_weight(FontWeight::BOLD),
                        )
                        .on_press(move |_: &()| {
                            let cur = diff_open.get();
                            diff_open.set(!cur);
                            state.with(|s| {
                                if let (Some(init), Some(cur_save)) =
                                    (&s.initial_save, &s.save_file)
                                    && let Ok(d) = SaveDiff::compute(init, cur_save)
                                {
                                    diff_count.set(d.entries.len());
                                }
                            });
                        }),
                ),
        )
}
