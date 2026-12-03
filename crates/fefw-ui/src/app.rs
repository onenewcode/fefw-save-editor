//! Application composition root and its five presentation contexts.

use std::path::PathBuf;
use std::rc::Rc;

use nsh_core::desktop::WindowAttributes;
use nsh_core::element::desktop::{title_bar, window as desktop_window};
use nsh_core::prelude::*;

use crate::components::{
    render_welcome_screen, workbench::render_workbench, workspace_overlays::workspace_overlays,
};
use crate::paths;
use crate::state::{
    AppLifetimeGuard, AppState, DraftsStore, FeedbackStore, NavigationStore, PreferencesStore,
    WorkspaceStore,
};
use crate::theme::{self, colors};
use crate::ui::ui_toast_stack;

/// Startup configuration for a standalone editor window.
#[derive(Debug, Clone, PartialEq, Props)]
pub struct FefwSaveEditorAppProps {
    /// Optional private configuration and history directory, read once before session loading.
    pub app_dir: Prop<Option<SharedString>>,
    /// Optional game-catalog root, fixed before mounting the editor surface.
    pub catalog_dir: Prop<Option<SharedString>>,
    /// Why file logging is unavailable, when the desktop entry point failed to start it.
    #[prop(default)]
    pub log_error: Prop<Option<SharedString>>,
}

#[derive(Debug, Clone, PartialEq, Event)]
pub enum FefwSaveEditorAppEvent {
    Noop,
}

/// Inputs for an editor embedded inside a host-owned desktop window.
#[derive(Debug, Clone, PartialEq, Props)]
pub struct FefwEditorSurfaceProps {
    /// Optional private configuration and history directory, read once at mount.
    pub app_dir: Prop<Option<SharedString>>,
    /// Optional game-catalog root reused for subsequent language changes.
    pub catalog_dir: Prop<Option<SharedString>>,
    /// Why file logging is unavailable, when the desktop entry point failed to start it.
    #[prop(default)]
    pub log_error: Prop<Option<SharedString>>,
    /// Incremented by a host that forwards native close requests.
    #[prop(default)]
    pub close_request: Prop<u32>,
}

/// Opens one main window and mounts the shared editor surface.
#[component]
pub fn FefwSaveEditorApp(
    props: FefwSaveEditorAppProps,
    _cx: Scope<FefwSaveEditorAppEvent>,
) -> impl IntoElement {
    let mut attributes = WindowAttributes::default();
    attributes.close_on_press = Some(false);
    desktop_window()
        .id("main")
        .title("FEFW Save Editor".to_owned())
        .attributes(attributes)
        .default_size(window())
        .content(move || {
            fefw_editor_surface()
                .app_dir(props.app_dir.get())
                .catalog_dir(props.catalog_dir.get())
                .log_error(props.log_error.get())
        })
}

/// Installs state once inside a window whose host disables automatic close-on-press.
#[component]
pub fn FefwEditorSurface(props: FefwEditorSurfaceProps) -> impl IntoElement {
    let state = stored({
        let app_dir = props.app_dir.get().map_or_else(
            || paths::AppPaths::discover().into_root(),
            |directory| PathBuf::from(directory.as_str()),
        );
        let catalog_dir = props
            .catalog_dir
            .get()
            .map(|directory| PathBuf::from(directory.as_str()));
        let mut state = AppState::new_in_with_catalog(app_dir, catalog_dir);
        state.log_error = props
            .log_error
            .get()
            .map(|error| error.as_str().to_string());
        state.lifetime_guard = use_context::<AppLifetimeGuard>();
        state
    });
    let navigation = NavigationStore::new();
    let preferences = PreferencesStore::new(state);
    let drafts = DraftsStore::new(state);
    let feedback = FeedbackStore::new(
        state.with(|app| app.startup_error.take().map(|message| (message, true))),
    );
    let workspace = WorkspaceStore::new(state, navigation, drafts, feedback);
    provide_context(workspace);
    provide_context(navigation);
    provide_context(drafts);
    provide_context(preferences);
    provide_context(feedback);
    theme::apply_theme(preferences.theme.get_untracked());
    effect(move || theme::apply_theme(preferences.theme.get()));
    let request_close = crate::state::window::install(workspace, drafts);
    let last_close_request = stored(props.close_request.get());
    effect(move || {
        let request = props.close_request.get();
        if last_close_request.replace(request) != request {
            request_close();
        }
    });
    // Startup uses the same root-owned worker as an explicit Open, so recovery,
    // capture and history creation cannot block the first editor frame.
    if let Some(folder) = state.with(|app| app.config.last_game_folder.clone())
        && folder.is_dir()
    {
        workspace.load_folder(folder);
    }
    view()
        .test_id("app-root")
        .flex_1()
        .min_h(px(0.0))
        .min_w(px(0.0))
        .bg(colors::BG_APP)
        .text_color(colors::TEXT_PRIMARY)
        .p_safe_area()
        .pt(move || title_bar().top.max(safe_area().top))
        .child(
            when(
                move || workspace.has_workspace.get(),
                move || {
                    dynamic(move || {
                        let _ = workspace.generation.get();
                        untracked(render_workbench)
                    })
                },
            )
            .otherwise(move || {
                render_welcome_screen(
                    state,
                    preferences.language,
                    workspace.folder_open,
                    Rc::new(move || workspace.request_folder()),
                    Rc::new(move |folder| workspace.load_folder(folder)),
                )
            }),
        )
        .child(workspace_overlays())
        .child(ui_toast_stack(feedback.toasts))
}
