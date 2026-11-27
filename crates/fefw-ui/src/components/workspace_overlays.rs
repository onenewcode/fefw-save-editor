//! Root-owned preference, folder, confirmation and file-inspection surfaces.

use nsh_core::element::desktop::current_window;
use nsh_core::prelude::*;

use crate::state::{NavigationStore, PreferencesStore, WorkspaceStore};
use crate::ui::{
    ConfirmDialogProps, DialogVariant, DirectoryDialogProps, directory_dialog,
    render_settings_dialog, ui_alert_dialog, ui_sheet,
};

/// Mounts overlay controllers once so background operations survive their dismissal.
pub fn workspace_overlays() -> impl IntoElement {
    let editor_window = current_window();
    let workspace = WorkspaceStore::get();
    let preferences = PreferencesStore::get();
    let navigation = NavigationStore::get();
    let previously_open = stored(false);
    effect(move || {
        let open = preferences.settings_open.get()
            || workspace.folder_open.get()
            || navigation.details_open.get()
            || workspace.change_folder_open.get();
        let closed = previously_open.replace(open) && !open;
        if closed {
            workspace.restore_focus();
        }
    });
    view()
        .child(render_settings_dialog(
            preferences.settings_open,
            workspace.state,
            preferences.language,
            preferences.theme,
        ))
        .child(ui_alert_dialog(
            workspace.change_folder_open,
            move || {
                let (folder, drafts, pending) = workspace.state.with(|app| {
                    (
                        app.workspace()
                            .map(|workspace| workspace.root_path().display().to_string())
                            .unwrap_or_default(),
                        app.drafts.len(),
                        app.workspace()
                            .map(|workspace| workspace.compute_pending_changes().len())
                            .unwrap_or(0)
                            + app.drafts.len(),
                    )
                });
                ConfirmDialogProps::localized(
                    preferences.text("toolbar.change_folder_title"),
                    format!(
                        "{} {}",
                        preferences.text("toolbar.change_folder_desc"),
                        preferences
                            .text("toolbar.change_folder_scope")
                            .replace("{folder}", &folder)
                            .replace("{committed}", &pending.saturating_sub(drafts).to_string())
                            .replace("{drafts}", &drafts.to_string())
                    ),
                    DialogVariant::Warning,
                    preferences.text("toolbar.change_folder_confirm"),
                    |key| preferences.text(key),
                )
            },
            move || workspace.pick_folder(),
            move || workspace.restore_focus(),
        ))
        .child(ui_alert_dialog(
            workspace.quit_open,
            move || {
                ConfirmDialogProps::localized(
                    preferences.text("settings.close_confirm_title"),
                    preferences.text("settings.close_confirm_desc"),
                    DialogVariant::Warning,
                    preferences.text("settings.discard_close"),
                    |key| preferences.text(key),
                )
            },
            move || editor_window.close(),
            || {},
        ))
        .child(directory_dialog(
            workspace.folder_open,
            workspace.folder_path,
            workspace.folder_error,
            move || DirectoryDialogProps {
                title: preferences.text("directory_dialog.title"),
                description: preferences.text("directory_dialog.description"),
                path_label: preferences.text("directory_dialog.path_label"),
                placeholder: preferences.text("directory_dialog.placeholder"),
                confirm_text: preferences.text("directory_dialog.confirm"),
                cancel_text: preferences.text("action.cancel"),
            },
            move || workspace.confirm_folder(),
            move || {
                workspace.folder_open.set(false);
                workspace.folder_error.set(None);
            },
        ))
        .child(ui_sheet(
            navigation.details_open,
            move || preferences.text("files.details_title"),
            move || preferences.text("action.dismiss"),
            scroll().flex_1().min_h(px(0.0)).child(dynamic(move || {
                let _ = workspace.current_file.get();
                untracked(|| super::workspace_shell::file_details().into_element())
            })),
            move || workspace.restore_focus(),
        ))
}
