//! Per-file presentation state, retained across workspace navigation.

use std::collections::HashMap;

use nsh_core::prelude::*;

use crate::application::workspace::FileId;
use crate::views::convoy::ConvoyPartition;
use crate::views::units::unit_growth::UnitSection;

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
pub enum ActiveView {
    Editor(Tab),
    Files,
    FileContent,
    PendingChanges,
    History,
}

/// Live table state; switching files selects another instance rather than copying values.
#[derive(Debug, Clone, Copy)]
pub struct TableSignals {
    pub query: Signal<String>,
    pub category: Signal<usize>,
    pub page: Signal<usize>,
    pub page_size: Signal<usize>,
    pub sort: Signal<usize>,
}

impl Default for TableSignals {
    fn default() -> Self {
        Self {
            query: signal(String::new()),
            category: signal(0),
            page: signal(0),
            page_size: signal(50),
            sort: signal(0),
        }
    }
}

/// The sole retained view state for one stable file identity.
#[derive(Debug, Clone, Copy)]
pub struct DocumentViewState {
    pub selected_unit: Signal<usize>,
    pub roster_query: Signal<String>,
    pub roster_sort: Signal<usize>,
    pub roster_scroll: Signal<f32>,
    pub unit_section: Signal<UnitSection>,
    pub unit_split: Signal<f32>,
    pub active_tab: Signal<Tab>,
    pub convoy: TableSignals,
    pub flags: TableSignals,
    pub supports: TableSignals,
    pub convoy_partition: Signal<ConvoyPartition>,
    pub convoy_selected: Signal<Option<u32>>,
    pub supports_selected: Signal<Option<u32>>,
    pub supports_scroll: Signal<f32>,
    pub supports_split: Signal<f32>,
}

impl Default for DocumentViewState {
    fn default() -> Self {
        Self {
            selected_unit: signal(0),
            roster_query: signal(String::new()),
            roster_sort: signal(0),
            roster_scroll: signal(0.0),
            unit_section: signal(UnitSection::default()),
            unit_split: signal(
                use_context::<super::PreferencesStore>()
                    .map_or(crate::config::DEFAULT_ROSTER_WIDTH, |preferences| {
                        preferences.roster_width.get_untracked()
                    }),
            ),
            active_tab: signal(Tab::Units),
            convoy: TableSignals::default(),
            flags: TableSignals::default(),
            supports: TableSignals::default(),
            convoy_partition: signal(ConvoyPartition::default()),
            convoy_selected: signal(None),
            supports_selected: signal(None),
            supports_scroll: signal(0.0),
            supports_split: signal(240.0),
        }
    }
}

/// Context-owned navigation and file state, allocated under the application owner.
#[derive(Clone, Copy)]
pub struct NavigationStore {
    owner: Stored<Owner>,
    documents: Stored<HashMap<FileId, DocumentViewState>>,
    pub active_view: Signal<ActiveView>,
    pub details_open: Signal<bool>,
    pub history_query: Signal<String>,
    pub history_descending: Signal<bool>,
}

impl Default for ActiveView {
    fn default() -> Self {
        Self::Editor(Tab::Units)
    }
}

impl NavigationStore {
    /// Creates the navigation owner before any routed views mount.
    pub fn new() -> Self {
        Self {
            owner: stored(Owner::current()),
            documents: stored(HashMap::new()),
            active_view: signal(ActiveView::default()),
            details_open: signal(false),
            history_query: signal(String::new()),
            history_descending: signal(true),
        }
    }

    /// Reads the navigation context while constructing a component.
    pub fn get() -> Self {
        use_context().expect("the app root provides NavigationStore")
    }

    /// Makes new file state live exactly as long as the current workspace composition.
    pub fn attach_workspace(self) {
        self.owner.replace(Owner::current());
    }

    /// Gets one file's signals under the workspace composition, never under a recycled row.
    pub fn document(self, file: FileId) -> DocumentViewState {
        if let Some(document) = self
            .documents
            .with(|documents| documents.get(&file).copied())
        {
            return document;
        }
        let document = self
            .owner
            .with(|owner| owner.run(DocumentViewState::default));
        self.documents.with(|documents| {
            documents.insert(file, document);
        });
        document
    }

    /// Changes destination and remembers an editing domain for the active file.
    pub fn navigate(self, route: ActiveView, file: Option<FileId>) {
        batch(|| {
            if let (ActiveView::Editor(tab), Some(file)) = (route, file) {
                self.document(file).active_tab.set(tab);
            }
            self.active_view.set(route);
        });
    }

    /// Clears the old directory's transient state as one workspace transition.
    pub fn reset(self) {
        batch(|| {
            self.documents.with(HashMap::clear);
            self.active_view.set(ActiveView::default());
            self.details_open.set(false);
            self.history_query.set(String::new());
            self.history_descending.set(true);
        });
    }
}

impl Default for NavigationStore {
    fn default() -> Self {
        Self::new()
    }
}
