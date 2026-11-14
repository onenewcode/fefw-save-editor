//! FEFW Save Editor: Root Application Layout & UI Coordinator.
//!
//! Follows NSH Design Guides & Impeccable Design Standards:
//! - Primary Action Toolbar at Top
//! - Responsive Main Workspace: Sidebar + Scrollable Domain Pane + Sliding Diff Drawer
//! - Proper Bottom Status Strip anchored to window bottom

use nsh_core::prelude::*;

use crate::components::{
    ToolbarProps, render_sidebar, render_status_bar, render_toolbar, render_welcome_screen,
};
use crate::state::{AppState, Tab};
use crate::theme::{ThemeMode, colors};
use crate::ui::{ConfirmDialogProps, DialogVariant, confirm_dialog, render_settings_dialog};
use crate::views::{convoy_pane, economy_pane, flags_pane, supports_pane, units_pane};

#[derive(Debug, Clone, PartialEq, Props)]
pub struct FefwSaveEditorAppProps {}

#[derive(Debug, Clone, PartialEq, Event)]
#[allow(dead_code)]
pub enum FefwSaveEditorAppEvent {
    Noop,
}

#[component]
pub fn FefwSaveEditorApp(
    _props: FefwSaveEditorAppProps,
    _cx: Scope<FefwSaveEditorAppEvent>,
) -> impl IntoElement {
    let state = stored({
        let mut s = AppState::new();
        s.load_last_session();
        s
    });
    let initial_has_save = state.with(|s| s.save_file.is_some());
    let initial_dirty = state.with(|s| s.is_dirty());
    let initial_status = state.with(|s| s.status_message.clone());
    let has_save = signal(initial_has_save);
    let is_dirty = signal(initial_dirty);
    let active_tab = signal(Tab::Units);
    let status_text = signal(initial_status);
    let selected_unit = signal(0usize);
    let lang_signal = signal(state.with(|s| s.current_language.clone()));
    let theme_signal = signal(ThemeMode::System);
    let settings_open = signal(false);
    let close_confirm_open = signal(false);

    // Global Ergonomic Keyboard Shortcuts
    // ⌘1..⌘5: Quick tab navigation
    on_key("mod+1", move |_| {
        if has_save.get() {
            active_tab.set(Tab::Units);
        }
    });
    on_key("mod+2", move |_| {
        if has_save.get() {
            active_tab.set(Tab::Convoy);
        }
    });
    on_key("mod+3", move |_| {
        if has_save.get() {
            active_tab.set(Tab::Economy);
        }
    });
    on_key("mod+4", move |_| {
        if has_save.get() {
            active_tab.set(Tab::Supports);
        }
    });
    on_key("mod+5", move |_| {
        if has_save.get() {
            active_tab.set(Tab::Flags);
        }
    });
    // ⌘O: Open file
    on_key("mod+o", move |_| {
        let last_dir = state.with(|s| s.config.last_game_folder.clone());
        let mut dialog =
            rfd::FileDialog::new().add_filter("FEFW Save Files", &["sav", "bin", "dat", "*"]);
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
    });
    // ⌘⇧O: Open folder
    on_key("mod+shift+o", move |_| {
        let last_dir = state.with(|s| s.config.last_game_folder.clone());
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
    });
    // ⌘[: Previous slot in folder
    on_key("mod+[", move |_| {
        if has_save.get() {
            state.with(|s| {
                if s.prev_slot() {
                    status_text.set(s.status_message.clone());
                    is_dirty.set(false);
                }
            });
        }
    });
    // ⌘]: Next slot in folder
    on_key("mod+]", move |_| {
        if has_save.get() {
            state.with(|s| {
                if s.next_slot() {
                    status_text.set(s.status_message.clone());
                    is_dirty.set(false);
                }
            });
        }
    });
    // ⌘S: Save current file
    on_key("mod+s", move |_| {
        if has_save.get() && is_dirty.get() {
            state.with(|s| {
                s.save_current();
                status_text.set(s.status_message.clone());
                is_dirty.set(s.is_dirty());
            });
        }
    });
    // ⌘⇧S: Save As...
    on_key("mod+shift+s", move |_| {
        if has_save.get()
            && let Some(target_path) = rfd::FileDialog::new()
                .add_filter("FEFW Save Files", &["sav", "bin", "dat", "*"])
                .set_file_name("slot_backup.sav")
                .save_file()
        {
            state.with(|s| {
                s.save_as_file(target_path);
                status_text.set(s.status_message.clone());
                is_dirty.set(s.is_dirty());
            });
        }
    });
    // ⌘W: Close file
    on_key("mod+w", move |_| {
        if has_save.get() {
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
        }
    });
    // ⌘,: Settings Dialog
    on_key("mod+,", move |_| {
        settings_open.set(true);
    });
    // ⌘Z: Undo
    on_key("mod+z", move |_| {
        if has_save.get() {
            state.with(|s| {
                let _ = s.undo();
                status_text.set(s.status_message.clone());
                is_dirty.set(s.is_dirty());
            });
        }
    });
    // ⌘⇧Z: Redo
    on_key("mod+shift+z", move |_| {
        if has_save.get() {
            state.with(|s| {
                let _ = s.redo();
                status_text.set(s.status_message.clone());
                is_dirty.set(s.is_dirty());
            });
        }
    });

    view()
        .flex_col()
        .w_full()
        .h_full()
        .bg(colors::BG_APP)
        .text_color(colors::TEXT_PRIMARY)
        // 1. Top Action Toolbar
        .child(render_toolbar(
            state,
            status_text,
            ToolbarProps {
                has_save,
                is_dirty,
                settings_open,
                close_confirm_open,
                lang_signal,
            },
        ))
        // 2. Main Workspace: Welcome Screen when no save, Full Workbench when save loaded
        .child(when(
            move || !has_save.get(),
            move || render_welcome_screen(state, status_text, has_save, is_dirty, lang_signal),
        ))
        .child(when(
            move || has_save.get(),
            move || {
                view()
                    .flex_1()
                    .flex_row()
                    .w_full()
                    .h_full()
                    // Left Navigation Sidebar
                    .child(render_sidebar(active_tab, state, lang_signal))
                    // Center Domain Content Area with Scroll
                    .child(
                        scroll()
                            .flex_1()
                            .p(px(20.0))
                            .gap(px(16.0))
                            .bg(colors::BG_APP)
                            // Dynamic Tab Header Title
                            .child(
                                view()
                                    .flex_col()
                                    .gap(px(4.0))
                                    .child(
                                        text(move || {
                                            let _ = lang_signal.get();
                                            let key = match active_tab.get() {
                                                Tab::Units => "tab_headers.units_title",
                                                Tab::Convoy => "tab_headers.convoy_title",
                                                Tab::Economy => "tab_headers.economy_title",
                                                Tab::Supports => "tab_headers.supports_title",
                                                Tab::Flags => "tab_headers.flags_title",
                                            };
                                            state.with(|s| s.t(key))
                                        })
                                        .text_xl()
                                        .font_weight(FontWeight::BOLD)
                                        .text_color(colors::TEXT_HEADING),
                                    )
                                    .child(
                                        text(move || {
                                            let _ = lang_signal.get();
                                            let key = match active_tab.get() {
                                                Tab::Units => "tab_headers.units_desc",
                                                Tab::Convoy => "tab_headers.convoy_desc",
                                                Tab::Economy => "tab_headers.economy_desc",
                                                Tab::Supports => "tab_headers.supports_desc",
                                                Tab::Flags => "tab_headers.flags_desc",
                                            };
                                            state.with(|s| s.t(key))
                                        })
                                        .text_xs()
                                        .text_color(colors::TEXT_MUTED),
                                    ),
                            )
                            // Dynamic Tab Panes via NSH when(...)
                            .child(when(
                                move || active_tab.get() == Tab::Units,
                                move || units_pane(state, status_text, selected_unit),
                            ))
                            .child(when(
                                move || active_tab.get() == Tab::Convoy,
                                move || convoy_pane(state, status_text),
                            ))
                            .child(when(
                                move || active_tab.get() == Tab::Economy,
                                move || economy_pane(state, status_text),
                            ))
                            .child(when(
                                move || active_tab.get() == Tab::Supports,
                                move || supports_pane(state, status_text),
                            ))
                            .child(when(
                                move || active_tab.get() == Tab::Flags,
                                move || flags_pane(state, status_text),
                            )),
                    )
            },
        ))
        // 3. Bottom Status Strip (proper desktop status bar)
        .child(render_status_bar(status_text, state))
        // 4. Modals & Overlays
        .child(render_settings_dialog(
            settings_open,
            state,
            status_text,
            lang_signal,
            theme_signal,
        ))
        .child(confirm_dialog(
            close_confirm_open,
            move || {
                let _ = lang_signal.get();
                ConfirmDialogProps {
                    title: state.with(|s| s.t("settings.close_confirm_title")),
                    message: state.with(|s| s.t("settings.close_confirm_desc")),
                    variant: DialogVariant::Warning,
                    confirm_text: state.with(|s| s.t("settings.discard_close")),
                    cancel_text: state.with(|s| s.t("action.cancel")),
                }
            },
            move || {
                state.with(|s| {
                    s.close_file();
                    status_text.set(s.status_message.clone());
                });
                has_save.set(false);
                is_dirty.set(false);
            },
            move || {},
        ))
}
