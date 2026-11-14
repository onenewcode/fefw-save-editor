# Architecture — Presentation Layer

`fefw-ui` is the desktop presentation adapter. The headless `fefw-editor` binary lives in
the separate `crates/fefw-cli` crate; both consume `fefw-core` for save manipulation and
`fefw-assets` for on-demand game entity catalog display resolution. `fefw-ui` owns its UI
localization (`crates/fefw-ui/locales/` and `src/i18n/`) and static presentation assets
(`assets/icons/`).

`fefw-ui` is a pure-Rust NSH application with unidirectional data flow. `AppState`
(`state.rs`) holds the active `SaveFile`, the pristine raw container bytes used as the diff
baseline, the `UndoRedoManager`, `UiI18n` and `CatalogResolver`, the active `Tab`, selection,
and status. Views read state through signals and dispatch mutations through a single
`run_command` helper, which centralizes command execution and success/error status updates.
The baseline is parsed on demand for diffing, so opening a save does not deep-clone the
entire `SaveFile`. The settings dialog and top toolbar configure runtime locales from
`UiI18n` and appearance modes; closing a save file unloads the active save and resets
in-memory buffers while keeping the workbench active.

```mermaid
flowchart TD
    Root["app.rs root"] --> Toolbar["toolbar (open / save / save as / close / settings)"]
    Root --> Welcome["welcome (empty state when no save open)"]
    Root --> Workspace["workspace (when save loaded)"]
    Workspace --> Sidebar["sidebar (tab navigation & ⌘1..⌘5 shortcuts)"]
    Workspace --> Center["scrollable content viewport"]
    Center --> Router["active tab router"]
    Router --> Units["views/units"]
    Router --> Convoy["views/convoy"]
    Router --> Economy["views/economy"]
    Router --> Supports["views/supports"]
    Router --> Flags["views/flags"]
    Root --> Status["status_bar (anchored at bottom)"]
    Units & Convoy & Economy & Supports & Flags --> UiKit["ui/ component kit (Button, Card, Badge, Input)"]
```

Platform rendering is provided by the NSH backend crates: AppKit/Metal on macOS,
Win32/Direct2D on Windows, and GTK4/Cairo/Pango/GStreamer on Linux. The GUI contains no WebView,
Electron, or C-FFI bridge; it calls `fefw-core` in process.

> Implementation note: the shell, navigation, theme, reactive state, undo/redo, welcome
> screen, units studio, convoy warehouse, flag explorer, economy/currencies, and support matrix
> are fully bound to the loaded save via CQRS commands and real-time domain aggregates.

## Source files (`crates/fefw-ui/`)

| File / Directory | Contents |
| :--- | :--- |
| `assets/icons/*.svg` | Vector SVG assets (`gear`, `folder`, `swords`, `monitor`, `sun`, `moon`, `shield`) |
| `locales/*.yml` | Runtime UI translation packs (`en-US`, `zh-CN`, `ja-JP`, ...) |
| `src/main.rs` | platform entry point (`run_app`) with dual logging (console + file) and backup path init |
| `src/paths.rs` | `AppPaths` dedicated directory resolution (`app_dir`, `logs_dir`, `log_file`, `backups_dir`, `config_file`) |
| `src/config.rs` | `AppConfig` user preferences & session persistence (`last_game_folder`, `last_save_file`) |
| `src/app.rs` | root layout & component coordinator with global keyboard shortcuts (`mod+1..5`, `mod+o`, `mod+shift+o`, `mod+s`, `mod+shift+s`, `mod+w`, `mod+,`, `mod+z`, `mod+shift+z`, `mod+[`, `mod+]`) |
| `src/state.rs` | `AppState`, `Tab` enum, CQRS `dispatch_command`, slot scanning & navigation (`load_folder`, `switch_slot`), dirty tracking, load/save/close actions |
| `src/theme.rs` | `ThemeMode` (System/Light/Dark), semantic design tokens & dual-appearance palette ([`AdaptiveColor`]) |
| `src/i18n/mod.rs` | UI i18n module exports (`UiI18n`, `LocaleMeta`, `LocaleBundle`) |
| `src/i18n/engine.rs` | `UiI18n` runtime locale discovery, lazy per-language loading, strict No-Fallback |
| `src/i18n/bundle.rs` | `LocaleMeta` / `LocaleBundle`, `_meta.catalog` mapping |
| `src/i18n/locator.rs` | `UiLocaleLocator` dynamic resolution for UI locale directories |
| `src/i18n/error.rs` | `I18nError` definitions |
| `src/ui/mod.rs` | reusable styled component kit exports |
| `src/ui/badge.rs` | status and category `ui_badge` indicators |
| `src/ui/button.rs` | accessible styled `ui_button` with hover/press states |
| `src/ui/card.rs` | structured `card_panel` container with headers |
| `src/ui/data_table.rs` | generic high-density paginated & scrollable `DataTable` component |
| `src/ui/dialog.rs` | modal confirmation dialog with dynamic props closure support for destructive and guarded actions |
| `src/ui/filter_pills.rs` | reusable `category_filter_bar` component built with NSH segmented controls |
| `src/ui/icons.rs` | declarative macro loader (`define_svg_icons!`) for SVG icons and platform-adaptive shortcut formatting (`platform_shortcut_hint`) |
| `src/ui/input.rs` | `search_input_box` component bound to reactive signals |
| `src/ui/language_switcher.rs` | supported UI localization definitions (`AVAILABLE_LOCALES`) |
| `src/ui/number_input.rs` | bounded two-way numeric input with steppers and range clamping |
| `src/ui/segmented.rs` | segmented control (`segmented_container`, `segmented_item`) eliminating `BORDER_FOCUS` misuse |
| `src/ui/settings_dialog.rs` | modal settings dialog with segmented theme & language pickers, static `GITHUB_REPO_URL`, and native `open_url` |
| `src/ui/theme_switcher.rs` | supported appearance theme options (`AVAILABLE_THEMES`) |
| `src/components/toolbar.rs` | clean file operations (open / save / save-as / close), active file title, unsaved dirty indicator, reactive i18n, and vector settings launcher |
| `src/components/welcome.rs` | empty state and welcome screen with reactive i18n, vector folder icon, open file action, and safety guarantees |
| `src/components/sidebar.rs` | dynamic i18n tab navigation with platform-adaptive shortcuts (`⌘1..5` on macOS, `Ctrl+1..5` elsewhere) |
| `src/components/status_bar.rs` | bottom-anchored operations log & file path strip |
| `src/views/units/` | Master-Detail units studio: `mod`, `roster_list`, `unit_overview`, `unit_stats`, `unit_masteries`, `unit_inventory` |
| `src/views/convoy.rs` | 1,329-slot storage warehouse with dynamic reactive updates, Nucleo search, and category filter pills |
| `src/views/flags.rs` | dynamic event flag explorer with reactive state toggles, Nucleo search, and category filters |
| `src/views/economy.rs` | treasury & game settings with direct numeric inputs, max all currencies preset, and difficulty toggles |
| `src/views/supports.rs` | social relationship matrix with 238 curated pairs, real-time points editing, conversation status, and batch unlock |
