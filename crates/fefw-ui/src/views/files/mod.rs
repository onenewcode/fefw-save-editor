//! Workspace file registry and raw content inspection views.

pub mod content;
pub mod list;

pub use content::{file_content_details, file_content_pane};
pub use list::files_list_pane;
