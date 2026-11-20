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

use nsh_core::desktop::WindowAttributes;
use nsh_core::element::desktop::current_window;
use nsh_core::keymap::When;
use nsh_core::prelude::*;

use crate::components::{
    ToolbarProps, WorkspaceShellProps, pick_game_folder, render_status_bar, render_toolbar,
    render_welcome_screen, render_workspace_shell,
};
use crate::state::{ActiveView, AppState, Tab};
use crate::theme::colors;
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
    let pending_change_count = signal(0usize);
    let state = stored({
        let mut s = AppState::new();
        s.pending_change_count = Some(pending_change_count);
        s.load_last_session();
        s
    });
    state.with(|s| s.refresh_pending_change_count());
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
    let open_folder_after_close = signal(false);
    effect(move || set_color_scheme(theme_signal.get().into()));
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
        state.with(|s| s.refresh_pending_change_count());
    });
    effect(move || {
        let _ = drafts_revision.get();
        state.with(|s| s.refresh_pending_change_count());
    });
    effect(move || {
        let _ = is_dirty.get();
        state.with(|s| s.refresh_pending_change_count());
    });
    // Every folder entry point (the system picker, the in-app path entry, a retry after a
    // close) loads through this one path, so the workspace state and the per-file view state
    // reset exactly once per opened folder.
    let load_folder: Rc<dyn Fn(PathBuf) -> Result<(), String>> =
        Rc::new(move |folder: PathBuf| -> Result<(), String> {
            let (loaded, status, dirty) = state.with(|s| {
                let loaded = s.load_folder(folder);
                (loaded, s.status_message.clone(), s.is_dirty())
            });
            status_text.set(status.clone());
            if !loaded {
                return Err(status
                    .map(|(message, _)| message)
                    .unwrap_or_else(|| state.with(|s| s.t("status.open_failed"))));
            }
            roster_queries.borrow_mut().clear();
            roster_query_file.set(None);
            roster_search.set(String::new());
            roster_sorts.borrow_mut().clear();
            roster_sort_file.set(None);
            roster_scrolls.get_untracked().borrow_mut().clear();
            convoy_states.borrow_mut().clear();
            convoy_tracked.set(None);
            flags_states.borrow_mut().clear();
            flags_tracked.set(None);
            supports_states.borrow_mut().clear();
            supports_tracked.set(None);
            // The history catalog belongs to the folder, not to a file: a different folder has a
            // different set of versions, so its filter and order start from the defaults.
            history_search.set(String::new());
            history_sort_descending.set(true);
            has_save.set(true);
            is_dirty.set(dirty);
            active_tab.set(Tab::Units);
            active_view.set(ActiveView::Editor(Tab::Units));
            file_revision.update(|value| *value = value.wrapping_add(1));
            Ok(())
        });

    let confirm_load_folder = Rc::clone(&load_folder);
    let confirm_folder = move || {
        let raw_path = folder_dialog_path.get();
        let folder = PathBuf::from(raw_path.trim());
        if raw_path.trim().is_empty() || !folder.is_dir() {
            folder_dialog_error.set(Some(state.with(|s| s.t("directory_dialog.invalid_path"))));
            return;
        }
        match (*confirm_load_folder)(folder) {
            Ok(()) => {
                folder_dialog_error.set(None);
                folder_dialog_open.set(false);
            }
            Err(message) => folder_dialog_error.set(Some(message)),
        }
    };

    // A folder chosen in the system picker loads directly; one it rejects is shown back in the
    // path entry, where the user can correct it.
    let pick_folder: Rc<dyn Fn(PathBuf)> = {
        let load_folder = Rc::clone(&load_folder);
        Rc::new(move |folder: PathBuf| {
            folder_dialog_path.set(folder.display().to_string());
            match (*load_folder)(folder) {
                Ok(()) => {
                    folder_dialog_error.set(None);
                    folder_dialog_open.set(false);
                }
                Err(message) => {
                    folder_dialog_error.set(Some(message));
                    folder_dialog_open.set(true);
                }
            }
        })
    };

    // The dialog is owned by the app root: the close confirmation that can open it unmounts
    // in the same turn, and the picker must outlive that trigger.
    let root_owner = Owner::current();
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

    // Each long-lived closure below owns its own handle: the picker opens a fresh dialog per
    // press, so sharing one `Rc` is just a handle, not shared dialog state.
    let welcome_picker = Rc::clone(&open_folder_picker);
    let close_confirm_picker = Rc::clone(&open_folder_picker);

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
                pending_change_count,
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
                let status = state.with(|s| {
                    s.close_file();
                    s.status_message.clone()
                });
                status_text.set(status);
                has_save.set(false);
                is_dirty.set(false);
                if open_folder_after_close.get() {
                    open_folder_after_close.set(false);
                    (*close_confirm_picker)();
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
