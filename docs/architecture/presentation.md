# Architecture — Presentation Layer

`fefw-ui` is the desktop presentation adapter. The headless `fefw-editor` binary lives in
the separate `crates/fefw-cli` crate; both consume `fefw-core`.

`fefw-ui` is a pure-Rust NSH application with unidirectional data flow. `AppState`
(`state.rs`) holds the active `SaveFile`, the pristine `initial_save` used for diffing,
the `UndoRedoManager`, the active `Tab`, selection, and status. Views read state through
signals and dispatch mutations back through application commands.

```mermaid
flowchart TD
    Root["app.rs root"] --> Sidebar["sidebar (tab navigation)"]
    Root --> Toolbar["toolbar (open / save / detect / undo / redo / diff)"]
    Root --> Router["active tab router"]
    Root --> Status["status_bar"]
    Router --> Units["views/units"]
    Router --> Convoy["views/convoy"]
    Router --> Economy["views/economy"]
    Router --> Supports["views/supports"]
    Router --> Flags["views/flags"]
    Root --> DiffDrawer["components/diff_drawer (pre-save review)"]
```

Platform rendering is provided by the NSH backend crates: AppKit/Metal on macOS,
Win32/Direct2D on Windows, and GTK4/Cairo/Pango on Linux. The GUI contains no WebView,
Electron, or C-FFI bridge; it calls `fefw-core` in process.

> Implementation note: the shell, navigation, theme, reactive state, undo/redo, and diff
> drawer are wired, but the view panes currently render representative placeholder data
> rather than fully binding to the loaded save.

## Source files (`crates/fefw-ui/src/`)

| File | Contents |
| :--- | :--- |
| `main.rs` | platform entry point (`run_app`) |
| `app.rs` | root layout & component coordinator |
| `state.rs` | `AppState`, `Tab` enum, load/save/preset actions |
| `theme.rs` | design tokens / palette |
| `components/toolbar.rs` | open / save / detect / undo / redo / diff actions |
| `components/sidebar.rs` | tab navigation |
| `components/status_bar.rs` | operations log strip |
| `components/diff_drawer.rs` | pre-save visual diff drawer |
| `views/{units,convoy,economy,supports,flags}.rs` | the five domain panes |
