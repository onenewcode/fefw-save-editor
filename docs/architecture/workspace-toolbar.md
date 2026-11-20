# Workspace toolbar

The NSH desktop shell separates directory commands from the active document's editing
context. It consumes application state; it introduces no dependencies into `fefw-core`.

## Source files

| Source | Responsibility |
| --- | --- |
| `crates/fefw-ui/src/components/toolbar.rs` | Persistent command bands, slot selection, view destinations, settings and folder triggers |
| `crates/fefw-ui/src/components/save_action.rs` | One asynchronous save path for the toolbar and Mod+S |
| `crates/fefw-ui/src/ui/workspace_controls.rs` | Styled NSH Button and Select composition, focus, hover and selected states |
| `crates/fefw-ui/src/state/workspace.rs` | Directory-wide `ToolbarSnapshot`, stable slot identities and draft count |
| `crates/fefw-ui/src/app.rs` | Root signal ownership, confirmed folder change and pane state reset after successful open |
| `crates/fefw-ui/src/views/pending_changes.rs` | Directory-wide review and discard of applied diffs and unsettled inputs |

## Layout and navigation

The first band identifies the directory and exposes Studio, Files and History, followed
by Changes, Save All and Settings. Save All exposes its directory scope and the platform-specific Mod+S shortcut in a tooltip. The native window title already identifies the product.
The second band identifies the current slot through a native Select, adjacent previous/next
commands, and the five editor domains. The command bands and content share a 16pt inset. Groups wrap at narrower windows without changing
the underlying state owner. An editor navigation action chooses a domain explicitly;
returning through Studio restores the selected domain.

Slot options use `FileId`, never a label or list index, as their values. Their labels show
drafts, applied changes or read-only capability. Selecting a domain-editable document opens
its editor; other managed files open their raw content. The current position is derived from
the selected identity. Switching a document retains its draft table and per-file view state.

## Projection and save scope

`ToolbarSnapshot` contains the directory-wide pending count, draft count and slot status
rows. `refresh_toolbar_snapshot` prepares this snapshot before publishing it. Count,
availability and option bindings read the snapshot and a separate i18n handle, so publishing
while `Stored<AppState>` is borrowed never re-enters that store.

Pending review includes drafts from every file and identifies their owning paths. Save All
requires every input to be confirmed or discarded. It saves all changed managed documents;
the active slot does not limit the save. Directory discard clears all drafts as well as diffs,
whereas document and field discard preserve unrelated changes.

The save action prepares the persistence job on the engine, executes disk/history work on a
blocking worker, and polls the result using the engine timer. While it runs the toolbar prevents
duplicate save and folder commands. Baseline handoff validates the captured session generation.
Failures preserve the pending work and report through the existing status strip.

## Folder transitions

A dirty directory requires the existing discard confirmation before opening the chooser.
Confirmation permits replacement; it does not immediately close the current session. Cancelling
the chooser or selecting an invalid path retains the session and drafts. Empty directories are rejected before publishing a baseline. Only successful open
installs the replacement session, clears its predecessor's drafts and resets per-file view state.
The confirmation copy describes delayed replacement rather than immediate close. Dialog dismissal returns focus to the trigger.
