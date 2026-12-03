# Presentation

`fefw-ui` is the native NSH adapter for preferences, localization, navigation, drafts and rendering.
It composes application operations and shared controls. This document owns reactive state,
lifecycle, routing and window policy; Editor UI Components owns shared interaction conditions.

## Root and context ownership

The standalone app owns one native window and mounts the editor surface. Embedded hosts mount
the same surface inside their existing window. Startup-only `app_dir` and `catalog_dir` overrides
select isolated roots before state creation; later environment changes do not redirect that state.
The catalog override is retained across language changes.

The surface retains one `AppState`, installs theme/window policy and schedules last-folder loading
through the same root-owned worker path as explicit Open. Recovery, capture and history creation
run outside the surface constructor. Welcome remains mounted until open completion installs a
workspace; global overlays share the root lifetime.

| Context | Sole reactive responsibility |
| --- | --- |
| Workspace | Selected FileId, operation/workspace generations, folder/save/close state and the combined `WorkspaceStatus` projection |
| Navigation | Destination, details/history controls and each document's live table, roster, section and split signals |
| Drafts | Raw text, composition, validation and dirty/revision notifications, with file ownership and optional stable record identity |
| Preferences | Appearance, language, settings and roster width; divider completion persists rather than every drag frame |
| Feedback | Dismissible error region and transient toasts; one publication per operation, without a second status field |

`WorkspaceStatus` combines committed changes and drafts while keeping them distinct. It owns the
display count and dirty unit identities; `AppState` does not recompute a second projection. File
selection uses application documents by FileId without a duplicate slot registry or position state.
Selected-file projection borrows the active application document and uses bridged topology.

## Document and operation lifetime

Each document owns its navigation and table signals. File/domain switching selects those live
signals instead of copying them through restoration effects. Convoy and Supports use that state
directly without transient fallback selections or a second synchronization signal.

Workspace replacement clears the navigation registry and advances its generation; disposing the
old composition releases its document signals. The canvas routes by destination, file and workspace
generation, not locale or width, preserving mounted drafts through translation and resizing.
Review-location navigation overrides remembered sections/partitions and clears hiding filters.

The adapter borrows application state read-only. Operation methods and worker dispatch share an
exclusivity guard through result installation, preventing conflicting edits, discard and disk jobs.
Root-owned completions survive departure of the initiating view. Open and restore use one workspace
installation path; the reactive status observes the replacement session without a second refresh
coordinator. Application Layer owns the job and completion acceptance conditions.

Numeric-draft callbacks retain their mounting file and open-session identity. Switching files keeps
the original draft owner; replacing the workspace rejects callbacks from the previous application.
The shared controls own exact commit, rejection and keyboard behavior.

An embedded host can supply an `AppLifetimeGuard`, retained after state file/database handles and
through worker/result teardown. It keeps host storage alive after a window closes during work.
This resource-lifetime guard is separate from the operation-exclusivity guard.

## Application paths

Application paths are resolved once without creating directories. Writers create their own
configuration, history and log directories and report failures. `FEFW_APP_DIR` accepts native paths.
Platform defaults require absolute paths: Windows uses `APPDATA`, Linux uses `XDG_DATA_HOME`, then
platform home-directory fallbacks; the last fallback is `.fefw-save-editor` in the current directory.

Configuration is `<app_dir>/config.json`, history `<app_dir>/history/<workspace_id>/`, and standalone
logs `<app_dir>/logs/fefw-editor.log`. Entry point and surface share this resolver and recent-folder
persistence. Native paths are retained without lossy Unix conversion.

Standalone startup installs a non-blocking logger before the first frame at
`<app_dir>/logs/fefw-editor.log`. It rotates at 4 MiB and retains four archives; its worker flushes
buffered lines on normal exit. A non-blocking exclusive lock on the stable sibling
`fefw-editor.lock` protects the active file and rotations for the writer's lifetime. Another
instance using the same application directory falls back to stderr while the first writer owns
the lock. If the directory, lock or log cannot be created or opened, logging also falls back to
stderr and Settings shows the failure reason.

