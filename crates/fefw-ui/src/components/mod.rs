//! Reusable UI layout and action components.

pub mod diff_drawer;
pub mod sidebar;
pub mod status_bar;
pub mod toolbar;

pub use diff_drawer::render_diff_drawer;
pub use sidebar::render_sidebar;
pub use status_bar::render_status_bar;
pub use toolbar::render_toolbar;
