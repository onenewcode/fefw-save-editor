//! State management module: workspace application, drafts, navigation, history, worker dispatch,
//! and operations.

pub mod catalog;
pub mod drafts;
pub mod history;
pub mod jobs;
mod lifetime;
pub mod navigation;
mod operations;
pub mod preferences;
pub mod record_binding;
pub mod stores;
pub mod window;
pub mod workspace;

#[allow(unused_imports)]
pub use drafts::{DraftLocateTarget, DraftTable, FieldDraft};
#[allow(unused_imports)]
pub use history::{HistorySubMode, HistoryViewState};
#[allow(unused_imports)]
pub use jobs::{JobOutcome, dispatch};
pub use lifetime::AppLifetimeGuard;
#[allow(unused_imports)]
pub use navigation::{ActiveView, DocumentViewState, NavigationStore, Tab, TableSignals};
pub use preferences::PreferencesStore;
pub use record_binding::RecordBinding;
pub use stores::{DraftsStore, FeedbackStore, WorkspaceStatus, WorkspaceStore};
#[allow(unused_imports)]
pub use workspace::{AppState, NO_UI_LOCALES_MESSAGE, WorkspaceOperation};
