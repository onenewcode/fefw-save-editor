//! Reusable UI layout and action components.

pub mod editor_menu;
pub mod file_details;
pub mod folder_picker;
mod save_action;
pub mod status_bar;
pub mod toolbar;
pub mod welcome;
pub mod workspace_shell;

pub use editor_menu::{EditorMenuAction, EditorMenuLabels, EditorMenuModel, editor_menu};
pub use file_details::{
    FileDetailsLabels, FileDetailsSnapshot, capability_state, file_details_pane, snapshot_for,
};
pub use folder_picker::pick_game_folder;
pub use status_bar::render_status_bar;
pub use toolbar::{ToolbarProps, render_toolbar};
pub use welcome::render_welcome_screen;
pub use workspace_shell::{WorkspaceShellProps, render_workspace_shell};
