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
- `HistoryViewState` (`state/history.rs`) manages version catalog navigation, search filtering, display-number sorting, batch version selection for trash/restore operations, diff comparisons, restore previews, export targets, and independent note-edit sessions. A note session keeps the workspace/version target, raw text and IME preedit, input generations, saved baseline, and one fixed save request. Annotation writes run on a worker with a separate history connection; the response mailbox lives in history state so unmounting a view does not cancel or lose the result. Matching responses update the saved baseline without replacing later input. Failure retains the original request for an identical retry; conflicts require an explicit choice. Done and Cancel are separate from saving.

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
    Workspace --> Sidebar["sidebar (tab buttons / view switcher)"]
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
| `src/paths.rs` | `AppPaths` dedicated directory resolution (`app_dir`, `logs_dir`, `log_file`, `backups_dir`, `config_file`) |
| `src/config.rs` | `AppConfig` fields and selected-path persistence (`last_game_folder`, `last_save_file`); runtime locale/theme changes are not wired to persistence |
| `src/app.rs` | root layout, shell-owned signals, active view and tab routing, and overlays |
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
| `src/ui/button.rs` | typed `ButtonElement` wrapper with size/variant styling, pressed backgrounds, visible focus, and disabled styling; callers bind native disabled state |
| `src/ui/card.rs` | structured `card_panel` container with headers |
| `src/ui/data_table.rs` | generic high-density paginated & scrollable `DataTable` component |
| `src/ui/dialog.rs` | existing confirmation overlay with dynamic props, plus native `editor_dialog` with owner-controlled dismissal and reduced-motion presentation |
| `src/ui/filter_pills.rs` | reusable `category_filter_bar` component built with NSH segmented controls |
| `src/ui/icons.rs` | declarative macro loader (`define_svg_icons!`) for clean SVG icons |
| `src/ui/input.rs` | reactive `search_input_box` and native multiline `text_area` with newline submission, caret/selection styling, and no input truncation |
| `src/ui/language_switcher.rs` | supported UI localization definitions (`AVAILABLE_LOCALES`) |
| `src/ui/number_input.rs` | bounded two-way numeric input (`ui_number_input`) as an explicit horizontal decrease/value/increase combination with a `min–max` hint, field-specific stepper accessible names, a compact dense-grid variant that reveals the range only for invalid drafts, an outline focus ring that leaves the warning border visible, boundary- and invalid-draft-disabled steppers, an Enter-only non-destructive draft lifecycle, out-of-range draft retention, optional draft callbacks, a seedable initial draft so a record can restore uncommitted text from the shared `DraftTable`, a preset reset token that re-reads the committed value without rebuilding the surrounding table, and a boolean commit contract that rewrites rejected text back into the draft table and restores the last committed value signal instead of dropping the edit, and a focus-scoped, owner-cleaned registration (with an app generation guard) consumed by the app's single Escape hook to cancel the focused field's draft |
| `src/ui/format.rs` | locale-independent digit grouping (`format_integer`) shared by range hints and preset labels, with its own unit test |
| `src/ui/segmented.rs` | segmented control (`segmented_container`, `segmented_item`) eliminating `BORDER_FOCUS` misuse |
| `src/ui/settings_dialog.rs` | modal settings dialog with segmented theme & language pickers, static `GITHUB_REPO_URL`, and native `open_url` |
| `src/ui/theme_switcher.rs` | supported appearance theme options (`AVAILABLE_THEMES`) |
| `src/components/toolbar.rs` | workspace folder operations, slot navigation, file revision tracking, view switcher (Studio/Files/Changes/History/Recovery) whose Changes count reads a shared pending-change projection (workspace domain diffs + active-file drafts) refreshed on domain edits, draft changes, file switches and dirty changes, save all, dirty indicator, close confirm dialog guard, and settings launcher |
| `src/components/workspace_shell.rs` | main workbench viewport coordinating active views, center content, responsive sidebars, and file revision updates |
| `src/components/welcome.rs` | empty state with reactive i18n, vector folder icon, open game folder action, and updated safety & version guarantees |
| `src/components/sidebar.rs` | dynamic i18n tab buttons and active selection styling |
| `src/components/status_bar.rs` | bottom-anchored latest-operation status and file path strip |
| `src/views/units/` | Master-Detail units studio: `mod` composes a dense two-column inspector (identity strip, stats, masteries, arts & skills, carried items) that shows every area at 1280×840 without page scrolling; `roster_list` puts add/delete above the scrolling roster and marks the current row with a badge; `new_unit` is the modal new-record flow that lists only playable cast members not already present in the file (derived from the language-free support topology), offers only native class identifiers (derived Latin aliases have no save-format meaning), and states the blank baseline before publishing one `EditIntent::CreateUnit`; stable-record Level/EXP/HP controls in `unit_overview` and stable-record nine-stat batches in `unit_stats`, both of which persist uncommitted numeric draft text in `DraftTable` keyed by file, stable record identity, and field so switching records restores it, with draft rows and explicit discard in `views/pending_changes.rs`; stable-record existing-entry mastery batches in `unit_masteries`, which also persists per-entry mastery drafts and resets their live inputs after `MAX`/`Max All`, and stable-pair support point drafts in `supports`, reset through the number input's `reset_token`; `unit_skills` lists combat arts and passive skill lists with an inline replacement picker for one existing entry through `AppState::set_unit_skill`: it filters on each keystroke without rebuilding the search field, lists short named rows by default, matches names and hex ids, flattens/truncates description-like catalog strings, and keeps the result list in a bounded scroll; the legacy aggregate path in inventory |
| `src/views/convoy.rs` | 1,329-slot storage warehouse with dynamic reactive updates, Nucleo search, category filters, occupied-slot quantity batches, per-file quantity drafts keyed by stable slot, pending rows labelled by slot/item, live Max All reset tokens, clear/repair draft cleanup with row-map resynchronization, and separate legacy structural repair/clear paths |
| `src/views/flags.rs` | dynamic event flag explorer decoupled from hardcoded strings, with catalog-driven `FlagCategory` filters, reactive state toggles routing through `WorkspaceSession` edit intents, and Nucleo search |
| `src/views/economy.rs` | treasury & game settings with draft-aware numeric inputs, atomic max-all currency submission, per-field reset tokens so currency presets and Set Max clear mounted drafts, with dirty re-evaluation after draft removal, validated difficulty/mode/playthrough edits through `WorkspaceSession`, and shared dirty-state feedback |
| `src/views/supports.rs` | paginated relationships found in the active save using catalog-known support hashes; point/rank display, per-pair Max/Reset actions, conversation status, and batch point/unlock commands; point edits persist per-file drafts keyed by the stable pair hash, pending rows show the localized bond title, and presets clear the affected drafts while per-row reset tokens refresh only the target input |
| `src/views/files/` | dynamic workspace file registry (`list.rs`), raw content preview (`content.rs`), strict root `Global` metadata exclusion |
| `src/views/pending_changes.rs` | workspace-wide pending diff viewer grouped by file, scoped discard buttons (field/document/workspace) |
| `src/views/history/` | version catalog with reactive recycle-bin scope and operation refresh (`list.rs`), comparison (`compare.rs`), restore preview (`restore.rs`), export (`export.rs`), persistent multiline note editor with IME, single-flight save, explicit conflict/retry/Done/Cancel and return focus (`note.rs`), permanent purge & GC (`cleanup.rs`) |
| `src/views/recovery.rs` | dual-authority uncommitted transaction resolution and crash recovery inspector |
| `tests/history_note_lifecycle.rs` | note-session event-order and receipt-isolation tests plus worker/repository tests using empty synthetic history metadata; these do not drive a native window |
| `tests/workspace_numeric_edits.rs` | synthetic-save adapter regression for atomic economy/settings, convoy-quantity and stable-record unit publication, precise pending keys, dirty-state reconciliation, save, and persisted read-back |
