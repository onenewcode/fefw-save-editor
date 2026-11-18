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
- **Workspace history**: dynamic managed-file capture excluding root `Global` content,
  scoped discard, a pure-Rust redb version catalog with SHA-256 content addressing,
  marker-based save rollback with one-time `.bak` backups, and clean native export
  packages. Saves replace files individually; complete interaction and failure-path
  acceptance is still in progress.
- **Localization**: runtime-discovered `locales/` packs with lazy per-language loading;
  add a YAML or JSON pack and restart without recompiling, and keep entity catalogs
  partitioned by language.

## Workspace

| Crate | Purpose |
| :--- | :--- |
| `crates/fefw-core` | Domain aggregates, application commands, and binary save engine |
| `crates/fefw-assets` | Language-free topology and on-demand localized game catalogs |
| `crates/fefw-ui` | Longbridge NSH desktop application |
| `crates/fefw-cli` | `fefw-editor` command-line inspector and repair tool |
| `crates/fefw-extractor` | RomFS/MSBT asset extractor and `data` release tooling (`pack`, `verify`, `fetch`, `upload`) |

## Run

The generated game catalog (`crates/fefw-assets/data/`) is not tracked by Git. It ships as the
`fefw-assets-data.tar.zst` GitHub Release asset and `crates/fefw-assets/build.rs` fails the
build without it, so fetch it once per checkout:

```bash
tools/fetch_data.sh
```

From the repository root:

```bash
cargo run -p fefw-ui
cargo run -p fefw-cli -- detect
cargo run -p fefw-cli -- verify /path/to/save/Auto
cargo run -p fefw-extractor -- extract --rom /path/to/romfs --out crates/fefw-assets/data
FEFW_APP_DIR="$(mktemp -d)" cargo test --workspace
```

Point `FEFW_APP_DIR` at a disposable directory for local tests. The UI configuration test writes
`config.json` there. On Windows, set the same variable to a temporary directory before running Cargo.

The desktop app targets macOS, Windows, and Linux (on Linux, `fefw-ui` requires GTK 4 and GStreamer: `sudo apt install libgtk-4-dev libgstreamer1.0-dev libgstreamer-plugins-base1.0-dev` on Debian/Ubuntu). Workspace tests cover the existing engine and adapters. The desktop panes read loaded save data and expose editing controls; platform targets and passing unit tests do not establish complete UI workflow coverage.

## Development

### AI Tooling & Skills

This repository supports semantic code analysis and Agent Skills for AI-assisted development:

- **Code Graph Navigation**: Semantic exploration is configured via Codegraph (`.codegraph/` and codegraph MCP) for precise cross-crate symbol search, caller/callee graphs, and references.

## Documentation

- [Design system](DESIGN.md) — theme tokens, styled components, interaction states, and motion inventory
- [Architecture](docs/architecture/ARCHITECTURE.md) — layering, source-tree map, dependency boundaries
- [Save format](docs/architecture/save-format.md) — binary container layout, hashing, and domain schemas
- [CLI adapter](docs/architecture/cli.md) — `fefw-editor` commands and dependency boundary
- [Asset extractor](crates/fefw-extractor/README.md) — RomFS/MSBT extraction guide

## License

MIT. See [LICENSE](LICENSE).
