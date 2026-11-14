//! Navigation tabs, document view state, and per-file scroll anchors.

use fefw_core::app::workspace::FileId;
use std::collections::HashMap;

/// Domain tabs available when editing an active domain file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Tab {
    #[default]
    Units,
    Convoy,
    Economy,
    Supports,
    Flags,
}

/// Navigation routes across the application.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
pub enum ActiveView {
    Editor(Tab),
    Files,
    FileContent,
    PendingChanges,
    History,
    Recovery,
}

/// State preserved per document when switching files.
#[derive(Debug, Clone, Default)]
#[allow(dead_code)]
pub struct DocumentViewState {
    pub selected_unit_idx: usize,
    pub convoy_search: String,
    pub flag_search: String,
    pub active_tab: Option<Tab>,
}

/// Overall navigation state container.
#[derive(Debug, Clone, Default)]
#[allow(dead_code)]
pub struct NavigationState {
    pub active_view: ActiveView,
    pub active_tab: Tab,
    pub view_states: HashMap<FileId, DocumentViewState>,
}

impl Default for ActiveView {
    fn default() -> Self {
        Self::Editor(Tab::Units)
    }
}

impl NavigationState {
    pub fn new() -> Self {
        Self {
            active_view: ActiveView::Editor(Tab::Units),
            active_tab: Tab::Units,
            view_states: HashMap::new(),
        }
    }

    #[allow(dead_code)]
    pub fn get_or_create(&mut self, file_id: FileId) -> &mut DocumentViewState {
        self.view_states.entry(file_id).or_default()
    }
}
