# Architecture — Presentation Layer

`fefw-ui` is the desktop presentation adapter. The headless `fefw-editor` binary lives in
the separate `crates/fefw-cli` crate; both consume `fefw-core` for save manipulation and
`fefw-assets` for on-demand game entity catalog display resolution. `fefw-ui` owns its UI
localization (`crates/fefw-ui/locales/` and `src/i18n/`) and static presentation assets
(`assets/icons/`).

`fefw-ui` is a pure-Rust NSH application. State management is modularized under `src/state/`:
- `AppState` (`state/workspace.rs`) holds the active `SaveFile`, the underlying `WorkspaceSession`, `HistoryRepository`, UI preferences, i18n, and domain command dispatchers.
- `WorkspaceCoordinator` (`state/operations.rs`) sequences transactional workspace operations: opening folders, applying typed edit intents, executing save plans with CAS verification, restoring history versions, and exporting packages.
- `DraftTable` (`state/drafts.rs`) manages uncommitted in-flight field drafts, input generations, and validation error tracking. Unit numeric drafts use keys composed from the current file, stable record identity, and field name, so lookalike records and other files do not share drafts. Drafts are surfaced as discardable rows in the Pending Changes view, labelled with the owning record and raw text, cleared when their unit record is deleted or a stat preset replaces the affected fields and remounts the stat rows; per-row discard and `Discard All` remove only the active file's visible drafts (including legacy unscoped drafts) so other files keep theirs, while a per-document discard stays file-scoped and leaves legacy drafts untouched; preset clearing and roster/save mutations publish revised dirty and count signals, and Pending Changes re-scopes on the file revision. A current-file draft blocks saving with a directional status message, while any draft keeps `AppState::is_dirty` true: close and folder switch pass through the leave decision, refresh and restore are refused without unloading the workspace, and Pending Changes scopes its empty copy to the active file and shows the other-file draft notice in both empty and non-empty states.
- `NavigationState` (`state/navigation.rs`) tracks active view routes (`ActiveView`), tabs (`Tab`), and per-document scroll and tab anchors (`DocumentViewState`).
- `HistoryViewState` (`state/history.rs`) manages version catalog navigation, batch version selection for trash/restore operations, diff comparisons, restore previews, export targets, and independent note-edit sessions. A note session keeps the workspace/version target, raw text and IME preedit, input generations, saved baseline, and one fixed save request. Annotation writes run on a worker with a separate history connection; the response mailbox lives in history state so unmounting a view does not cancel or lose the result. Matching responses update the saved baseline without replacing later input. Failure retains the original request for an identical retry; conflicts require an explicit choice. Done and Cancel are separate from saving.

The note editor keeps its input mounted across typing, saving, errors, and conflicts.
Its motion inventory uses immediate text/count/IME updates to preserve the native
caret and preedit, and in-place save status updates so feedback never delays receipt
handling. Shared buttons retain pressed backgrounds and expose visible keyboard
focus. The native editor uses `ModalAnimation::Fade`, or `None` with reduced motion,
and keeps native auto-dismiss disabled so the session checks every dismissal.
History scope changes and trash operations
refresh their subscribed catalog revision without per-row entry or exit motion.
Reduced motion leaves these state changes immediately understandable. Native
light/dark, keyboard, IME, and motion verification remain separate from state tests.

Application-level Undo/Redo is replaced in the interaction redesign by typed Scoped Discard and bulk Version History Restore.

```mermaid
flowchart TD
    Root["app.rs root"] --> Toolbar["toolbar (open folder / save / pending changes / history / files / settings)"]
    Root --> Welcome["welcome (empty state when no save open)"]
    Root --> Workspace["workspace (when save loaded)"]
    Workspace --> DomainNav["domain_nav (tab buttons / view switcher)"]
    Workspace --> Center["scrollable content viewport"]
    Center --> Router["active view & tab router"]
    Router --> Units["views/units"]
    Router --> Convoy["views/convoy"]
    Router --> Economy["views/economy"]
    Router --> Supports["views/supports"]
    Router --> Flags["views/flags"]
    Router --> Files["views/files (file registry & metadata viewer)"]
    Router --> Pending["views/pending_changes (scoped discard & diffs)"]
    Router --> History["views/history (catalog, diff compare, restore, export, notes)"]
    Router --> Recovery["views/recovery (uncommitted transaction crash resolution)"]
    Root --> Status["status_bar (anchored at bottom)"]
    Units & Convoy & Economy & Supports & Flags & Files & Pending & History & Recovery --> UiKit["ui/ component kit (Button, Card, Badge, Input)"]
```

