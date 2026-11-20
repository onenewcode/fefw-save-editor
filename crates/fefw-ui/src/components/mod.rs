//! Reusable UI layout and action components.

pub mod domain_nav;
pub mod folder_picker;
pub mod status_bar;
pub mod toolbar;
pub mod welcome;
pub mod workspace_shell;

pub use domain_nav::render_domain_nav;
pub use folder_picker::pick_game_folder;
pub use status_bar::render_status_bar;
pub use toolbar::{ToolbarProps, render_toolbar};
pub use welcome::render_welcome_screen;
pub use workspace_shell::{WorkspaceShellProps, render_workspace_shell};
