//! Domain feature screens, file registry, pending changes, and history panes.

use nsh_core::prelude::Stored;

use crate::state::AppState;
use crate::ui::NumberInputLabels;

pub mod convoy;
pub mod economy;
pub mod files;
pub mod flags;
pub mod history;
pub mod pending_changes;
pub mod recovery;
pub mod supports;
pub mod units;

pub use convoy::convoy_pane;
pub use economy::economy_pane;
pub use files::{file_content_pane, files_list_pane};
pub use flags::flags_pane;
pub use history::history_pane;
pub use pending_changes::pending_changes_pane;
pub use recovery::recovery_pane;
pub use supports::supports_pane;
pub use units::units_pane;

pub(crate) fn number_input_labels(state: Stored<AppState>) -> NumberInputLabels {
    state.with(|state| {
        NumberInputLabels::new(
            state.t("number_input.value"),
            state.t("number_input.increase"),
            state.t("number_input.decrease"),
        )
    })
}
