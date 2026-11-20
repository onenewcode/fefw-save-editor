//! The workspace's folder chooser.
//!
//! The primary path is the system's own directory picker, so choosing a game folder is the
//! same Finder / File Explorer / file chooser interaction as anywhere else. Only a platform
//! without file dialogs (a headless test, a Linux session without a file chooser portal)
//! falls back to the accessible in-app path entry.

use std::path::PathBuf;

use nsh_core::file_dialog::OpenDialog;
use nsh_core::prelude::*;

use crate::state::AppState;

/// Shows the system's folder picker at the last opened folder and hands the chosen folder to
/// `on_picked`.
///
/// The request runs under `owner` (the app root): the control that opened the picker may
/// unmount as the dialog appears, as the close confirmation does, and the dialog must outlive
/// it. Cancelling changes nothing. When the platform cannot show a picker, the in-app path
/// entry opens instead, prefilled with the last folder, so the workflow stays reachable; its
/// confirmation and errors keep using the same signals.
pub fn pick_game_folder(
    owner: Owner,
    state: Stored<AppState>,
    folder_dialog_open: Signal<bool>,
    folder_dialog_path: Signal<String>,
    folder_dialog_error: Signal<Option<String>>,
    on_picked: impl Fn(PathBuf) + 'static,
) {
    // A remembered folder that no longer exists would start the dialog nowhere useful and
    // would prefill the path entry with a dead path.
    let remembered = state
        .with(|s| s.config.last_game_folder.clone())
        .filter(|folder| folder.is_dir());
    let mut dialog = OpenDialog::folders()
        .multiple(false)
        .title(state.with(|s| s.t("directory_dialog.title")))
        .button_label(state.with(|s| s.t("directory_dialog.confirm")));
    if let Some(folder) = remembered.clone() {
        dialog = dialog.directory(folder);
    }

    owner.run(|| {
        spawn(async move {
            match pick_paths(dialog).await {
                Ok(Some(paths)) => {
                    if let Some(folder) = paths.into_iter().next() {
                        on_picked(folder);
                    }
                }
                // The user cancelled: the workspace stays as it was.
                Ok(None) => {}
                // No system dialog here: keep the typed path available.
                Err(error) => {
                    tracing::debug!(
                        %error,
                        "folder picker unavailable; using the in-app path entry"
                    );
                    folder_dialog_path.set(
                        remembered
                            .as_ref()
                            .map(|folder| folder.display().to_string())
                            .unwrap_or_default(),
                    );
                    folder_dialog_error.set(None);
                    folder_dialog_open.set(true);
                }
            }
        });
    });
}
