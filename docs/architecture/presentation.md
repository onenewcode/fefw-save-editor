# Architecture — Presentation Layer

`fefw-ui` is the desktop presentation adapter. The headless `fefw-editor` binary lives in
the separate `crates/fefw-cli` crate; both consume `fefw-core` for save manipulation and
`fefw-assets` for on-demand game entity catalog display resolution. `fefw-ui` owns its UI
localization (`crates/fefw-ui/locales/` and `src/i18n/`) and static presentation assets
(`assets/icons/`).

`fefw-ui` is a pure-Rust NSH application. The root owns `Stored<AppState>` and the
signals that drive shell and pane updates. `AppState` holds the `WorkspaceSession`, its
active `SaveFile` projection, `HistoryRepository`, UI preferences, i18n, and edit dispatchers.
Callbacks publish changes to the signals their views subscribe to.

- `WorkspaceCoordinator` (`state/operations.rs`) runs workspace open, typed edit intent dispatch,
  version restore and export. The toolbar prepares a save on the engine, executes disk/history work on a blocking worker, and applies the result after validating its session generation.
  Opening a folder opens history, runs pending-save recovery and captures managed files
  before constructing the session. A directory with no managed files is rejected. Save and restore use core persistence plans. The editor exposes Scoped Discard and
  Version History Restore as its UI recovery actions.
- `DraftTable` (`state/drafts.rs`) tracks in-flight field text, input generations and validation errors.
  Unit numeric draft keys include the file, stable record identity and field. Pending Changes shows
  drafts from all documents, identifying each owning file and any available record location.
  Deleting a unit or applying a preset clears affected drafts. `Discard All` clears directory-wide drafts,
  and per-document discard clears drafts owned by that document. Save All rejects unsettled input in
  any file, and restore checks workspace dirtiness, which includes drafts from all files.
  The toolbar confirms a folder change when its dirty signal is set. The old session and drafts remain
  until a new directory loads successfully, including after picker cancellation or invalid input.
  The desktop window uses the NSH backend's default close behavior.
- `state/navigation.rs` defines the `ActiveView` routes and `Tab` choices. The live route and tab are
  root signals. Per-file maps at the root retain roster query and scroll offset, convoy and flag
  query, filter, order and page settings, and the support query, rank filter and order. The
  `NavigationState` and `DocumentViewState` structs are defined alongside the enums.
- `HistoryViewState` (`state/history.rs`) holds the selected restore/export target, comparison target
  and catalog revision. The History pane owns its sub-mode signal. Its filter and order are root
  signals that survive view and file switches and reset on a successful folder selection. The list
  reads the catalog on mount and when its filter, order or local revision changes. Delete advances
  the catalog revision and triggers a list read. Restore remounts the list, and a saved version appears
  on the next list read. Rows update without entry motion. Native appearance, keyboard, IME and motion
  verification remain separate from state tests.

```mermaid
flowchart TD
    Root["app.rs root"] --> Toolbar["toolbar (open folder / save / pending changes / history / files / settings)"]
    Root --> Welcome["welcome (before a workspace opens)"]
    Root --> Workspace["workspace (active session)"]
    Workspace --> Router["active view router"]
    Router --> Studio["Studio (active editor tab)"]
    Studio --> Units["views/units"]
    Studio --> Convoy["views/convoy"]
    Studio --> Economy["views/economy"]
    Studio --> Supports["views/supports"]
    Studio --> Flags["views/flags"]
    Router --> Files["views/files (file registry & metadata viewer)"]
    Router --> Pending["views/pending_changes (scoped discard & diffs)"]
    Router --> History["views/history (catalog, diff compare, restore, export, delete)"]
    Root --> Status["status_bar (anchored at bottom)"]
    Units & Convoy & Economy & Supports & Flags & Files & Pending & History --> UiKit["ui/ component kit (Button, Card, Badge, Input)"]
```

Platform rendering is provided by the NSH backend crates: AppKit/Metal on macOS,
Win32/Direct2D on Windows, and GTK4/Cairo/Pango/GStreamer on Linux. The GUI contains no WebView,
Electron, or C-FFI bridge; it calls `fefw-core` in process.

