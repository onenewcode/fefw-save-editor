# fefw-cli — `fefw-editor`

Headless command-line adapter for the FEFW Save Editor save engine. It depends on
`fefw-core` and `clap`, and contains no GUI code. The binary is named `fefw-editor`.

## Build & run

From the workspace root:

```bash
cargo build -p fefw-cli
cargo run -p fefw-cli -- <COMMAND> [ARGS]
```

The compiled binary is `target/debug/fefw-editor` (or `target/release/fefw-editor`).
`fefw-editor --help` lists all commands; `fefw-editor <COMMAND> --help` shows per-command
usage.

## Commands

| Command | Purpose |
| :--- | :--- |
| `detect` | List candidate emulator save roots (Eden / Ryujinx / Yuzu) and detected Fortune's Weave slot folders |
| `inspect <FILE>` | Print checksum status, game settings, currencies, the block table, and up to 15 units |
| `verify <FILE>` | Check the header FNV-1a32 and payload FNV-1 32 checksums; exits `1` on a mismatch |
| `repair-convoy <FILE>` | Salvage a misaligned `Transporter` grid and write the slot atomically with the one-time `.bak` guard |
| `locales` | List runtime-discovered UI locale packs and their `data/<lang>` mapping |

`locales` discovers packs from `locales/` next to the binary, the workspace
`crates/fefw-assets/locales/`, or `FEFW_LOCALES_DIR`.

`<FILE>` is a save slot path such as `Auto` or `Chapter_Ism_0_2`.

## Examples

```bash
fefw-editor detect
fefw-editor inspect /path/to/save/Auto
fefw-editor verify /path/to/save/Auto
fefw-editor locales
```

## Safety & current behavior

- `inspect`, `verify`, `detect`, and `locales` are read-only.
- `repair-convoy <FILE>` calls `SaveFile::repair_convoy`, which splices the rebuilt
  1,329-slot body into the payload and re-parses the AST and block table, then writes the
  slot atomically (one-time `<FILE>.bak`, `<FILE>.tmp` + rename).

## Architecture

This crate is a presentation adapter. `fefw-core` remains a pure library with no `clap`
dependency; see `docs/architecture/ARCHITECTURE.md` for the layering and source-tree map.
