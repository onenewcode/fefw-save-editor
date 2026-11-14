//! FEFW Save Editor: Root Application Layout & UI Coordinator.
//!
//! Follows NSH Design Guides & Impeccable Design Standards:
//! - Primary Action Toolbar at Top
//! - Responsive Main Workspace: Sidebar + Scrollable Domain Pane + Sliding Diff Drawer
//! - Proper Bottom Status Strip anchored to window bottom

use nsh_core::prelude::*;

use crate::components::{
    ToolbarProps, WorkspaceShellProps, render_status_bar, render_toolbar, render_welcome_screen,
    render_workspace_shell,
};
use crate::state::{ActiveView, AppState, Tab};
use crate::theme::{ThemeMode, colors};
use crate::ui::{ConfirmDialogProps, DialogVariant, confirm_dialog, render_settings_dialog};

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
    let state = stored({
        let mut s = AppState::new();
        s.load_last_session();
        s
    });
    let initial_has_save = state.with(|s| s.session.is_some());
    let initial_dirty = state.with(|s| s.is_dirty());
    let initial_status = state.with(|s| s.status_message.clone());
    let has_save = signal(initial_has_save);
    let is_dirty = signal(initial_dirty);
    let active_view = signal(ActiveView::Editor(Tab::Units));
    let active_tab = signal(Tab::Units);
    let status_text = signal(initial_status);
    let selected_unit = signal(0usize);
    let lang_signal = signal(state.with(|s| s.current_language.clone()));
    let theme_signal = signal(ThemeMode::System);
    let settings_open = signal(false);
    let close_confirm_open = signal(false);
    let file_revision = signal(0u64);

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
                settings_open,
                close_confirm_open,
                lang_signal,
                file_revision,
            },
        ))
        // 2. Main Workspace: Welcome Screen when no save, Full Workbench when save loaded
        .child(when(
            move || !has_save.get(),
            move || render_welcome_screen(state, status_text, has_save, is_dirty, lang_signal),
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
                        lang_signal,
                        file_revision,
                    },
                )
            },
        ))
        // 3. Bottom Status Strip (proper desktop status bar)
        .child(render_status_bar(status_text, state))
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
                    confirm_text: state.with(|s| s.t("settings.discard_close")),
                    cancel_text: state.with(|s| s.t("action.cancel")),
                }
            },
            move || {
                state.with(|s| {
                    s.close_file();
                    status_text.set(s.status_message.clone());
                });
                has_save.set(false);
                is_dirty.set(false);
            },
            move || {},
        ))
}
