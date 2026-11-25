//! FEFW Save Editor: Root Application Layout & UI Coordinator.
//!
//! Follows NSH Design Guides & Impeccable Design Standards:
//! - Primary Action Toolbar at Top
//! - Responsive Main Workspace: Sidebar + Scrollable Domain Pane + Sliding Diff Drawer
//! - Proper Bottom Status Strip anchored to window bottom

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;

use nsh_core::desktop::WindowAttributes;
use nsh_core::element::desktop::current_window;
use nsh_core::keymap::When;
use nsh_core::prelude::*;

use crate::components::{
    ToolbarProps, WorkspaceShellProps, pick_game_folder, render_status_bar, render_toolbar,
    render_welcome_screen, render_workspace_shell,
};
use crate::i18n::{EditorLabels, UiI18n};
use crate::state::{ActiveView, AppState, JobOutcome, Tab, dispatch};
use crate::theme::colors;
use crate::views::convoy::{ConvoyPartition, ConvoyViewStateKey, ConvoyViewStatePort};

/// Search/category/page position for a paginated domain table, retained per file.
#[derive(Clone)]
struct TableViewState {
    query: String,
    category: usize,
    page: usize,
    page_size: usize,
    /// The table's own ordering (slot/archive order, or name A–Z).
    sort: usize,
}

impl Default for TableViewState {
    fn default() -> Self {
        Self {
            query: String::new(),
            category: 0,
            page: 0,
            page_size: 50,
            sort: 0,
        }
    }
}

type PerFileTableStates = HashMap<u64, TableViewState>;

/// The convoy partition and selected physical slot retained per workspace/session/file.
#[derive(Debug, Clone, Copy, Default)]
struct ConvoyViewMemory {
    partition: ConvoyPartition,
    selected_slot: Option<u32>,
}

/// Root-owned per-file state for the convoy pane.
///
/// The view receives this store through `ConvoyViewStatePort`, so leaving the tab or switching
/// files restores the partition and selection without a feature-local compatibility store.
#[derive(Default)]
struct ConvoyViewStateStore {
    states: RefCell<HashMap<ConvoyViewStateKey, ConvoyViewMemory>>,
}

impl ConvoyViewStateStore {
    fn clear(&self) {
        self.states.borrow_mut().clear();
    }
}

impl ConvoyViewStatePort for ConvoyViewStateStore {
    fn partition(&self, key: ConvoyViewStateKey) -> ConvoyPartition {
        self.states
            .borrow()
            .get(&key)
            .copied()
            .unwrap_or_default()
            .partition
    }

    fn set_partition(&self, key: ConvoyViewStateKey, partition: ConvoyPartition) {
        self.states.borrow_mut().entry(key).or_default().partition = partition;
    }

    fn selected_slot(&self, key: ConvoyViewStateKey) -> Option<u32> {
        self.states
            .borrow()
            .get(&key)
            .and_then(|memory| memory.selected_slot)
    }

    fn set_selected_slot(&self, key: ConvoyViewStateKey, slot_index: Option<u32>) {
        self.states
            .borrow_mut()
            .entry(key)
            .or_default()
            .selected_slot = slot_index;
    }
}

#[derive(Clone, Copy, Default)]
struct SupportsDocumentState {
    selected_char: Option<u32>,
    scroll_offset: f32,
}

type SupportsViewStates = HashMap<(u64, u64, u64), SupportsDocumentState>;

#[allow(clippy::too_many_arguments)]
fn restore_supports_view_state(
    state: Stored<AppState>,
    file_revision: Signal<u64>,
    states: Rc<RefCell<SupportsViewStates>>,
    tracked: Signal<Option<(u64, u64, u64)>>,
    selected_char: Signal<Option<u32>>,
    scroll_offset: Signal<f32>,
) {
    let states_for_effect = Rc::clone(&states);
    effect(move || {
        let _ = file_revision.get();
        let key = state.with(|app_state| {
            match (
                app_state.workspace_id,
                app_state.session_id,
                app_state.current_file_id,
            ) {
                (Some(workspace_id), Some(session_id), Some(file_id)) => {
                    Some((workspace_id.0, session_id.0, file_id.0))
                }
                _ => None,
            }
        });
        let last = tracked.get();
        let view = SupportsDocumentState {
            selected_char: selected_char.get(),
            scroll_offset: scroll_offset.get(),
        };
        if last == key {
            if let Some(key) = key {
                states_for_effect.borrow_mut().insert(key, view);
            }
            return;
        }
        if let Some(key) = last {
            states_for_effect.borrow_mut().insert(key, view);
        }
        let restored = key
            .and_then(|key| states_for_effect.borrow().get(&key).copied())
            .unwrap_or_default();
        selected_char.set(restored.selected_char);
        scroll_offset.set(restored.scroll_offset);
        tracked.set(key);
    });
}

