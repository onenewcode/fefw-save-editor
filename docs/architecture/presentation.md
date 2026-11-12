# Architecture — Presentation Layer

`fefw-ui` is the desktop presentation adapter. The headless `fefw-editor` binary lives in
the separate `crates/fefw-cli` crate; both consume `fefw-core` for save manipulation and
`fefw-assets` for on-demand UI localization and game entity catalog display resolution.

`fefw-ui` is a pure-Rust NSH application with unidirectional data flow. `AppState`
(`state.rs`) holds the active `SaveFile`, the pristine `initial_save` used for diffing,
the `UndoRedoManager`, `UiI18n` and `CatalogResolver`, the active `Tab`, selection, and status. Views read state through
signals and dispatch mutations back through application commands.

```mermaid
flowchart TD
    Root["app.rs root"] --> Toolbar["toolbar (open / save / detect / undo / redo / diff / i18n)"]
    Root --> Workspace["workspace (flex_1 row)"]
    Workspace --> Sidebar["sidebar (tab navigation)"]
    Workspace --> Center["scrollable content viewport"]
    Center --> Router["active tab router"]
    Router --> Units["views/units"]
    Router --> Convoy["views/convoy"]
    Router --> Economy["views/economy"]
    Router --> Supports["views/supports"]
    Router --> Flags["views/flags"]
    Workspace --> DiffDrawer["components/diff_drawer (pre-save audit)"]
    Root --> Status["status_bar (anchored at bottom)"]
    Units & Convoy & Economy & Supports & Flags --> UiKit["ui/ component kit (Button, Card, Badge, Input)"]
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
| `theme.rs` | semantic design tokens & dark palette |
| `ui/mod.rs` | reusable styled component kit exports |
| `ui/button.rs` | accessible styled `ui_button` with hover/press states |
| `ui/badge.rs` | status and category `ui_badge` indicators |
| `ui/card.rs` | structured `card_panel` container with headers |
| `ui/input.rs` | `search_input_box` component bound to reactive signals |
| `components/toolbar.rs` | open / save / detect / undo / redo / diff actions & language switcher |
| `components/sidebar.rs` | tab navigation with active selection indicators |
| `components/status_bar.rs` | bottom-anchored operations log & file path strip |
| `components/diff_drawer.rs` | concentric pre-save visual diff drawer |
| `views/{units,convoy,economy,supports,flags}.rs` | the five domain panes |