The shell provides folder loading, slot navigation, Save All with per-file replacement,
view switching (Studio/Files/Changes/History), settings and a welcome state. The welcome
state and the toolbar's folder action both ask the system for a folder; a platform without
file dialogs falls back to the in-app path entry so the workflow stays reachable. The editor
panes read the active save projection. Numeric batches and edits such as roster creation
and deletion, skills and carried items publish through `WorkspaceSession`. Legacy convoy
repair and clearing execute application commands against the active projection and then
sync it back into the session.

## Source files (`crates/fefw-ui/`)

| File / Directory | Contents |
| :--- | :--- |
| `assets/icons/*.svg` | Vector SVG assets (`gear`, `folder`, `swords`, `monitor`, `sun`, `moon`, `shield`, `x`, `github`, `external-link`, `chevron-down`, `chevron-left`, `chevron-right`) |
| `locales/*.yml` | Runtime UI translation packs (`en-US`, `zh-CN`, `ja-JP`, ...) |
| `src/main.rs` | platform entry point (`run_app`) with dual logging (console + file) and backup path init |
| `src/lib.rs` | presentation library root declaring modules and public re-exports |
| `src/paths.rs` | `AppPaths` dedicated directory resolution (`app_dir`, `logs_dir`, `log_file`, `backups_dir`, `config_file`); `FEFW_APP_DIR` overrides the directory and is read once at startup |
| `src/config.rs` | JSON configuration for `last_game_folder`, `current_language` and `theme_mode`, written through a temporary file and rename when the folder or preferences change |
| `src/app.rs` | root layout, shell signals, route and tab selection, per-file roster and table state, history query and order, and overlays; every folder entry point (system picker, in-app path entry, retry after a close) loads through one path that resets per-file view state |
| `src/state/mod.rs` | state module definitions and unified re-exports |
| `src/state/workspace.rs` | `AppState`, which captures its application directory in `new_in` (history and configuration paths derive from it, so a running app never rereads the process environment), document and stable-record numeric batch submission, unit-index-to-record resolution, language-compatible flag display names with localized hash placeholders and raw search identities, flag mutation intents, legacy domain commands, language & theme preferences, and slot navigation; `ToolbarSnapshot` publishes directory-wide change/draft counts and stable slot statuses together so subscribers never reborrow `Stored<AppState>` during publication |
| `src/state/operations.rs` | `WorkspaceCoordinator` sequential orchestrator for workspace open (`OpenJob::new` takes the app directory from the state rather than resolving it), intent dispatch, transactional save, version restore, and export; successful save paths reconcile the legacy dirty flag |
| `src/state/drafts.rs` | `DraftTable`, `FieldDraft`, in-flight input tracking and validation |
| `src/state/navigation.rs` | `ActiveView` and `Tab` enums, plus `NavigationState` and `DocumentViewState` definitions |
| `src/state/history.rs` | History sub-mode enum, selected restore/export and comparison version IDs, and catalog revision |
| `src/theme.rs` | System, Light and Dark appearance modes, semantic `AdaptiveColor` tokens (including the recessed control track and its hover wash) and motion tokens, and contrast tests for data surfaces and selected button variants |
| `src/i18n/mod.rs` | UI i18n module exports (`UiI18n`, `LocaleMeta`, `LocaleBundle`) |
| `src/i18n/engine.rs` | `UiI18n` runtime locale discovery, lazy per-language loading, strict No-Fallback |
| `src/i18n/bundle.rs` | `LocaleMeta` / `LocaleBundle`, `_meta.catalog` mapping |
| `src/i18n/locator.rs` | `UiLocaleLocator` dynamic resolution for UI locale directories |
| `src/i18n/error.rs` | `I18nError` definitions |
| `src/ui/mod.rs` | reusable styled component kit exports |
| `src/ui/badge.rs` | status and category `ui_badge` indicators |
| `src/ui/button.rs` | typed `ButtonElement` wrapper with size/variant styling, centered labels, pressed backgrounds, visible focus, and disabled styling; callers bind native disabled state. `ui_icon_button` gives a square Ghost header action with a reactive accessible name; `ui_button_with_icon` puts a leading mark before the label for branded or recognizable actions. `ui_unfocusable_icon_button` gives the new-record dialog a Ghost header close that keeps the dialog's Tab order at search -> Cancel -> Add |
| `src/ui/card.rs` | structured `card_panel` container with headers |
| `src/ui/data_table.rs` | generic high-density paginated & scrollable `DataTable` component: the header, pager and row container are built once, only the row set is reactive (a page change never rebuilds the shell or drops pager focus), boundary buttons carry a real `disabled` state, and `ProjectionCache`/`project_cached` let callers reuse a row projection across page turns |
| `src/ui/dialog.rs` | existing confirmation overlay with dynamic props, plus native `editor_dialog` with owner-controlled dismissal and reduced-motion presentation; generic `confirm_dialog` binds its own consuming Escape with native `close_on_escape` off |
| `src/ui/directory_dialog.rs` | accessible in-app path entry, used as the folder chooser's fallback where the platform has no file dialogs; binds its own consuming Escape (native default off) so the app-level numeric-draft hook cannot swallow dismissal |
| `src/ui/filter_pills.rs` | reusable `category_filter_bar` component built with NSH segmented controls |
| `src/ui/icons.rs` | declarative macro loader (`define_svg_icons!`) for clean SVG icons |
| `src/ui/input.rs` | reactive single-line `text_input` (also `text_input_with_edit` to report edits to a caller listener), `search_input_box` (also `search_input_box_auto_focus`, which focuses its inner field on first layout for inline pickers, and `search_input_box_fluid`, whose `compact` flag matches the small control height in narrow side panels), and native multiline `text_area` with newline submission, caret/selection styling, and no input truncation |
| `src/ui/language_switcher.rs` | supported UI localization definitions (`AVAILABLE_LOCALES`) |
| `src/ui/number_input.rs` | bounded two-way numeric input (`ui_number_input`) as an explicit horizontal decrease/value/increase combination with a `min–max` hint, field-specific stepper accessible names, a compact dense-grid variant that reveals the range only for invalid drafts, an outline focus ring that leaves the warning border visible, boundary- and invalid-draft-disabled steppers, an Enter-only non-destructive draft lifecycle, out-of-range draft retention, optional draft callbacks, a seedable initial draft so a record can restore uncommitted text from the shared `DraftTable`, a preset reset token that re-reads the committed value without rebuilding the surrounding table, and a boolean commit contract that rewrites rejected text back into the draft table and restores the last committed value signal instead of dropping the edit, a focus-scoped, owner-cleaned registration (with an app generation guard) consumed by the app's single Escape hook to cancel the focused field's draft, an optional external ref to the inner text input plus an opt-in select-on-focus mode so a dialog can focus and select the field when it opens, and an opt-in pointer-only mode that keeps the steppers clickable but out of the keyboard focus order |
| `src/ui/format.rs` | locale-independent digit grouping (`format_integer`) shared by range hints and preset labels, with its own unit test |
| `src/ui/segmented.rs` | segmented controls whose chosen option carries the filled `BG_BTN_ACTIVE` selection on a recessed track, with a weaker hover wash, pressed scale, and a reduced-motion-aware color transition; native `segmented_radio_group` / `segmented_radio` wrappers share that styling and provide checked state and arrow navigation; navigation pills (`nav_pill`), and campaign choice chips (`choice_chip`) |
| `src/ui/settings_dialog.rs` | compact modal settings sheet with a titled header and SVG close button, native segmented radio groups for theme and language (language options are endonyms), and a footer with the crate version, runtime OS version and compiled architecture beside the GitHub action. Controls retain their identity while localized text and accessibility labels update; preferences apply immediately without a redundant Done action. Ships static `GITHUB_REPO_URL` with native `open_url`; binds its own consuming Escape (native default off) and the toolbar restores focus to the Settings trigger |
| `src/ui/workspace_controls.rs` | shared 32pt command, neutral selected destination, square icon command, and native single-select with adaptive popup and option styling |
| `src/ui/theme_switcher.rs` | supported appearance theme options (`AVAILABLE_THEMES`) |
| `src/components/toolbar.rs` | stable two-band shell: directory identity, workspace destinations, review count, Save All and settings above a native slot selector and editor-domain destinations. Studio restores the last active editor tab. Save is disabled while clean, saving, or holding any unsettled input. Directory changes retain the old session until the replacement opens. |
| `src/components/save_action.rs` | asynchronous save command shared by the toolbar and platform-standard Mod+S; publishes busy state, refuses duplicate requests, and validates save generation before baseline handoff |
| `src/components/mod.rs` | layout and action component exports |
| `src/components/workspace_shell.rs` | main workbench viewport and active-pane routing, with a shared 16pt inset aligned to both command bands; domain navigation lives in the toolbar, and the editor renders content without a duplicated page header |
| `src/components/welcome.rs` | empty state with reactive i18n, vector folder icon and one primary action that opens the game folder |
| `src/components/folder_picker.rs` | folder chooser: asks the system for a directory, starting at the last opened folder, and falls back to the in-app path entry where the platform has no file dialogs |
| `src/components/status_bar.rs` | bottom-anchored latest-operation status and file path strip |
| `src/views/mod.rs` | view exports and active pane rendering |
| `src/views/units/mod.rs` | master–detail composition with a two-column inspector for identity, stats, mastery, skills and carried items. The 1280×840 headless layout test checks that all sections are visible together |
| `src/views/units/roster_list.rs` | record-order roster with filter, selected-row semantics, and a Clear filter action that reveals the inspected row. Search focus enables Up/Down, Home/End and viewport-sized Page Up/Down navigation. The roster restores a per-file scroll offset after layout and skips it when overtaken by user scrolling. Add and Delete sit above the roster and return focus after dismissal |
| `src/views/units/roster_list.rs` (batch mode) | stable-record multi-select with count and actions swapped in place. The Level dialog previews the batch, focuses and requests selection of Level on open, and cycles Tab through Level, Cancel and Apply. Steppers are pointer accelerators. Each successful record edit clears that record's Level draft and refreshes the row. Search, file changes and record-count changes reset selection. A partially applied batch retains the failed subset |
| `src/views/units/new_unit.rs` | new-record dialog with available playable characters and native class IDs. Arrow keys move the highlight, Return chooses a result, and Tab moves through search, Cancel and Add. Submission publishes `EditIntent::CreateUnit` |
| `src/views/units/unit_overview.rs`, `unit_stats.rs`, `unit_masteries.rs` | stable-record numeric editors for Level/EXP/HP, nine gained stats and existing mastery entries, with field drafts and preset resets. Advanced Info presents raw IDs, record ranges and flags, progress bytes and list metadata as read-only data |
| `src/views/units/unit_skills.rs` | equipped lists replace fixed slots, and learned lists (`list_3` and `list_5`) support Add and Delete, including an empty learned list. The modal search matches names and hex IDs, renders cleaned names, and supports keyboard highlighting and selection. Skills publish stable-record intents and the picker returns focus to its row |
| `src/views/units/unit_inventory.rs` | six carried-item slots with Add, Swap and Remove. Add and Swap open a centered `form_dialog` with a focused search input and pointer-selectable results. Item edits use stable-record `EditIntent` variants through `AppState`, and the inventory rereads the record after an edit |
| `src/views/convoy.rs` | warehouse with Nucleo search, category filters, stable-slot quantity batches and per-file drafts, live preset resets, and separate legacy clear and repair paths. Display names strip `IID_`. Classification uses the catalog `ItemKind` and infers a kind from the localized name for `Other`. Equipment shows a static count and is skipped by Max All. Query, category, page, rows per page and slot/name order are retained per file. Name order lists occupied slots first, and query or category changes reset to the first page |
| `src/views/flags.rs` | dynamic event flag explorer decoupled from hardcoded strings, with catalog-driven `FlagCategory` filters, language-compatible display names and localized hash placeholders, raw catalog identities retained for Nucleo search, reactive state toggles routing through `WorkspaceSession` edit intents, and Nucleo search; query, category, page, rows-per-page, and order are app-root per-file table state (shared `restore_table_view` helper); the flag registry orders by hash ascending or by value (set flags first, then descending, ties by hash), so tab/file switches restore the table and query edits reset to page 1 |
| `src/views/economy.rs` | treasury & game settings with draft-aware numeric inputs, an atomic max-all currency submission that clears mounted drafts and re-evaluates dirty state, validated difficulty/mode/playthrough edits through `WorkspaceSession`, and shared dirty-state feedback; each currency row is only its labelled numeric field (no per-row preset or set-max buttons) |
| `src/views/supports.rs` | character-centric support browser over the active save's catalog-known support hashes: a left character list (search by character name, selection by index) and a right partner table for the selected character; the app-root per-file table state is the query, rank filter, and order, and the order is the default pair order or points descending (stable, ties keep the default order) while the pair hash stays the row identity; each partner row shows the localized partner name, points input, derived rank, inline C/B/A/S conversation chips (locked supported chips unlock one flag in place), and per-pair Max/Reset actions; there is no separate conversation dialog; point edits persist per-file drafts keyed by the stable pair hash, pending rows show the localized bond title, and presets clear the affected drafts while per-row reset tokens refresh only the target input |
| `src/views/files/` | dynamic workspace file registry (`list.rs`), raw content preview (`content.rs`), strict root `Global` metadata exclusion |
| `src/views/pending_changes.rs` | directory-wide pending diff and draft review, scoped discard, full-directory draft guard and file-labelled draft rows |
| `src/views/history/` | version catalog with operation refresh (`list.rs`), whose filter text and newest/oldest order are app-root signals restored after a tab switch (the catalog belongs to the folder, so they survive file switches and reset when another folder opens) and whose filter field carries an accessible label; per-version compare (`compare.rs`), restore preview (`restore.rs`), export (`export.rs`), and permanent delete with confirmation |
| `tests/headless_editor_workflows.rs` | headless end-to-end studio workflows, navigation, selection, and multi-select; assertions wait for pane content, restored input text, table order, and roster reveal layout |
| `tests/headless_history_workflows.rs` | headless version history catalog, compare, restore, export, and delete workflows |
| `tests/headless_layout_and_locale.rs` | headless 800pt, 1000pt and 1280pt command-band layout constraints and locale switching verification |
| `tests/headless_pending_changes_workflows.rs` | headless pending changes diff and scoped discard interaction tests |
| `tests/headless_ui_workflows.rs` | headless welcome, view switching and settings access; desktop settings radio-group arrow navigation, checked semantics, focus retention across preference changes, and trigger focus restoration |
| `tests/headless_workspace_workflows.rs` | headless system/fallback folder selection and failure preservation, previous/next and direct slot navigation, read-only inspection, remembered editor sections, and save-to-history workflow |
| `tests/locale_contract.rs` | strict locale translation parity and format parameter contract verification |
| `tests/support/mod.rs` | shared headless test harness and app scaffolding: `IsolatedApp` owns a temporary application directory, startup holds `FEFW_APP_DIR` stable until the shell appears within 15 seconds, and state/input helpers poll expected reactive values |
| `tests/ui_redesign_tests.rs` | workspace open and root `Global` exclusion, scoped discard, dirty tracking, draft guards, save, restore, and clean export |
| `tests/ui_fixture_export.rs` | opt-in export of the synthetic workspace fixture (`FEFW_EXPORT_UI_FIXTURE`) for screen-by-screen manual review |
| `src/ui/list_item.rs` | selectable master-list rows (`ui_selectable_row`) with selection, hover, focus, and accessible name |
| `tests/workspace_numeric_edits.rs` | synthetic-save adapter regression for atomic economy/settings, convoy-quantity and stable-record unit publication, precise pending keys, dirty-state reconciliation, save, and persisted read-back |

