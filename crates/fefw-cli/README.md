# fefw-cli — `fefw-editor`

Headless command-line adapter for inspecting and repairing one save file through the shared
save engine and catalog bridge. The binary is named `fefw-editor`.

## Build & run

From the workspace root:

```bash
cargo build -p fefw-cli
cargo run -p fefw-cli -- <COMMAND> [ARGS]
```

The compiled binary is `target/debug/fefw-editor` (or `target/release/fefw-editor`).
`fefw-editor --help` lists all commands. `fefw-editor <COMMAND> --help` shows per-command
usage.

## Commands

| Command | Purpose |
| :--- | :--- |
| `inspect <FILE>` | Print checksum status, game settings, currencies, the block table, catalog topology, and up to 15 units |
| `verify <FILE>` | Parse the slot, then check the header FNV-1a32 and payload FNV-1 32 checksums |
| `repair-convoy <FILE>` | Salvage the convoy grid and replace the slot atomically using a one-time `.bak` guard |
| `locales` | List discovered `data/<lang>/catalog.rkyv` game catalog candidates |

`locales` lists game catalog archive paths by file presence under the `fefw-assets` data
directory resolved by `AssetLocator`, including the `FEFW_DATA_DIR` override. The listing
is sorted by language and skips `common`. An empty listing exits `1`.

Help and version requests exit with code `0`. Invalid arguments exit with code `2`,
and runtime failures exit with code `1`.

`<FILE>` is a save slot path such as `Auto` or `Chapter_Ism_0_2`. The CLI works on the given
file only: workspace discovery, version history, and the save transaction are desktop-app
features and are not part of this binary.

## Examples

```bash
fefw-editor inspect /path/to/save/Auto
fefw-editor verify /path/to/save/Auto
fefw-editor locales
```

## Safety & current behavior

- `inspect`, `verify`, and `locales` are read-only.
- `inspect` loads the English game catalog before reporting units, including for an empty
  roster, and prints the topology produced by the shared catalog bridge (the same projection
  the desktop application uses). A catalog error can leave a partial report on standard
  output.
- `verify` parses the block table and AST before checking the two outer container
  checksums. A load failure or a checksum mismatch exits `1`.
- `repair-convoy <FILE>` calls `SaveFile::repair_convoy`, which locates the convoy node
  only inside `Transporter` (preferring a unique full-layout node, then a unique damaged
  candidate) and errors on a missing or ambiguous match. It splices the rebuilt 1,329-slot body,
  re-parses the AST and block table, and writes via `<FILE>.<pid>.<sequence>.tmp` and
  rename. A report-write failure *after* replacement exits `1` with
  `RepairReportAfterCommit`, stating that the target was saved and why printing failed, so
  callers must not retry the write blindly. `verify` performs a separate checksum check.
- The one-time backup defaults to `<FILE>.bak`. An external `FEFW_BACKUP_DIR` writes each
  slot into a per-source-directory subdirectory (keyed by the normalized parent path) under
  its original `<slot_name>.bak`, so slots with the same filename no longer collide. If
  directory creation fails, the backup path falls back to the slot's directory.

## Architecture

This crate is a presentation adapter. Integration tests exercise command behavior through
the `fefw_cli` library target and the `fefw-editor` binary. `src/main.rs` initializes
tracing, parses arguments, runs the command, and maps errors to the runtime failure exit
code. See the [architecture document map](../../docs/architecture/ARCHITECTURE.md#document-and-ownership-map)
for the CLI adapter's dependencies and call paths.