/// Restores a table's query/category/page when the active file changes: the departing file's
/// values are written back and the arriving file's values (or defaults) are applied. While the
/// file is unchanged the map tracks edits, so a tab remount sees the latest position.
#[allow(clippy::too_many_arguments)]
fn restore_table_view(
    state: Stored<AppState>,
    file_revision: Signal<u64>,
    states: Rc<RefCell<PerFileTableStates>>,
    tracked: Signal<Option<u64>>,
    query: Signal<String>,
    category: Signal<usize>,
    page: Signal<usize>,
    page_size: Signal<usize>,
    sort: Signal<usize>,
) {
    let states_for_effect = Rc::clone(&states);
    effect(move || {
        let _ = file_revision.get();
        let current = state.with(|s| s.current_file_id.map(|id| id.0));
        let last = tracked.get();
        let view = TableViewState {
            query: query.get(),
            category: category.get(),
            page: page.get(),
            page_size: page_size.get(),
            sort: sort.get(),
        };
        if last == current {
            if let Some(id) = current {
                states_for_effect.borrow_mut().insert(id, view);
            }
            return;
        }
        if let Some(id) = last {
            states_for_effect.borrow_mut().insert(id, view);
        }
        let restored = current
            .and_then(|id| states_for_effect.borrow().get(&id).cloned())
            .unwrap_or_default();
        query.set(restored.query);
        category.set(restored.category);
        page.set(restored.page);
        page_size.set(restored.page_size.max(1));
        sort.set(restored.sort);
        tracked.set(current);
    });
}

use crate::ui::{
    ConfirmDialogProps, DialogVariant, DirectoryDialogProps, begin_numeric_cancel_generation,
    cancel_focused_numeric_draft, confirm_dialog, directory_dialog, end_numeric_cancel_generation,
    render_settings_dialog,
};

/// Shared editor text adapter used by composition-root consumers.
pub struct EditorTextContext {
    labels: EditorLabels,
    catalog_picker: Rc<crate::ui::CatalogPickerLocalizer>,
    readonly_state: Rc<crate::ui::ReadOnlyStateLocalizer>,
    action_error: Rc<crate::ui::ActionErrorLocalizer>,
}

impl EditorTextContext {
    /// Creates the adapter from the root locale engine.
    #[must_use]
    pub fn new(i18n: &Arc<UiI18n>) -> Self {
        let labels = EditorLabels::new(i18n);
        let catalog_picker = labels.catalog_picker_localizer();
        let readonly_state = labels.readonly_state_localizer();
        let action_error = labels.action_error_localizer();
        Self {
            labels,
            catalog_picker,
            readonly_state,
            action_error,
        }
    }

    /// Returns the localized labels for one catalog empty state.
    #[must_use]
    pub fn catalog_empty_text(&self, state: crate::ui::CatalogEmptyState) -> String {
        self.labels.empty_state_text(state)
    }

    /// Returns the localized catalog picker labels.
    #[must_use]
    pub fn catalog_picker_labels(&self) -> crate::ui::CatalogPickerLabels {
        self.labels.catalog_picker()
    }

    /// Returns the localized read-only state labels.
    #[must_use]
    pub fn readonly_state_labels(
        &self,
        state: &crate::ui::ReadOnlyState,
    ) -> crate::ui::ReadOnlyStateLabels {
        self.labels.readonly_state(state)
    }

    /// Returns the localized action error labels.
    #[must_use]
    pub fn action_error_labels(
        &self,
        error: &crate::ui::ActionError,
    ) -> crate::ui::ActionErrorLabels {
        self.labels.action_error(error)
    }

