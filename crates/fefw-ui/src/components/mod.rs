//! Reusable UI layout and action components.

pub mod file_details;
pub mod folder_picker;
pub(crate) mod save_action;
pub mod welcome;
pub mod workbench;
pub mod workspace_overlays;
pub mod workspace_shell;

pub use file_details::{
    FileDetailsLabels, FileDetailsSnapshot, capability_state, file_details_pane, snapshot_for,
};
pub use folder_picker::pick_game_folder;
pub use welcome::render_welcome_screen;
