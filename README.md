# FEFW Save Editor

[ **English** ](README.md) | [ **简体中文** ](README_zh.md)

> A native save editor for *Fire Emblem: Fortune's Weave* on Nintendo Switch,
> built with Rust 2024 and [Longbridge NSH](https://github.com/longbridge/nsh).

FEFW Save Editor reads, inspects, and edits save slots from Switch hardware and the
Eden, Ryujinx, and Yuzu emulators. It is a Rust reimplementation of the format and
editing logic used by a legacy Python editor, organized as a headless core library with
three adapters: a desktop app, a command-line tool, and a RomFS asset extractor.

## Features

- **Save integrity**: parses the `0xCDEFBCDD` container and its 24-bit biased pointer
  AST, verifies header FNV-1a32 and payload FNV-1 32 checksums, and recomputes embedded
  sub-save hashes on write.
- **Unit editing**: 9 gained stats, level/EXP, HP, class, weapon masteries, class list,
  carried items and skill lists; clone, create, and remove units; JSON build presets.
- **Convoy warehouse**: fixed 1,329-slot grid with deposit, withdraw, item/quantity
  edits, and salvage-and-repair for misaligned slots.
- **Supports and flags**: 12-byte support point entries, C/B/A/S conversation flags, and
  5-byte narrow / 9-byte wide flag maps with automatic promotion.
- **Economy and settings**: gold, renown, karma, difficulty, mode, and playthrough.
- **Batch and search**: multi-slot synchronization of currencies, settings, convoy, and
  units; Nucleo fuzzy search across units, items, and ~50,098 catalogued flags.
- **Safety**: bounded command/memento undo-redo, pre-save diff review, atomic
  `.tmp` + rename writes, a one-time `.bak` guard, and `_snapshots/` history.
- **Localization**: runtime-discovered `locales/` packs with lazy per-language loading;
  add a YAML or JSON pack and restart without recompiling, and keep entity catalogs
  partitioned by language.

## Workspace

| Crate | Purpose |
| :--- | :--- |
| `crates/fefw-core` | Domain aggregates, application commands, binary engine, and embedded catalogs |
| `crates/fefw-ui` | Longbridge NSH desktop application |
| `crates/fefw-cli` | `fefw-editor` command-line inspector and repair tool |
| `crates/fefw-extractor` | RomFS/MSBT to YAML asset extractor |

## Run

From the repository root:

```bash
cargo run -p fefw-ui
cargo run -p fefw-cli -- detect
cargo run -p fefw-cli -- verify /path/to/save/Auto
cargo run -p fefw-extractor -- extract --rom /path/to/romfs --out crates/fefw-core/data
cargo test --workspace
```

The desktop app supports macOS, Windows, and Linux (on Linux, `fefw-ui` requires GTK 4 and GStreamer: `sudo apt install libgtk-4-dev libgstreamer1.0-dev libgstreamer-plugins-base1.0-dev` on Debian/Ubuntu). The core engine is implemented and
tested (29 tests); the desktop view panes are still a scaffold rendering placeholder
data. See the [feature catalog](docs/features/FEATURES.md) for status.

## Development

### AI Tooling & Skills

This repository supports semantic code analysis and Agent Skills for AI-assisted development:

- **Code Graph Navigation**: Semantic exploration is configured via Codegraph (`.codegraph/` and codegraph MCP) for precise cross-crate symbol search, caller/callee graphs, and references.

## Documentation

- [Architecture](docs/architecture/ARCHITECTURE.md) — layering, source-tree map, infrastructure
- [Save format](docs/save-format/SAVE_FORMAT.md) — binary fields and 38 mutation operations
- [Features](docs/features/FEATURES.md) — feature catalog and implementation status
- [Acceptance](docs/acceptance/ACCEPTANCE.md) — test and QA criteria
- [CLI usage](crates/fefw-cli/README.md) — `fefw-editor` commands
- [Asset extractor](crates/fefw-extractor/README.md) — RomFS/MSBT extraction guide

## License

MIT. See [LICENSE](LICENSE).
