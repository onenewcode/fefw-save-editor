//! Top application toolbar with clean branding, file operations, and settings access.
//!
//! Follows ergonomic design standards:
//! - Visual clarity: Brand -> Active File -> Primary File Operations -> Settings
//! - Pointer-driven controls: Direct file save/close flows and undo/redo actions
//! - Natural states: Clear dirty indication
//! - Reactive internationalization updating instantly on language change
//! - Static SVG vector gear icon

use nsh_base::button;
use nsh_core::prelude::*;

use crate::state::{ActiveView, AppState, Tab};
use crate::theme::colors;
use crate::ui::{BadgeVariant, ButtonSize, ButtonVariant, icon_gear, ui_badge, ui_button};

/// Configuration and reactive signals for the top application toolbar.
#[derive(Clone, Copy)]
pub struct ToolbarProps {
    pub has_save: Signal<bool>,
    pub is_dirty: Signal<bool>,
    pub active_view: Signal<ActiveView>,
    pub settings_open: Signal<bool>,
    pub close_confirm_open: Signal<bool>,
    pub lang_signal: Signal<String>,
    pub file_revision: Signal<u64>,
}

pub fn render_toolbar(
    state: Stored<AppState>,
    status_text: Signal<Option<(String, bool)>>,
    props: ToolbarProps,
) -> impl IntoElement {
    let ToolbarProps {
        has_save,
        is_dirty,
        active_view,
        settings_open,
        close_confirm_open,
        lang_signal,
        file_revision,
    } = props;

    view()
        .flex_row()
        .items_center()
        .justify_between()
        .px(px(16.0))
        .py(px(10.0))
        .bg(colors::BG_HEADER)
        .border_b(px(1.0))
        .border_color(colors::BORDER_DEFAULT)
        // Left Branding & File Identity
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
                .child(ui_badge("STUDIO", BadgeVariant::Accent))
                // Active file indicator & slot navigator
                .child(when(
                    move || has_save.get(),
                    move || {
                        view()
                            .flex_row()
                            .items_center()
                            .gap(px(8.0))
                            .child(
                                text(move || {
                                    state.with(|s| {
                                        if let Some(folder) = &s.game_folder {
                                            let folder_name = folder
                                                .file_name()
                                                .and_then(|n| n.to_str())
                                                .unwrap_or("folder");
                                            let slot = s.active_slot_name();
                                            let count = s.available_slots.len();
                                            if count > 1 {
                                                format!(
                                                    "· 📁 {folder_name} / {slot} ({}/{count})",
                                                    s.active_slot_idx + 1
                                                )
                                            } else {
                                                format!("· 📁 {folder_name} / {slot}")
                                            }
                                        } else {
                                            s.current_file_name()
                                                .map(|name| format!("· {name}"))
                                                .unwrap_or_default()
                                        }
                                    })
                                })
                                .text_sm()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(colors::TEXT_SECONDARY),
                            )
                            // Slot switcher buttons when folder has multiple slots
                            .child(when(
                                move || state.with(|s| s.available_slots.len() > 1),
                                move || {
                                    view()
                                        .flex_row()
                                        .items_center()
                                        .gap(px(4.0))
                                        .child(ui_button(
                                            "◀",
                                            ButtonVariant::Ghost,
                                            ButtonSize::Sm,
                                            move || {
                                                state.with(|s| {
                                                    if s.prev_slot() {
                                                        status_text.set(s.status_message.clone());
                                                        is_dirty.set(s.is_dirty());
                                                        file_revision
                                                            .update(|v| *v = v.wrapping_add(1));
                                                    }
                                                });
                                            },
                                        ))
                                        .child(ui_button(
                                            "▶",
                                            ButtonVariant::Ghost,
                                            ButtonSize::Sm,
                                            move || {
                                                state.with(|s| {
                                                    if s.next_slot() {
                                                        status_text.set(s.status_message.clone());
                                                        is_dirty.set(s.is_dirty());
                                                        file_revision
                                                            .update(|v| *v = v.wrapping_add(1));
                                                    }
                                                });
                                            },
                                        ))
                                },
                            ))
                            .child(when(
                                move || is_dirty.get(),
                                move || ui_badge("UNSAVED", BadgeVariant::Warning),
                            ))
                    },
                ))
                // Subtitle when no save is open
                .child(when(
                    move || !has_save.get(),
                    move || {
                        text(move || {
                            let _ = lang_signal.get();
                            state.with(|s| s.t("app.subtitle"))
                        })
                        .text_xs()
                        .text_color(colors::TEXT_MUTED)
                    },
                )),
        )
        // Right Action Cluster (Streamlined & Ergonomic)
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(8.0))
                // 1. Open Folder (Single directory workspace loader)
                .child(ui_button(
                    move || {
                        let _ = lang_signal.get();
                        state.with(|s| s.t("action.open_folder"))
                    },
                    ButtonVariant::Secondary,
                    ButtonSize::Sm,
                    move || {
                        if is_dirty.get() {
                            close_confirm_open.set(true);
                            return;
                        }
                        let last_dir = state.with(|s| s.config.last_game_folder.clone());
                        let mut dialog = rfd::FileDialog::new();
                        if let Some(dir) = last_dir {
                            dialog = dialog.set_directory(dir);
                        }
                        if let Some(folder) = dialog.pick_folder() {
                            state.with(|s| {
                                s.load_path(folder);
                                status_text.set(s.status_message.clone());
                                let loaded = s.session.is_some();
                                has_save.set(loaded);
                                is_dirty.set(s.is_dirty());
                                file_revision.update(|v| *v = v.wrapping_add(1));
                            });
                            active_view.set(ActiveView::Editor(Tab::Units));
                        }
                    },
                ))
                // 2. Navigation Actions when workspace session is active
                .child(when(
                    move || has_save.get(),
                    move || {
                        view()
                            .flex_row()
                            .items_center()
                            .gap(px(6.0))
                            // Studio / Editor View
                            .child(ui_button(
                                "Studio",
                                ButtonVariant::Ghost,
                                ButtonSize::Sm,
                                move || {
                                    active_view.set(ActiveView::Editor(Tab::Units));
                                },
                            ))
                            // Files Registry View
                            .child(ui_button(
                                "Files",
                                ButtonVariant::Ghost,
                                ButtonSize::Sm,
                                move || {
                                    active_view.set(ActiveView::Files);
                                },
                            ))
                            // Pending Changes View (with badge)
                            .child(ui_button(
                                move || {
                                    let count = state.with(|s| {
                                        let diff_count = s
                                            .session
                                            .as_ref()
                                            .map(|sess| sess.compute_pending_changes().len())
                                            .unwrap_or(0);
                                        diff_count + s.drafts.drafts.len()
                                    });
                                    if count > 0 {
                                        format!("Changes ({count})")
                                    } else {
                                        "Changes".to_string()
                                    }
                                },
                                ButtonVariant::Ghost,
                                ButtonSize::Sm,
                                move || {
                                    active_view.set(ActiveView::PendingChanges);
                                },
                            ))
                            // History View
                            .child(ui_button(
                                "History",
                                ButtonVariant::Ghost,
                                ButtonSize::Sm,
                                move || {
                                    active_view.set(ActiveView::History);
                                },
                            ))
                            // Recovery View
                            .child(ui_button(
                                "Recovery",
                                ButtonVariant::Ghost,
                                ButtonSize::Sm,
                                move || {
                                    active_view.set(ActiveView::Recovery);
                                },
                            ))
                            // Save All (Primary Action)
                            .child(ui_button(
                                move || {
                                    let _ = lang_signal.get();
                                    state.with(|s| {
                                        let label = s.t("action.save");
                                        if is_dirty.get() {
                                            format!("{label} ●")
                                        } else {
                                            label
                                        }
                                    })
                                },
                                ButtonVariant::Primary,
                                ButtonSize::Sm,
                                move || {
                                    state.with(|s| {
                                        s.save_all();
                                        status_text.set(s.status_message.clone());
                                        is_dirty.set(s.is_dirty());
                                    });
                                },
                            ))
                            // Close Workspace
                            .child(ui_button(
                                move || {
                                    let _ = lang_signal.get();
                                    state.with(|s| s.t("action.close"))
                                },
                                ButtonVariant::Secondary,
                                ButtonSize::Sm,
                                move || {
                                    if is_dirty.get() {
                                        close_confirm_open.set(true);
                                    } else {
                                        state.with(|s| {
                                            s.close_file();
                                            status_text.set(s.status_message.clone());
                                        });
                                        has_save.set(false);
                                        is_dirty.set(false);
                                    }
                                },
                            ))
                    },
                ))
                // Divider
                .child(view().w(px(1.0)).h(px(16.0)).bg(colors::BORDER_DEFAULT))
                // 3. Settings Gear Button (Clean vector SVG icon)
                .child(
                    button()
                        .flex_row()
                        .items_center()
                        .justify_center()
                        .w(px(32.0))
                        .h(px(32.0))
                        .rounded_md()
                        .border(px(1.0))
                        .border_color(colors::BORDER_DEFAULT)
                        .bg(colors::BG_CARD_SUBTLE)
                        .active(|s| s.bg(colors::BG_BTN_PRIMARY_ACTIVE))
                        .on_press(move |_: &()| {
                            settings_open.set(true);
                        })
                        .child(icon_gear(16.0)),
                ),
        )
}