## Workspace command bands

The toolbar implementation and interaction boundaries are detailed in [workspace-toolbar.md](workspace-toolbar.md).

## Settings overlay

The settings overlay edits the root-owned appearance and language preferences. Its two
labelled rows apply changes immediately; closing the overlay requires no confirmation.
Language options use endonyms so they remain recognizable in any interface language.
Each native radio group is one Tab stop, and arrows move and select within the group.
Translated labels and checked state update through bindings without rebuilding controls.
Named parent groups expose each row's setting context; NSH 0.5's native radio group
does not provide a direct accessible-label prop.
The footer shows the crate version, the NSH runtime's operating system and available
major/minor version, and the compiled architecture. An unavailable OS version is omitted.
The GitHub action opens the canonical repository through the native URL handler.

### Motion inventory

| State change | Implemented treatment | Reduced motion |
| :--- | :--- | :--- |
| Settings opens or closes | NSH modal fade; the close action receives initial focus and the toolbar restores its trigger after dismissal | No modal animation |
| Control hover and press | Shared button and segmented-control hover/pressed surfaces; `SCALE_PRESS` / `SCALE_ICON_PRESS` press feedback | No press scale |
| Theme or language selection | Segmented fill and text color change with `DUR_INSTANT` (120 ms); preference application is immediate | Zero-duration color transition |
| Localized labels change | Text follows the selected interface language; no decorative text motion | Same |
| Layout, drag, loading or progress | None; the overlay has two bounded preference groups and no asynchronous content region | Same |