Platform rendering is provided by the NSH backend crates: AppKit/Metal on macOS,
Win32/Direct2D on Windows, and GTK4/Cairo/Pango/GStreamer on Linux. The GUI contains no WebView,
Electron, or C-FFI bridge; it calls `fefw-core` in process.

The shell provides folder loading, slot navigation, Save All with per-file replacement and a recovery journal, view switching (Studio/Files/Changes/History/Recovery),
settings, and an informative welcome state. The five editor panes read the active save and use a
mixture of application commands and direct aggregate operations as described above.
Reactive updates depend on each pane's subscribed signals; the presence of a domain
mutation does not by itself notify every pane or shell signal.

## Source files (`crates/fefw-ui/`)

| File / Directory | Contents |
| :--- | :--- |
| `assets/icons/*.svg` | Vector SVG assets (`gear`, `folder`, `swords`, `monitor`, `sun`, `moon`, `shield`) |
| `locales/*.yml` | Runtime UI translation packs (`en-US`, `zh-CN`, `ja-JP`, ...) |
| `src/main.rs` | platform entry point (`run_app`) with dual logging (console + file) and backup path init |
| `src/lib.rs` | presentation library root declaring modules and public re-exports |
| `src/paths.rs` | `AppPaths` dedicated directory resolution (`app_dir`, `logs_dir`, `log_file`, `backups_dir`, `config_file`) |
| `src/config.rs` | `AppConfig` fields and selected-path persistence (`last_game_folder`, `last_save_file`); runtime locale/theme changes are not wired to persistence |
| `src/app.rs` | root layout, shell-owned signals (including per-file roster query and name sort plus convoy/flag/support table view state restored by `restore_table_view`), active view and tab routing, and overlays |
| `src/state/mod.rs` | state module definitions and unified re-exports |
| `src/state/workspace.rs` | `AppState`, document and stable-record numeric batch submission, unit-index-to-record resolution, flag display name resolution and mutation intents, legacy domain commands, language & theme preferences, and slot navigation |
| `src/state/operations.rs` | `WorkspaceCoordinator` sequential orchestrator for workspace open, intent dispatch, transactional save, version restore, and export; successful save paths reconcile the legacy dirty flag |
| `src/state/drafts.rs` | `DraftTable`, `FieldDraft`, in-flight input tracking and validation |
| `src/state/navigation.rs` | `NavigationState`, `ActiveView`, `Tab`, and `DocumentViewState` per-file anchor tracking |
| `src/state/history.rs` | history navigation, `NoteEditSession` identities and generations, fixed annotation requests, worker mailboxes, conflict/retry state, catalog revisions, and explicit note completion |
| `src/theme.rs` | `ThemeMode` (System/Light/Dark), semantic design tokens & dual-appearance palette ([`AdaptiveColor`]) |
| `src/i18n/mod.rs` | UI i18n module exports (`UiI18n`, `LocaleMeta`, `LocaleBundle`) |
| `src/i18n/engine.rs` | `UiI18n` runtime locale discovery, lazy per-language loading, strict No-Fallback |
| `src/i18n/bundle.rs` | `LocaleMeta` / `LocaleBundle`, `_meta.catalog` mapping |
| `src/i18n/locator.rs` | `UiLocaleLocator` dynamic resolution for UI locale directories |
| `src/i18n/error.rs` | `I18nError` definitions |
| `src/ui/mod.rs` | reusable styled component kit exports |
| `src/ui/badge.rs` | status and category `ui_badge` indicators |
| `src/ui/button.rs` | typed `ButtonElement` wrapper with size/variant styling, pressed backgrounds, visible focus, and disabled styling; callers bind native disabled state. `ui_unfocusable_icon_button` gives the new-record dialog a Ghost header close that keeps the dialog's Tab order at search -> Cancel -> Add |
| `src/ui/card.rs` | structured `card_panel` container with headers |
| `src/ui/data_table.rs` | generic high-density paginated & scrollable `DataTable` component |
| `src/ui/dialog.rs` | existing confirmation overlay with dynamic props, plus native `editor_dialog` with owner-controlled dismissal and reduced-motion presentation; generic `confirm_dialog` binds its own consuming Escape with native `close_on_escape` off |
| `src/ui/directory_dialog.rs` | accessible in-app directory chooser shared by folder and export workflows; binds its own consuming Escape (native default off) so the app-level numeric-draft hook cannot swallow dismissal |
| `src/ui/filter_pills.rs` | reusable `category_filter_bar` component built with NSH segmented controls |
| `src/ui/icons.rs` | declarative macro loader (`define_svg_icons!`) for clean SVG icons |
| `src/ui/input.rs` | reactive single-line `text_input` (also `text_input_with_edit` to report edits to a caller listener), `search_input_box` (also `search_input_box_auto_focus`, which focuses its inner field on first layout for inline pickers), and native multiline `text_area` with newline submission, caret/selection styling, and no input truncation |
| `src/ui/language_switcher.rs` | supported UI localization definitions (`AVAILABLE_LOCALES`) |
| `src/ui/number_input.rs` | bounded two-way numeric input (`ui_number_input`) as an explicit horizontal decrease/value/increase combination with a `min–max` hint, field-specific stepper accessible names, a compact dense-grid variant that reveals the range only for invalid drafts, an outline focus ring that leaves the warning border visible, boundary- and invalid-draft-disabled steppers, an Enter-only non-destructive draft lifecycle, out-of-range draft retention, optional draft callbacks, a seedable initial draft so a record can restore uncommitted text from the shared `DraftTable`, a preset reset token that re-reads the committed value without rebuilding the surrounding table, and a boolean commit contract that rewrites rejected text back into the draft table and restores the last committed value signal instead of dropping the edit, a focus-scoped, owner-cleaned registration (with an app generation guard) consumed by the app's single Escape hook to cancel the focused field's draft, an optional external ref to the inner text input plus an opt-in select-on-focus mode so a dialog can focus and select the field when it opens, and an opt-in pointer-only mode that keeps the steppers clickable but out of the keyboard focus order |
| `src/ui/format.rs` | locale-independent digit grouping (`format_integer`) shared by range hints and preset labels, with its own unit test |
| `src/ui/segmented.rs` | segmented control (`segmented_container`, `segmented_item`) eliminating `BORDER_FOCUS` misuse |
| `src/ui/settings_dialog.rs` | modal settings dialog with segmented theme & language pickers, static `GITHUB_REPO_URL`, and native `open_url`; binds its own consuming Escape (native default off) and the toolbar restores focus to the Settings trigger |
| `src/ui/theme_switcher.rs` | supported appearance theme options (`AVAILABLE_THEMES`) |
| `src/components/toolbar.rs` | workspace folder operations, slot navigation, file revision tracking, view switcher (Studio/Files/Changes/History/Recovery) whose Changes count reads a shared pending-change projection (workspace domain diffs + active-file drafts) refreshed on domain edits, draft changes, file switches and dirty changes, save all, dirty indicator, close confirm dialog guard, and settings launcher; restores focus to the Settings and Open Folder triggers after their overlays close |
| `src/components/mod.rs` | layout and action component exports |
| `src/components/workspace_shell.rs` | main workbench viewport coordinating active views, center content, inline domain navigation, and file revision updates |
| `src/components/welcome.rs` | empty state with reactive i18n, vector folder icon, open game folder action, and updated safety & version guarantees |
| `src/components/domain_nav.rs` | dynamic i18n tab buttons and active selection styling |
| `src/components/status_bar.rs` | bottom-anchored latest-operation status and file path strip |
| `src/views/mod.rs` | view exports and active pane rendering |
| `src/views/units/` | Master-Detail units studio: `mod` composes a dense two-column inspector (identity strip, stats, masteries, arts & skills, carried items) that shows every area at 1280×840 without page scrolling; `roster_list` puts add/delete above the scrolling roster, marks the current row with a badge and selected accessibility state, explains when the inspected record is hidden by the current filter and offers a one-click Clear filter that also reveals the inspected row, moves the selection with Up/Down/Home/End while its search is focused, pages it with Page Up/Down by a step measured from the roster viewport and row height (clamped at the first/last visible row), and reveals the moved row (the binding mounts only for that focus, so dialogs opened later keep their own keys), reveals a newly created row inside the roster scroll view, offers an explicit multi-select mode keyed by stable record identity (row checkboxes, the header count swapped in place for a live selected count, the lifecycle action row swapped in place for batch-edit/clear/delete-the-inspected-row (its label names that row) so the roster does not shift, keeps that chrome mounted but disabled while a roster modal is open (focus returns to the batch delete trigger after its confirmation), and a Level-only batch dialog that focuses and requests selection of its Level input on open (native first-keystroke replacement unverified) and previews the target value, and traps Tab/Shift+Tab among Level, Cancel, and Apply so focus cannot escape to the background roster (the batch dialog's steppers are explicitly non-focusable pointer accelerators), publishes one stable-record numeric edit per selected record, clears each applied record's stale Level draft, refreshes the rendered row levels, keeps the mode after a successful batch, clears the selection on search or record-count-changing roster mutations (same-count batch revisions retain a failed subset), keeps the multi-select chrome out of the Tab order while a roster modal or the advanced layer is open, and relies on the `file_revision`-keyed pane rebuild to reset selection when the active save file changes), and returns focus to the add/delete trigger after its dialog closes, with dialogs binding Escape explicitly (and native close_on_escape off, so one path dismisses) because the app-level numeric-draft Escape hook consumes the key; the roster query and name sort are app-root-owned and stored per file id so tab switches preserve them and file switches restore each file's own query and order (folder open clears the maps), the order control is a compact two-pill segmented control in the search row showing the current order, and name order is stable so editing a level or HP never moves the row under the pointer, the checked row is revealed once after the remounted roster's first layout, and the roster's exact scroll offset is stored per file id so a return lands where the user left (applied once from the scroll view's layout, one frame later because an offset set during layout is overwritten by that pass, and dropped if the user scrolled in between), and stale roster search key handlers use `try_get`/`try_set` so they cannot write disposed signals; `unit_overview` also opens a read-only “Advanced Info” layer with raw PID/class IDs, record byte range/flags, progress bytes, and list counts/ranges, keeping that background trigger out of roster dialogs’ Tab loops; `new_unit` is the modal new-record flow that lists only playable cast members not already present in the file (derived from the language-free support topology), offers only native class identifiers (derived Latin aliases have no save-format meaning), states the blank baseline before publishing one `EditIntent::CreateUnit`, supports Up/Down highlight with Return selection and scroll-follow in both choice lists, and keeps rows out of the Tab order so keyboard focus moves search -> Cancel -> Add; stable-record Level/EXP/HP controls in `unit_overview` and stable-record nine-stat batches in `unit_stats`, both of which persist uncommitted numeric draft text in `DraftTable` keyed by file, stable record identity, and field so switching records restores it, with draft rows and explicit discard in `views/pending_changes.rs`; stable-record existing-entry mastery batches in `unit_masteries`, which also persists per-entry mastery drafts and resets their live inputs after `MAX`/`Max All`, and stable-pair support point drafts in `supports`, reset through the number input's `reset_token`; `unit_skills` lists combat arts and passive skill lists with an inline replacement picker for one existing entry through `AppState::set_unit_skill`: it focuses its search field on open, filters on each keystroke without rebuilding the search field, lists short named rows by default, matches names and hex ids, flattens/truncates description-like catalog strings, keeps the result list in a bounded scroll with unfocusable pointer/highlight rows (no per-row Tab stops; the highlighted row is the accessibility-selected item), and restores focus to that entry's Change button after applying or cancelling; the legacy aggregate path in inventory |
| `src/views/convoy.rs` | 1,329-slot storage warehouse with dynamic reactive updates, Nucleo search, category filters, occupied-slot quantity batches, per-file quantity drafts keyed by stable slot, pending rows labelled by slot/item, live Max All reset tokens, clear/repair draft cleanup with row-map resynchronization, and separate legacy structural repair/clear paths; query, category index, page, rows-per-page, and the table's own slot/name order are app-root per-file state so tab and file switches restore each file's table position; the warehouse's name order lists occupied slots first so empty slots never fill the first page, query edits and category changes reset to page 1 |
| `src/views/flags.rs` | dynamic event flag explorer decoupled from hardcoded strings, with catalog-driven `FlagCategory` filters, reactive state toggles routing through `WorkspaceSession` edit intents, and Nucleo search; query, category, page, rows-per-page, and order are app-root per-file table state (shared `restore_table_view` helper); the flag registry orders by hash ascending or by value (set flags first, then descending, ties by hash), so tab/file switches restore the table and query edits reset to page 1 |
| `src/views/economy.rs` | treasury & game settings with draft-aware numeric inputs, atomic max-all currency submission, per-field reset tokens so currency presets and Set Max clear mounted drafts, with dirty re-evaluation after draft removal, validated difficulty/mode/playthrough edits through `WorkspaceSession`, and shared dirty-state feedback |
| `src/views/supports.rs` | paginated relationships found in the active save using catalog-known support hashes; query, rank filter, page, rows-per-page, and order are app-root per-file table state restored by the shared `restore_table_view` helper; the order is the table's default pair order or points descending (stable, ties keep the default order) while the pair hash stays the row identity, with query edits resetting to page 1; point/rank display, per-pair Max/Reset actions, conversation status, and batch point/unlock commands; point edits persist per-file drafts keyed by the stable pair hash, pending rows show the localized bond title, and presets clear the affected drafts while per-row reset tokens refresh only the target input |
| `src/views/files/` | dynamic workspace file registry (`list.rs`), raw content preview (`content.rs`), strict root `Global` metadata exclusion |
| `src/views/pending_changes.rs` | workspace-wide pending diff viewer grouped by file, scoped discard buttons (field/document/workspace) |
| `src/views/history/` | version catalog with reactive recycle-bin scope and operation refresh (`list.rs`), whose filter text and newest/oldest order are app-root signals restored after a tab switch (the catalog belongs to the folder, so they survive file switches and reset when another folder opens) and whose filter field carries an accessible label, comparison (`compare.rs`), restore preview (`restore.rs`), export (`export.rs`), persistent multiline note editor with IME, single-flight save, explicit conflict/retry/Done/Cancel and return focus (`note.rs`), permanent purge & GC (`cleanup.rs`) |
| `src/views/recovery.rs` | dual-authority uncommitted transaction resolution and crash recovery inspector |
| `tests/headless_editor_workflows.rs` | headless end-to-end studio workflows, navigation, selection, and multi-select |
| `tests/headless_history_workflows.rs` | headless version history catalog, recycle bin, restore, and diff workflows |
| `tests/headless_layout_and_locale.rs` | headless 800pt compact layout constraints and locale switching verification |
| `tests/headless_pending_changes_workflows.rs` | headless pending changes diff and scoped discard interaction tests |
| `tests/headless_ui_workflows.rs` | headless toolbar, slot navigation, and view switching tests |
| `tests/headless_workspace_workflows.rs` | headless workspace session, dirty tracking, and folder open/close |
| `tests/history_note_lifecycle.rs` | note-session event-order and receipt-isolation tests plus worker/repository tests using empty synthetic history metadata; these do not drive a native window |
| `tests/locale_contract.rs` | strict locale translation parity and format parameter contract verification |
| `tests/support/mod.rs` | shared headless test harness and app scaffolding |
| `tests/ui_redesign_tests.rs` | redesign layout stability, WCAG AAA token contrast, and component styling |
| `tests/ui_fixture_export.rs` | opt-in export of the synthetic workspace fixture (`FEFW_EXPORT_UI_FIXTURE`) for screen-by-screen manual review |
| `src/ui/segmented.rs` | segmented control, navigation pills (`nav_pill`), and campaign choice chips (`choice_chip`) |
| `src/ui/list_item.rs` | selectable master-list rows (`ui_selectable_row`) with selection, hover, focus, and accessible name |
| `tests/workspace_numeric_edits.rs` | synthetic-save adapter regression for atomic economy/settings, convoy-quantity and stable-record unit publication, precise pending keys, dirty-state reconciliation, save, and persisted read-back |
