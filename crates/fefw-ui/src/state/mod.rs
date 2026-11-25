//! State management module: workspace session, drafts, navigation, history, worker dispatch,
//! and operations.

pub mod drafts;
pub mod history;
pub mod jobs;
pub mod navigation;
pub mod operations;
pub mod workspace;

#[allow(unused_imports)]
pub use drafts::{DraftLocateTarget, DraftTable, FieldDraft};
#[allow(unused_imports)]
pub use history::{HistorySubMode, HistoryViewState};
#[allow(unused_imports)]
pub use jobs::{JobOutcome, dispatch};
#[allow(unused_imports)]
pub use navigation::{ActiveView, DocumentViewState, NavigationState, Tab};
#[allow(unused_imports)]
pub use operations::WorkspaceCoordinator;
#[allow(unused_imports)]
pub use workspace::{AppState, NO_UI_LOCALES_MESSAGE, ToolbarSnapshot, WorkspaceOperation};