    /// Returns the shared localizer for typed catalog reason states.
    #[must_use]
    pub fn catalog_picker_localizer(&self) -> Rc<crate::ui::CatalogPickerLocalizer> {
        Rc::clone(&self.catalog_picker)
    }

    /// Returns the shared localizer for typed read-only reason states.
    #[must_use]
    pub fn readonly_state_localizer(&self) -> Rc<crate::ui::ReadOnlyStateLocalizer> {
        Rc::clone(&self.readonly_state)
    }

    /// Returns the shared localizer for typed action-error details.
    #[must_use]
    pub fn action_error_localizer(&self) -> Rc<crate::ui::ActionErrorLocalizer> {
        Rc::clone(&self.action_error)
    }

    fn refresh(&mut self, i18n: &Arc<UiI18n>) {
        *self = Self::new(i18n);
    }
}

#[derive(Debug, Clone, PartialEq, Props)]
pub struct FefwSaveEditorAppProps {}

#[derive(Debug, Clone, PartialEq, Event)]
#[allow(dead_code)]
pub enum FefwSaveEditorAppEvent {
    Noop,
}

#[component]
pub fn FefwSaveEditorApp(
    _props: FefwSaveEditorAppProps,
    _cx: Scope<FefwSaveEditorAppEvent>,
) -> impl IntoElement {
    let toolbar_snapshot = signal(crate::state::ToolbarSnapshot::default());
    let state = stored({
        let mut s = AppState::new();
        s.toolbar_snapshot = Some(toolbar_snapshot);
        s.load_last_session();
        s
    });
    let editor_text = stored({
        let i18n = state.with(|s| Arc::clone(&s.i18n));
        EditorTextContext::new(&i18n)
    });
    state.with(|s| s.refresh_toolbar_snapshot());
    let initial_has_save = state.with(|s| s.session.is_some());
    let initial_dirty = state.with(|s| s.is_dirty());
    let initial_status = state.with(|s| s.status_message.clone());
    let has_save = signal(initial_has_save);
    let is_dirty = signal(initial_dirty);
    let active_view = signal(ActiveView::Editor(Tab::Units));
    let active_tab = signal(Tab::Units);
    let status_text = signal(initial_status);
    let selected_unit = signal(0usize);
    let file_revision = signal(0u64);
    let drafts_revision = signal(0u64);
    // Page-owned query state lives at the app root so switching tabs and returning restores
    // the roster's search instead of silently resetting it. Queries are kept per file, so
    // switching files does not leak a filter into a different roster.
    let roster_search = signal(String::new());
    let roster_queries: Rc<RefCell<HashMap<u64, String>>> = Rc::new(RefCell::new(HashMap::new()));
    let roster_query_file = signal(None::<u64>);
    let roster_queries_for_effect = Rc::clone(&roster_queries);
    // Roster ordering (roster order / localized name) is page state as well.
    let roster_sort = signal(0usize);
    let roster_sorts: Rc<RefCell<HashMap<u64, usize>>> = Rc::new(RefCell::new(HashMap::new()));
    let roster_sorts_for_effect = Rc::clone(&roster_sorts);
    let roster_sort_file = signal(None::<u64>);
    // The roster's exact scroll offset is page state as well: returning to a page must land where
    // the user left it, not merely keep the inspected row somewhere in view. The roster writes
    // this map directly on scroll, so a remounted pane reads the right value without depending on
    // an effect having run first.
    let roster_scrolls: Signal<Rc<RefCell<HashMap<u64, f32>>>> =
        signal(Rc::new(RefCell::new(HashMap::new())));
    // Convoy and flag tables keep their search/category/page per file too.
    let convoy_query = signal(String::new());
    let convoy_category = signal(0usize);
    let convoy_page = signal(0usize);
    let convoy_page_size = signal(50usize);
    let convoy_sort = signal(0usize);
    let convoy_states: Rc<RefCell<PerFileTableStates>> = Rc::new(RefCell::new(HashMap::new()));
    let convoy_tracked = signal(None::<u64>);
    let convoy_view_state: Rc<ConvoyViewStateStore> = Rc::new(ConvoyViewStateStore::default());
    let convoy_view_port: Rc<dyn ConvoyViewStatePort> = convoy_view_state.clone();
    let flags_query = signal(String::new());
    let flags_category = signal(0usize);
    let flags_page = signal(0usize);
    let flags_page_size = signal(50usize);
    let flags_sort = signal(0usize);
    let flags_states: Rc<RefCell<PerFileTableStates>> = Rc::new(RefCell::new(HashMap::new()));
    let flags_tracked = signal(None::<u64>);
    let supports_query = signal(String::new());
    let supports_rank = signal(0usize);
    let supports_page = signal(0usize);
    let supports_page_size = signal(50usize);
    let supports_sort = signal(0usize);
    let supports_states: Rc<RefCell<PerFileTableStates>> = Rc::new(RefCell::new(HashMap::new()));
    let supports_tracked = signal(None::<u64>);
    let supports_view_states: Rc<RefCell<SupportsViewStates>> =
        Rc::new(RefCell::new(HashMap::new()));
    let supports_selected_char = signal(None::<u32>);
    let supports_scroll_offset = signal(0.0f32);
    let supports_view_tracked = signal(None::<(u64, u64, u64)>);
    // History's filter and order live at the app root so leaving the page and returning restores
    // them instead of silently resetting the list to an unfiltered newest-first catalog.
    let history_search = signal(String::new());
    let history_sort_descending = signal(true);
    let lang_signal = signal(state.with(|s| s.current_language.clone()));
    let theme_signal = signal(state.with(|s| s.theme_mode));
    let settings_open = signal(false);
    let close_confirm_open = signal(false);
    // Confirmation for quitting the whole application (as opposed to closing the current file).
    let quit_confirm_open = signal(false);
    // Intercept the window close button: with unsaved work the app keeps the session open
    // and asks first; a clean workspace closes immediately. `close_on_press: false` stops the
    // default close until the handler decides.
    {
        let window = current_window();
        let mut attributes = WindowAttributes::default();
        attributes.title = Some("FEFW Save Editor".to_owned());
        attributes.close_on_press = Some(false);
        window.set(attributes);
        window.on_close_press(move |_reason| {
            if is_dirty.get() {
                quit_confirm_open.set(true);
            } else {
                current_window().close();
            }
        });
    }
    let folder_dialog_open = signal(false);
    let folder_dialog_path = signal(state.with(|s| {
        s.config
            .last_game_folder
            .as_ref()
            .map(|path| path.display().to_string())
            .unwrap_or_default()
    }));
    let folder_dialog_error = signal(None::<String>);
    effect(move || {
        let _ = file_revision.get();
        let current = state.with(|s| s.current_file_id.map(|id| id.0));
        let last = roster_query_file.get();
        if last == current {
            return;
        }
        if let Some(id) = last {
            roster_queries_for_effect
                .borrow_mut()
                .insert(id, roster_search.get());
        }
        let restored = current
            .and_then(|id| roster_queries_for_effect.borrow().get(&id).cloned())
            .unwrap_or_default();
        roster_search.set(restored);
        roster_query_file.set(current);
    });
    effect(move || {
        let _ = file_revision.get();
        let current = state.with(|s| s.current_file_id.map(|id| id.0));
        let last = roster_sort_file.get();
        if last == current {
            if let Some(id) = current {
                roster_sorts_for_effect
                    .borrow_mut()
                    .insert(id, roster_sort.get());
            }
            return;
        }
        if let Some(id) = last {
            roster_sorts_for_effect
                .borrow_mut()
                .insert(id, roster_sort.get());
        }
        let restored = current
            .and_then(|id| roster_sorts_for_effect.borrow().get(&id).copied())
            .unwrap_or_default();
        roster_sort.set(restored);
        roster_sort_file.set(current);
    });
    restore_table_view(
        state,
        file_revision,
        Rc::clone(&convoy_states),
        convoy_tracked,
        convoy_query,
        convoy_category,
        convoy_page,
        convoy_page_size,
        convoy_sort,
    );
    restore_table_view(
        state,
        file_revision,
        Rc::clone(&flags_states),
        flags_tracked,
        flags_query,
        flags_category,
        flags_page,
        flags_page_size,
        flags_sort,
    );
    restore_table_view(
        state,
        file_revision,
        Rc::clone(&supports_states),
        supports_tracked,
        supports_query,
        supports_rank,
        supports_page,
        supports_page_size,
        supports_sort,
    );
    restore_supports_view_state(
        state,
        file_revision,
        Rc::clone(&supports_view_states),
        supports_view_tracked,
        supports_selected_char,
        supports_scroll_offset,
    );
    let open_folder_after_close = signal(false);
    effect(move || set_color_scheme(theme_signal.get().into()));

    effect(move || {
        let _ = lang_signal.get();
        state.with(|app_state| {
            let i18n = Arc::clone(&app_state.i18n);
            editor_text.with(|context| {
                context.refresh(&i18n);
            });
        });
    });
    // One app-level Escape hook cancels the focused numeric field's draft; each field registers
    // itself with `ui::number_input` while focused, so no per-field global key hooks accumulate.
    // The generation stops a new app instance from invoking a closure left by an older one.
    let numeric_cancel_generation = begin_numeric_cancel_generation();
    cleanup(move || end_numeric_cancel_generation(numeric_cancel_generation));
    on_key_with(
        "escape",
        KeyOptions {
            when: When::Always,
            pass_through: false,
            ..KeyOptions::default()
        },
        move |_| cancel_focused_numeric_draft(numeric_cancel_generation),
    );
    effect(move || {
        let _ = file_revision.get();
        state.with(|s| s.refresh_toolbar_snapshot());
    });
    effect(move || {
        let _ = drafts_revision.get();
        state.with(|s| s.refresh_toolbar_snapshot());
    });
    effect(move || {
        let _ = is_dirty.get();
        state.with(|s| s.refresh_toolbar_snapshot());
    });
    // Every folder entry point uses one load path so a successful open resets view state exactly once.
    // The recovery/capture/first-baseline work runs on a blocking worker: a large workspace
    // must not hold the engine turn, and the adapter installs the owned result back on it.
    // The completion is spawned under the app root, so cancelling the path dialog while the
    // worker runs can never drop the install and strand the busy flag.
    let root_owner = Owner::current();
    let convoy_view_state_for_load = Rc::clone(&convoy_view_state);
    let load_supports_view_states = Rc::clone(&supports_view_states);
    let load_folder: Rc<dyn Fn(PathBuf)> = Rc::new(move |folder: PathBuf| {
        folder_dialog_path.set(folder.display().to_string());
        let job = match state.with(|s| s.begin_open(folder.clone())) {
            Ok(job) => job,
            Err(message) => {
                // Keep the refusal reason: a busy workspace names the operation that owns it.
                tracing::warn!(%message, "opening the save folder was refused");
                status_text.set(Some((message.clone(), true)));
                folder_dialog_error.set(Some(message));
                folder_dialog_open.set(true);
                return;
            }
        };
        let announced = state.with(|s| {
            s.status_message = Some((s.t("status.open_in_progress"), false));
            s.status_message.clone()
        });
        status_text.set(announced);

        // `Signal` handles are copyable; the per-file state maps are shared with the root
        // and are cloned for this task so the completion can reset them exactly once.
        let roster_queries = Rc::clone(&roster_queries);
        let roster_sorts = Rc::clone(&roster_sorts);
        let convoy_states = Rc::clone(&convoy_states);
        let convoy_view_state = Rc::clone(&convoy_view_state_for_load);
        let flags_states = Rc::clone(&flags_states);
        let supports_states = Rc::clone(&supports_states);
        let load_supports_view_states = Rc::clone(&load_supports_view_states);

        root_owner.run(|| {
            dispatch(
                move || job.execute(),
                move |outcome| {
                    let installed = state.with(|s| match outcome {
                        JobOutcome::Done(Ok(opened)) => match s.finish_open(folder.clone(), opened)
                        {
                            Ok(()) => {
                                s.status_message = None;
                                Ok(())
                            }
                            Err(message) => {
                                s.status_message = Some((message.clone(), true));
                                Err(message)
                            }
                        },
                        JobOutcome::Done(Err(error)) => {
                            s.abort_open();
                            tracing::warn!(%error, "opening the save folder failed");
                            let message = s.t("status.open_failed");
                            s.status_message = Some((message.clone(), true));
                            Err(message)
                        }
                        JobOutcome::WorkerFailed => {
                            s.abort_open();
                            tracing::warn!("the open worker stopped without a result");
                            let message = s.t("status.open_failed");
                            s.status_message = Some((message.clone(), true));
                            Err(message)
                        }
                    });

                    match installed {
                        Ok(()) => {
                            roster_queries.borrow_mut().clear();
                            roster_query_file.set(None);
                            roster_search.set(String::new());
                            roster_sorts.borrow_mut().clear();
                            roster_sort_file.set(None);
                            roster_scrolls.get_untracked().borrow_mut().clear();
                            convoy_states.borrow_mut().clear();
                            convoy_tracked.set(None);
                            convoy_view_state.clear();
                            flags_states.borrow_mut().clear();
                            flags_tracked.set(None);
                            supports_states.borrow_mut().clear();
                            supports_tracked.set(None);
                            load_supports_view_states.borrow_mut().clear();
                            supports_view_tracked.set(None);
                            supports_selected_char.set(None);
                            supports_scroll_offset.set(0.0);
                            history_search.set(String::new());
                            history_sort_descending.set(true);
                            has_save.set(true);
                            is_dirty.set(state.with(|s| s.is_dirty()));
                            active_tab.set(Tab::Units);
                            active_view.set(ActiveView::Editor(Tab::Units));
                            file_revision.update(|value| *value = value.wrapping_add(1));
                            folder_dialog_error.set(None);
                            folder_dialog_open.set(false);
                        }
                        Err(message) => {
                            folder_dialog_error.set(Some(message));
                            folder_dialog_open.set(true);
                        }
                    }
                    status_text.set(state.with(|s| s.status_message.clone()));
                },
            );
        });
    });

    let confirm_load_folder = Rc::clone(&load_folder);
    let confirm_folder = move || {
        let raw_path = folder_dialog_path.get();
        let folder = PathBuf::from(raw_path.trim());
        if raw_path.trim().is_empty() || !folder.is_dir() {
            folder_dialog_error.set(Some(state.with(|s| s.t("directory_dialog.invalid_path"))));
            return;
        }
        (*confirm_load_folder)(folder);
    };

    let pick_folder: Rc<dyn Fn(PathBuf)> = Rc::clone(&load_folder);
    let open_folder_picker: Rc<dyn Fn()> = {
        let pick_folder = Rc::clone(&pick_folder);
        Rc::new(move || {
            pick_game_folder(
                root_owner,
                state,
                folder_dialog_open,
                folder_dialog_path,
                folder_dialog_error,
                {
                    let pick_folder = Rc::clone(&pick_folder);
                    move |folder: PathBuf| (*pick_folder)(folder)
                },
            );
        })
    };
    let welcome_picker = Rc::clone(&open_folder_picker);
    let welcome_recent = Rc::clone(&pick_folder);
    let close_confirm_picker = Rc::clone(&open_folder_picker);
    let convoy_view_state_for_close = Rc::clone(&convoy_view_state);
    let close_supports_view_states = Rc::clone(&supports_view_states);

    view()
        .flex_col()
        .w_full()
        .h_full()
        .bg(colors::BG_APP)
        .text_color(colors::TEXT_PRIMARY)
        // 1. Top Action Toolbar
        .child(render_toolbar(
            state,
            status_text,
            ToolbarProps {
                has_save,
                is_dirty,
                active_view,
                active_tab,
                settings_open,
                close_confirm_open,
                folder_dialog_open,
                lang_signal,
                file_revision,
                drafts_revision,
                toolbar_snapshot,
                open_folder_after_close,
            },
            Rc::clone(&open_folder_picker),
        ))
        // 2. Main Workspace: Welcome Screen when no save, Full Workbench when save loaded
        .child(when(
            move || !has_save.get(),
            move || {
                render_welcome_screen(
                    state,
                    lang_signal,
                    folder_dialog_open,
                    Rc::clone(&welcome_picker),
                    Rc::clone(&welcome_recent),
                )
            },
        ))
        .child(when(
            move || has_save.get(),
            move || {
                render_workspace_shell(
                    state,
                    status_text,
                    WorkspaceShellProps {
                        active_view,
                        active_tab,
                        is_dirty,
                        selected_unit,
                        roster_search,
                        roster_sort,
                        roster_scrolls,
                        convoy_query,
                        convoy_category,
                        convoy_page,
                        convoy_page_size,
                        convoy_sort,
                        convoy_view_state: Rc::clone(&convoy_view_port),
                        flags_query,
                        flags_category,
                        flags_page,
                        flags_page_size,
                        flags_sort,
                        supports_query,
                        supports_rank,
                        supports_page,
                        supports_page_size,
                        supports_sort,
                        supports_selected_char,
                        supports_scroll_offset,
                        lang_signal,
                        file_revision,
                        drafts_revision,
                        history_search,
                        history_sort_descending,
                    },
                )
            },
        ))
        // 3. Bottom Status Strip (proper desktop status bar)
        .child(render_status_bar(
            status_text,
            has_save,
            lang_signal,
            file_revision,
            state,
            active_view,
        ))
        // 4. Modals & Overlays
        .child(render_settings_dialog(
            settings_open,
            state,
            status_text,
            lang_signal,
            theme_signal,
        ))
        .child(confirm_dialog(
            close_confirm_open,
            move || {
                let _ = lang_signal.get();
                state.with(|s| {
                    let base = s.t("toolbar.change_folder_desc");
                    let drafts = s.drafts.drafts.len();
                    let committed = s.pending_change_count().saturating_sub(drafts);
                    let folder_name = s
                        .game_folder
                        .as_ref()
                        .and_then(|p| p.file_name())
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_default();
                    let message = if committed > 0 || drafts > 0 {
                        let summary = s
                            .t("toolbar.change_folder_scope")
                            .replace("{folder}", &folder_name)
                            .replace("{committed}", &committed.to_string())
                            .replace("{drafts}", &drafts.to_string());
                        format!("{base} {summary}")
                    } else {
                        base
                    };
                    ConfirmDialogProps {
                        title: s.t("toolbar.change_folder_title"),
                        message,
                        variant: DialogVariant::Warning,
                        badge_text: s.t("dialog.warning"),
                        confirm_text: s.t("toolbar.change_folder_confirm"),
                        cancel_text: s.t("action.cancel"),
                    }
                })
            },
            move || {
                if open_folder_after_close.get() {
                    open_folder_after_close.set(false);
                    (*close_confirm_picker)();
                } else {
                    let status = state.with(|s| {
                        s.close_file();
                        s.status_message.clone()
                    });
                    status_text.set(status);
                    has_save.set(false);
                    is_dirty.set(false);
                    convoy_view_state_for_close.clear();
                    close_supports_view_states.borrow_mut().clear();
                    supports_view_tracked.set(None);
                    supports_selected_char.set(None);
                    supports_scroll_offset.set(0.0);
                }
            },
            move || {
                open_folder_after_close.set(false);
            },
        ))
        .child(confirm_dialog(
            quit_confirm_open,
            move || {
                let _ = lang_signal.get();
                ConfirmDialogProps {
                    title: state.with(|s| s.t("settings.close_confirm_title")),
                    message: state.with(|s| s.t("settings.close_confirm_desc")),
                    variant: DialogVariant::Warning,
                    badge_text: state.with(|s| s.t("dialog.warning")),
                    confirm_text: state.with(|s| s.t("settings.discard_close")),
                    cancel_text: state.with(|s| s.t("action.cancel")),
                }
            },
            move || {
                // Confirmed quitting with unsaved work: close the window for real now.
                current_window().close();
            },
            move || {},
        ))
        .child(directory_dialog(
            folder_dialog_open,
            folder_dialog_path,
            folder_dialog_error,
            move || {
                let _ = lang_signal.get();
                DirectoryDialogProps {
                    title: state.with(|s| s.t("directory_dialog.title")),
                    description: state.with(|s| s.t("directory_dialog.description")),
                    path_label: state.with(|s| s.t("directory_dialog.path_label")),
                    placeholder: state.with(|s| s.t("directory_dialog.placeholder")),
                    confirm_text: state.with(|s| s.t("directory_dialog.confirm")),
                    cancel_text: state.with(|s| s.t("action.cancel")),
                }
            },
            confirm_folder,
            move || {
                folder_dialog_open.set(false);
                folder_dialog_error.set(None);
            },
        ))
}
