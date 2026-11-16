//! FEFW Save Editor: Root Application Layout & UI Coordinator.
//!
//! Follows NSH Design Guides & Impeccable Design Standards:
//! - Primary Action Toolbar at Top
//! - Responsive Main Workspace: Sidebar + Scrollable Domain Pane + Sliding Diff Drawer
//! - Proper Bottom Status Strip anchored to window bottom

use std::path::PathBuf;

use nsh_core::keymap::When;
use nsh_core::prelude::*;

use crate::components::{
    ToolbarProps, WorkspaceShellProps, render_status_bar, render_toolbar, render_welcome_screen,
    render_workspace_shell,
};
use crate::state::{ActiveView, AppState, Tab};
use crate::theme::colors;
use crate::ui::{
    ConfirmDialogProps, DialogVariant, DirectoryDialogProps, begin_numeric_cancel_generation,
    cancel_focused_numeric_draft, confirm_dialog, directory_dialog, end_numeric_cancel_generation,
    render_settings_dialog,
};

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
    let pending_change_count = signal(0usize);
    let state = stored({
        let mut s = AppState::new();
        s.pending_change_count = Some(pending_change_count);
        s.load_last_session();
        s
    });
    state.with(|s| s.refresh_pending_change_count());
    let initial_has_save = state.with(|s| s.session.is_some());
    let initial_dirty = state.with(|s| s.is_dirty());
    let initial_status = state.with(|s| s.status_message.clone());
    let has_save = signal(initial_has_save);
    let is_dirty = signal(initial_dirty);
    let active_view = signal(ActiveView::Editor(Tab::Units));
    let active_tab = signal(Tab::Units);
    let status_text = signal(initial_status);
    let selected_unit = signal(0usize);
    let lang_signal = signal(state.with(|s| s.current_language.clone()));
    let theme_signal = signal(state.with(|s| s.theme_mode));
    let settings_open = signal(false);
    let close_confirm_open = signal(false);
    let folder_dialog_open = signal(false);
    let folder_dialog_path = signal(state.with(|s| {
        s.config
            .last_game_folder
            .as_ref()
            .map(|path| path.display().to_string())
            .unwrap_or_default()
    }));
    let folder_dialog_error = signal(None::<String>);
    let file_revision = signal(0u64);
    let drafts_revision = signal(0u64);
    let open_folder_after_close = signal(false);
    effect(move || set_color_scheme(theme_signal.get().into()));
    // One app-level Escape hook cancels the focused numeric field's draft; each field registers
    // itself with `ui::number_input` while focused, so no per-field global key hooks accumulate.
    // The generation stops a new app instance from invoking a closure left by an older one.
    let numeric_cancel_generation = begin_numeric_cancel_generation();
    cleanup(move || end_numeric_cancel_generation(numeric_cancel_generation));
    on_key_with(
        "escape",
        KeyOptions {
            when: When::Always,
            pass_through: false,
            ..KeyOptions::default()
        },
        move |_| cancel_focused_numeric_draft(numeric_cancel_generation),
    );
    effect(move || {
        let _ = file_revision.get();
        state.with(|s| s.refresh_pending_change_count());
    });
    effect(move || {
        let _ = drafts_revision.get();
        state.with(|s| s.refresh_pending_change_count());
    });
    effect(move || {
        let _ = is_dirty.get();
        state.with(|s| s.refresh_pending_change_count());
    });
    let confirm_folder = move || {
        let raw_path = folder_dialog_path.get();
        let folder = PathBuf::from(raw_path.trim());
        if raw_path.trim().is_empty() || !folder.is_dir() {
            folder_dialog_error.set(Some(state.with(|s| s.t("directory_dialog.invalid_path"))));
            return;
        }

        let (loaded, status, dirty) = state.with(|s| {
            s.load_folder(folder);
            (s.session.is_some(), s.status_message.clone(), s.is_dirty())
        });
        status_text.set(status.clone());
        if !loaded {
            folder_dialog_error.set(status.map(|(message, _)| message));
            return;
        }
        folder_dialog_error.set(None);
        folder_dialog_open.set(false);
        has_save.set(true);
        is_dirty.set(dirty);
        active_tab.set(Tab::Units);
        active_view.set(ActiveView::Editor(Tab::Units));
        file_revision.update(|value| *value = value.wrapping_add(1));
    };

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
                active_view,
                active_tab,
                settings_open,
                close_confirm_open,
                folder_dialog_open,
                folder_dialog_path,
                folder_dialog_error,
                lang_signal,
                file_revision,
                drafts_revision,
                pending_change_count,
                open_folder_after_close,
            },
        ))
        // 2. Main Workspace: Welcome Screen when no save, Full Workbench when save loaded
        .child(when(
            move || !has_save.get(),
            move || {
                render_welcome_screen(
                    state,
                    lang_signal,
                    folder_dialog_open,
                    folder_dialog_path,
                    folder_dialog_error,
                )
            },
        ))
        .child(when(
            move || has_save.get(),
            move || {
                render_workspace_shell(
                    state,
                    status_text,
                    WorkspaceShellProps {
                        active_view,
                        active_tab,
                        is_dirty,
                        selected_unit,
                        lang_signal,
                        file_revision,
                        drafts_revision,
                    },
                )
            },
        ))
        // 3. Bottom Status Strip (proper desktop status bar)
        .child(render_status_bar(
            status_text,
            has_save,
            lang_signal,
            file_revision,
            state,
        ))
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
                    badge_text: state.with(|s| s.t("dialog.warning")),
                    confirm_text: state.with(|s| s.t("settings.discard_close")),
                    cancel_text: state.with(|s| s.t("action.cancel")),
                }
            },
            move || {
                let status = state.with(|s| {
                    s.close_file();
                    s.status_message.clone()
                });
                status_text.set(status);
                has_save.set(false);
                is_dirty.set(false);
                if open_folder_after_close.get() {
                    open_folder_after_close.set(false);
                    folder_dialog_path.set(state.with(|s| {
                        s.config
                            .last_game_folder
                            .as_ref()
                            .map(|path| path.display().to_string())
                            .unwrap_or_default()
                    }));
                    folder_dialog_error.set(None);
                    folder_dialog_open.set(true);
                }
            },
            move || {
                open_folder_after_close.set(false);
            },
        ))
        .child(directory_dialog(
            folder_dialog_open,
            folder_dialog_path,
            folder_dialog_error,
            move || {
                let _ = lang_signal.get();
                DirectoryDialogProps {
                    title: state.with(|s| s.t("directory_dialog.title")),
                    description: state.with(|s| s.t("directory_dialog.description")),
                    path_label: state.with(|s| s.t("directory_dialog.path_label")),
                    placeholder: state.with(|s| s.t("directory_dialog.placeholder")),
                    confirm_text: state.with(|s| s.t("directory_dialog.confirm")),
                    cancel_text: state.with(|s| s.t("action.cancel")),
                }
            },
            confirm_folder,
            move || {
                folder_dialog_open.set(false);
                folder_dialog_error.set(None);
            },
        ))
}
