//! Domain feature screens, file registry, pending changes, and history panes.

use nsh_core::prelude::{SharedString, Signal, Stored, batch};

use crate::application::workspace::{FieldId, OpaqueRecordId};
use crate::state::{AppState, WorkspaceStatus, WorkspaceStore};
use crate::ui::{DraftCallback, NumberInputLabels};

pub mod convoy;
pub mod economy;
pub mod files;
pub mod flags;
pub mod history;
pub mod pending_changes;
pub mod supports;
pub mod units;

pub use economy::economy_pane;
pub use files::{file_content_details, file_content_pane, files_list_pane};
pub use flags::flags_pane;
pub use history::history_pane;
pub use pending_changes::pending_changes_pane;
pub use supports::supports_pane;
pub use units::units_pane;

pub(crate) fn number_input_labels(state: Stored<AppState>) -> NumberInputLabels {
    let preferences = crate::state::PreferencesStore::for_state(state);
    NumberInputLabels::new(
        move || preferences.text("number_input.value"),
        move || preferences.text("number_input.increase"),
        move || preferences.text("number_input.decrease"),
    )
}

/// Restores and reports raw numeric drafts under the file and session that mounted the input.
pub(crate) fn numeric_draft(
    state: Stored<AppState>,
    dirty: Signal<bool>,
    revision: Option<Signal<u64>>,
    key: Option<String>,
    record: Option<OpaqueRecordId>,
    field: FieldId,
    invalid_key: &'static str,
) -> (Option<SharedString>, DraftCallback) {
    let owner = state.with(|app| Some((app.workspace()?.session_id(), app.current_file_id?)));
    let initial = key.as_deref().and_then(|key| {
        state.with(|app| {
            app.drafts
                .get(key)
                .map(|draft| draft.raw_text().to_owned().into())
        })
    });
    let on_draft: DraftCallback = Box::new(move |text, invalid| {
        let Some((key, (session_id, file_id))) = key.as_deref().zip(owner) else {
            return;
        };
        let next = state.with(|app| {
            if app.workspace().is_none_or(|session| {
                session.session_id() != session_id || session.document(file_id).is_none()
            }) {
                return None;
            }
            let before = app.drafts.revision();
            if let Some(text) = text {
                app.drafts
                    .set_text(key, file_id, record, field.clone(), text.to_owned(), false);
                let message = invalid.then(|| app.t(invalid_key));
                if let Some(draft) = app.drafts.get_mut(key) {
                    draft.set_validation_error(message);
                }
            } else {
                app.drafts.remove(key);
            }
            if before == app.drafts.revision() {
                return None;
            }
            Some(app.is_dirty())
        });
        if let Some(next) = next {
            batch(|| {
                dirty.set(next);
                WorkspaceStore::get()
                    .snapshot
                    .set(state.with(|app| WorkspaceStatus::capture(app)));
                if let Some(revision) = revision {
                    revision.update(|value| *value = value.wrapping_add(1));
                }
            });
        }
    });
    (initial, on_draft)
}