## Workbench and window policy

One 204pt sidebar retains slot selection/Open at the top and independently scrolling editing and
archive/audit navigation in the middle. Destinations are 36pt icon-and-text rows with selected
surface and leading accent. The canvas has a 44pt destination header.

Review and Save share a compact bottom row only while changes or drafts exist, above Settings.
A clean workspace reserves no commit row or repeated saved-status line. File Details opens from
its row in Files; selecting a protected/raw slot routes to full-page inspection. History, Files
and Changes remain direct destinations alongside the five editing domains.

Below 920pt, Units uses a compact roster selector; sidebar navigation and conditional commit controls
retain their positions. There is no second domain strip, desktop toolbar or bottom status bar.

Window placement starts at 1180×740 with an 800×600 minimum, fits monitor bounds and persists the
backend's normal placement/window mode. Notifications coalesce for 300ms, deduplicate against saved
placement and flush on close. Geometry still inside the backend's settle interval is unavailable.
Native title bars and supplied safe-area/title-bar insets use logical points.

Automatic close-on-press is disabled. Standalone and embedded close requests flush placement and
use the same unsaved-work confirmation. The visual host forwards requests from its own window,
avoiding a second native window around the Rust surface.

## Feature composition

| Area | Business-specific composition |
| --- | --- |
| Units | Stable-record virtual roster and native split; Profile & Stats, Inventory and Skills tabs. New roster width is 220pt; saved widths win. Stats columns follow measured width, inventory has six rows and Arts/Traits share space where possible. |
| Convoy | Topology-aware partitions, capacity summary and revision-bound plans. A 300pt docked inspector appears from 1160pt, leaving at least 600pt for the table; narrower windows use a Sheet. Secondary row actions use native menus. |
| Supports | Resizable virtual character/partner panes with per-file query, rank, order and scroll state. Highlight follows the filtered character. Uniformly unverified conversation stages use one compact summary; mixed/known stages retain their status/action grid. Variable heights keep reasons readable. |
| Flags | Reactive virtual rows, neutral categories, semantic state badges and metadata Popovers. The UI exposes executable directional boolean actions only where verified. |
| Resources | Currency and native campaign choices in a form capped at 680pt. Max-all is atomic and clears mounted drafts. Classic is an ordinary choice. |
| Changes | Virtual file groups and one scoped-discard confirmation path. Confirmation guards draft revisions as well as the application's discard preview; locating a draft routes to its owner. |
| History | Virtual catalog/comparison, native confirmations and selection-gated actions. Current and initial versions cannot be deleted in the UI; departed views tolerate worker completion. |
| Files | Managed/excluded registry and shared inspection. Integrity uses baseline hashes; block information uses working payload. File Details is a right Sheet that retains the Files destination, with bounded hex preview and eight-byte rows for narrow Sheets. |
| Welcome | Localized open action, safety text and up to five recent folders. Background summaries read metadata, not save contents. Native folder selection falls back to path entry. Failed/cancelled replacement retains the previous workspace and drafts. |

Game-facing names, accessible labels and review rows keep canonical keys and entity hashes internal,
using localized unknown labels or unit positions when needed. Actual catalog names remain intact.
File checksums and explicitly opened bytes are separate file diagnostics. Feature helper text uses
user-facing concepts rather than save-block/array names.

Typography uses 14pt/20pt for controls and primary data, 16pt/24pt for section headings, 18pt/28pt
for destination titles and 12pt/16pt for secondary metadata. Feature geometry uses shared spacing
utilities or named dimensions. Shared table geometry and theme conditions have one definition in
Editor UI Components.

## Implementation entry points

`crates/fefw-ui/src/app.rs` composes the app/surface; `paths.rs` resolves application paths;
`state/` owns reactive adapters, jobs and operation dispatch; `components/` owns shell composition; `views/` composes business areas.
`examples/ui_gallery.rs` mounts shared controls for development. Update navigation references and
ownership descriptions when these implementations move or split. Test methods and native evidence
limits are maintained in `docs/testing/`.
