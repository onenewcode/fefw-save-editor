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
  carried items and skill lists; create and remove units; JSON build presets.
- **Convoy warehouse**: the 1,329-slot grid split into regular instances (0–998) and
  fixed-home stacks (999–1328), with per-slot add/replace/adjust/clear; misaligned or
  extended-state slots are diagnosed and guarded instead of rewritten.
- **Supports and flags**: 12-byte support point entries, C/B/A/S conversation flags, and
  5-byte narrow / 9-byte wide flag maps with automatic promotion.
- **Economy and settings**: gold, renown, karma, difficulty, mode, and playthrough.
- **Batch and search**: file-local batch edits (unit levels, support points and
  conversations, held convoy stacks); Nucleo fuzzy search across units, items, and
  ~50,098 catalogued flags.
- **Workspace history**: dynamic managed-file capture excluding root `Global` content,
  scoped discard, a pure-Rust redb version catalog with SHA-256 content addressing,
  marker-based save rollback with one-time `.bak` backups, and clean native export
  packages. Saves replace files individually with recovery for interrupted transactions.
- **Localization**: runtime-discovered `locales/` packs with lazy per-language loading;
  add a YAML pack and restart without recompiling, and keep entity catalogs
  partitioned by language.

## Workspace

| Crate | Purpose |
| :--- | :--- |
| `crates/fefw-core` | Save-format engine: domain aggregates, binary codecs, and workspace identity vocabulary |
| `crates/fefw-assets` | Language-free topology and on-demand localized game catalogs |
| `crates/fefw-catalog-bridge` | Shared catalog-to-format rule conversion and save-observed convoy topology |
| `crates/fefw-ui` | Longbridge NSH desktop application |
| `crates/fefw-cli` | `fefw-editor` command-line inspector and repair tool |
| `crates/fefw-extractor` | RomFS/MSBT asset extractor and `data` release tooling (`pack`, `verify`, `fetch`, `upload`) |

## Run

The generated game catalog (`crates/fefw-assets/data/`) is not tracked by Git. It ships as the
`fefw-assets-data.tar.zst` asset in catalog releases, while application releases contain only the
desktop packages. `crates/fefw-assets/build.rs` fails the build without the catalog, so fetch it
once per checkout:

```bash
tools/fetch_data.sh
```

From the repository root:

```bash
cargo run -p fefw-ui
cargo run -p fefw-cli -- verify /path/to/save/Auto
cargo run -p fefw-extractor -- extract --rom /path/to/romfs --profile /path/to/verified-profile.json --out /path/to/catalog-staging
cargo test --workspace
cargo fmt --check
cargo clippy --all-targets -- -D warnings
```

Catalog extraction requires original resources and a source-pinned GameData layout profile;
it does not infer a production binary layout or repair `data-v1` automatically. The JSON
profile is extraction configuration, while generated catalogs remain `rkyv`. Legacy catalogs
still resolve display names but supply no item/skill insertion candidates until a catalog
with verified entity definitions is installed. See the [extractor guide](crates/fefw-extractor/README.md)
for the required inputs and staging workflow.

Tests create isolated temporary configuration and save directories. To run the desktop app
with separate preferences/history, set `FEFW_APP_DIR` to a disposable directory before launch.

The desktop app targets macOS, Windows, and Linux (on Linux, `fefw-ui` requires GTK 4.14 or later and GStreamer: `sudo apt install libgtk-4-dev libgstreamer1.0-dev libgstreamer-plugins-base1.0-dev` on Ubuntu 24.04 or a compatible distribution). Rust headless suites cover editor workflows, save/history failure paths, responsive geometry and virtual-list budgets. Native rendering is inspected separately with `tools/ui-visual` on the matching desktop platform.

## Development

### AI Tooling & Skills

This repository supports semantic code analysis and Agent Skills for AI-assisted development:

- **Code Graph Navigation**: Semantic exploration is configured via Codegraph (`.codegraph/` and codegraph MCP) for precise cross-crate symbol search, caller/callee graphs, and references.

## Documentation

- [Architecture](docs/architecture/ARCHITECTURE.md) — ownership, dependency boundaries, contracts, and save format
- [Asset extractor](crates/fefw-extractor/README.md) — RomFS/MSBT extraction guide
- [Testing](docs/testing/README.md) — verification commands, coverage and limits
- [Tools](tools/README.md) — catalog bootstrap, CI checks and native visual inspection

## License

MIT. See [LICENSE](LICENSE).
