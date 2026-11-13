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

> Implementation note: the shell, navigation, theme, reactive state, undo/redo, diff
> drawer, units studio, convoy warehouse, and flag explorer are fully bound to the loaded
> save via CQRS commands. The economy and supports panes render representative placeholder data.

## Source files (`crates/fefw-ui/src/`)

| File | Contents |
| :--- | :--- |
| `main.rs` | platform entry point (`run_app`) |
| `app.rs` | root layout & component coordinator with empty-state routing |
| `state.rs` | `AppState`, `Tab` enum, CQRS `dispatch_command`, dirty tracking, load/save actions |
| `theme.rs` | semantic design tokens & dark palette |
| `ui/mod.rs` | reusable styled component kit exports |
| `ui/button.rs` | accessible styled `ui_button` with hover/press states |
| `ui/badge.rs` | status and category `ui_badge` indicators |
| `ui/card.rs` | structured `card_panel` container with headers |
| `ui/data_table.rs` | generic high-density paginated & scrollable `DataTable` component |
| `ui/dialog.rs` | modal confirmation dialog for destructive and guarded actions |
| `ui/empty_state.rs` | empty state workspace guide, save file onboarding, and safety guarantees |
| `ui/input.rs` | `search_input_box` component bound to reactive signals |
| `ui/number_input.rs` | bounded two-way numeric input with steppers and range clamping |
| `components/toolbar.rs` | open / save / detect / undo / redo / diff actions & language switcher |
| `components/sidebar.rs` | tab navigation with active selection indicators |
| `components/status_bar.rs` | bottom-anchored operations log & file path strip |
| `components/diff_drawer.rs` | concentric pre-save visual diff drawer |
| `views/units/` | Master-Detail units studio: `mod`, `roster_list`, `unit_overview`, `unit_stats`, `unit_masteries`, `unit_inventory` |
| `views/convoy.rs` | 1,329-slot storage warehouse with Nucleo fuzzy search, category filter pills, paginated `DataTable`, and inline editing |
| `views/flags.rs` | dynamic event flag explorer with Nucleo fuzzy search, category filters, paginated `DataTable`, and state toggles |
| `views/{economy,supports}.rs` | the remaining two domain panes |
