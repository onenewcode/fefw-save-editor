# Architecture — Development Visual Host

`tools/ui-visual` is an independent, unpublished `fefw-visual` crate. The root Cargo workspace
excludes it, and its own empty `[workspace]` plus `Cargo.lock` isolates the NSH development host
dependencies. Neither root Cargo checks nor CI run the native screenshot scripts.

The TSX entry reads `host.params` once and mounts the exported `FefwVisualHost` inside one
explicit NSH Window. That host prepares a disposable fixture and mounts the production
`fefw_editor_surface`; the editor content is Rust and shared with the `FefwSaveEditorApp` root.
The TSX Window disables automatic close-on-press so the Rust surface handles unsaved-work
confirmation, and forwards each native close event through the `closeRequest` counter to the
production Rust close handler.
Declaring the window in TSX prevents NSH from adding an
implicit window around a Rust component that also opens one. NSH's official native driver supplies input,
settling and screenshots for the matching local desktop platform.

The `visual` suite's cold-start test opens the mixed host without a test-driven viewport or
appearance change and captures the first rendered frame. The other scripts use the shared
`openVisual` helper and resize before capturing. Each invocation selects one language/theme/window combination;
parameter names, defaults and runnable commands are maintained in the tool guides.

## Ownership and storage

Every fixture owns a `TempDir` containing `app/config.json`, workspace saves, and the history
store. The host supplies the app directory before `AppState::new_in` and last-session loading.
It provides `AppLifetimeGuard` as context so the editor and any in-flight workspace worker keep
the fixture alive until their database handles and results have been released. No fixture
changes process environment variables or reads the user's editor configuration.

`welcome` has no last workspace. `studio` constructs valid containers with units, inventories,
skills, masteries, convoy, supports, flags and economy, plus nested and read-only files and an
excluded root `Global`. `rich` saves three edits through `AppState`, creating a real initial
baseline and three committed versions. These saves begin clean; native scripts generate drafts
and unsaved changes through UI actions.

`copy:<path>` or `copy` with `saveDir` copies regular files and directories into the fixture.
Links and special files are rejected, including a source that contains the temporary destination.
The copied configuration is generated locally and cannot contain original recent-folder paths.
The editor opens only the copy; workspace backups and history remain inside the temporary tree.

`catalog` generates a two-unit save and independent schema-2 item/skill catalogs for `en`, `zh`
and `ja`. Its identities, source evidence, classifications and message tokens are synthetic.
The fixture passes a private `catalog_dir` before the production surface mounts; language
changes retain this root. Its native picker tests require no selectable production catalog
entries and exercise the production shared-control contract. Other fixtures keep their external
catalog path.

Studio/rich/copy catalog data remains external. Those fixtures use actual catalog identities and
bridged format capabilities without fabricating production metadata or bypassing command admission.

## Output isolation

The test runner reads only the named output, copy, language, theme, and size environment variables. Its screenshot helper
uses `FEFW_VISUAL_OUTPUT_DIR` or a fresh run below `tools/ui-visual/.cache/ui-snap/direct`. The same absolute output path reaches the
native host through `screenshotDir`. Before mounting a copied fixture, the host resolves existing
output ancestors and rejects source/output ancestry in either direction, including aliases
checked by file identity. Copy captures require an empty destination so pre-existing screenshot
symlinks or hard links cannot modify the original. The native host creates the validated output
directory before mounting the editor; the test scripts request no filesystem API grants. The test
runtime imports only official NSH modules, since native target runs do not link app-specific
Rust exports into the runner's VM.

Screenshot artifacts and `.nsh` build products are ignored by version control.

## Implementation entry points

`tools/ui-visual/src/lib.rs` mounts the native host; `src/fixture.rs` and `src/fixture_catalog.rs`
own disposable inputs; `src/output.rs` owns output/source separation. Native scripts live under
`tests/`. Update these references when source responsibilities move or split. The tool README owns
setup/command recipes; testing guides own the headless/native evidence boundary.
