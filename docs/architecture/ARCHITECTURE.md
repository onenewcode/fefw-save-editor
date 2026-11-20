# FEFW Save Editor — Architecture

Native save studio for *Fire Emblem: Fortune's Weave* (Rust 2024 / Longbridge NSH).
Hexagonal architecture, mapped to the actual workspace source tree:

| Layer | Source location | Document |
| :--- | :--- | :--- |
| Presentation | `crates/fefw-ui/src/` | [presentation.md](presentation.md) |
| CLI adapter | `crates/fefw-cli/src/` | [cli.md](cli.md) |
| Game catalog | `crates/fefw-assets/` | [data.md](data.md) |
| Application | `crates/fefw-core/src/app/` | [application.md](application.md) |
| Workspace editing | `crates/fefw-core/src/app/workspace/` | [workspace-editing.md](workspace-editing.md) |
| Domain | `crates/fefw-core/src/domain/` | [domain.md](domain.md) |
| Infrastructure | `crates/fefw-core/src/infra/` | [infrastructure.md](infrastructure.md) |
| Asset tool | `crates/fefw-extractor/src/` | [extractor.md](extractor.md) |
| Build and release | `.github/`, `.cnb.yml`, `.cnb/`, `.ci/`, `tools/ci.py` | [ci.md](ci.md) |
| Main synchronization | `tools/sync_main.py`, `.github/workflows/sync-main.yml` | [main-sync.md](main-sync.md) |
| Save format | Save binary format | [save-format.md](save-format.md) |

This is the top-level architecture document. It describes overall layering, workspace
decomposition, and architectural dependency boundaries, and links to detailed documents
for each layer, subsystem, and the save format specification. Detailed documents never
link back to it.

---

## 1. Layering

FEFW Save Editor keeps its engine in `fefw-core` and its desktop and CLI adapters in separate
crates. Within core, domain aggregates call infrastructure helpers for endianness, pointers,
the AST and splice. Workspace application code consumes the infrastructure capture model,
and the capture and persistence modules use application-owned coverage and path identities.

```mermaid
flowchart TD
    subgraph Presentation["Presentation (crates/fefw-ui)"]
        Shell["NSH app shell + reactive state"]
        Views["Views: units / convoy / economy / supports / flags"]
        Components["Components: toolbar / folder_picker / save_action / status_bar / welcome / workspace_shell"]
        UiI18n["UiI18n (crates/fefw-ui/locales/*.yml)"]
    end

    subgraph Cli["CLI adapter (crates/fefw-cli)"]
        CliBin["fefw-editor (clap)"]
    end

    subgraph Assets["Game Catalog Data (crates/fefw-assets)"]
        Catalog["CatalogResolver (on-demand data/<lang>/catalog.rkyv)"]
    end

    subgraph Application["Application (fefw-core::app)"]
        Commands["Commands + Memento (undo/redo)"]
        Diff["SaveDiff"]
        Search["SearchEngine (nucleo-matcher)"]
        Batch["BatchPropagator (multi-slot sync)"]
        Workspace["WorkspaceSession / stable records / pending changes / scoped discard"]
    end

    subgraph Domain["Domain (fefw-core::domain)"]
        SaveFile["SaveFile aggregate root"]
        Aggregates["Unit / Convoy / SupportMatrix / FlagRegistry / Economy / Mounts"]
        Preset["UnitPreset"]
    end

    subgraph Infrastructure["Infrastructure (fefw-core::infra)"]
        Container["SaveContainer (magic / FNV / Zstandard)"]
        AST["SaveTree AST + 24-bit biased pointers"]
        Splice["splice / copy_object"]
        Hash["FNV checksums + SHA-256 content addressing"]
        IO["atomic write + .bak + marker rollback + redb version history"]
        Sniffer["emulator save sniffer"]
    end

    subgraph Extractor["Asset tool (crates/fefw-extractor)"]
        RomFS["RomFS reader"]
        MSBT["MSBT parser"]
        Identifiers["GameData identifiers + prefix-based entity grouping"]
        ItemTable["native Item.bin item kinds"]
        Export["Zero-copy rkyv catalog exporter"]
        Diagnostics["Structured field diagnostics"]
    end

    Presentation --> Application
    Presentation --> Domain
    Presentation --> Infrastructure
    Presentation --> Assets
    Cli --> Domain
    Cli --> Infrastructure
    Cli --> Assets
    Application --> Domain
    Application --> Infrastructure
    Domain --> Infrastructure
    Infrastructure -->|workspace identity and coverage| Application
    Extractor -.->|"generates data/<lang>/ catalog.rkyv"| Assets
```

### Dependency boundaries

- `fefw-core` has no dependency on any GUI, CLI, or game-catalog crate. It is a pure library
  handling binary codecs, AST, domain aggregates, and application commands; adapters consume it.
- `fefw-assets` provides on-demand game catalog resolution (`data/`) extracted from game RomFS,
  consumed by `fefw-ui` and `fefw-cli`. It does not store or manage UI-layer resources or strings.
  The generated `data/` tree is fetched from the `fefw-assets-data.tar.zst` GitHub Release asset
  instead of being tracked; `build.rs` fails the build when it is missing. The fetched tree also
  carries the language-free topology archive (`data/common/common.rkyv`).
- `fefw-ui` owns UI localization (`crates/fefw-ui/locales/` and `src/i18n/`) and static presentation
  assets (`assets/icons/`), and consumes `fefw-core` and `fefw-assets`. Edits go through domain aggregates
  and application commands. The workspace coordinator also uses core's capture, persistence, and
  history APIs. `CatalogResolver` supplies game entity display names.
- `fefw-cli` depends on `fefw-core`, `fefw-assets`, `clap`, `tracing`, and `tracing-subscriber`.
  It exposes `detect`, `inspect`, `verify`, `repair-convoy`, `history`, and `locales`. It uses the save
  aggregate for inspection and repair and calls infrastructure APIs for discovery and verification.
- `fefw-extractor` uses `fefw-core` for entity hashes and `fefw-assets` for the archive schema.
  Its `extract` subcommand groups identifiers by canonical prefix and scans `GameData/Item.bin`
  for identifiers and adjacent item kind bytes. It applies a lexical language-code guard and
  writes one `data/<lang>/catalog.rkyv` at a time. The published asset supplies `data/common/`.
  The `data` subcommand packs, verifies, fetches, and uploads the catalog archive.
  `ExtractionReport` emits bounded examples for recorded pipeline diagnostics and summarizes
  counts by severity. Fatal extraction errors yield a nonzero exit status.

## 2. Workspace decomposition

```text
fefw-save-editor/
├── Cargo.toml                      # workspace + shared dependency versions
├── .github/workflows/              # reusable CI, releases, main-only sync controller
├── .cnb.yml                       # native three-platform CI and catch-up triggers
├── .cnb/                          # Linux CI environment image
├── .ci/config.json                # shared compiler and pinned catalog inputs
├── crates/
│   ├── fefw-core/                  # engine + domain library (pure, no UI, no YAML)
│   │   ├── src/
│   │   │   ├── app/                # batch, commands, diff, memento, search, workspace/
│   │   │   ├── domain/             # save_file, unit, convoy, support_matrix,
│   │   │   │                       # flag_registry, economy, mounts, preset
│   │   │   └── infra/              # ast, container, endian, hash, pointer,
│   │   │                           # snapshot, sniffer, splice, persist, export,
│   │   │                           # workspace_reader/, history/
│   │   └── tests/                  # domain, workspace, history and persistence tests
│   ├── fefw-assets/                # game catalog data crate (extracted from RomFS)
│   │   ├── build.rs                # fails the build when the fetched catalog is missing
│   │   ├── data/                   # fetched release asset: zero-copy rkyv archives (common/, <lang>/)
│   │   └── src/                    # catalog resolver, model, common enums, locator
│   ├── fefw-cli/                   # headless CLI binary `fefw-editor` (clap)
│   │   ├── README.md               # command usage & safety notes
│   │   ├── src/lib.rs              # library target exposing command API and `run`
│   │   ├── src/commands.rs         # command definitions, dispatch, and output
│   │   ├── src/main.rs             # tracing, argument parsing, `run`, and failure exit status
│   │   └── tests/cli.rs            # command adapter regression tests
│   ├── fefw-ui/                    # Longbridge NSH desktop application
│   │   ├── assets/                 # static UI assets (icons/github.svg, etc.)
│   │   ├── locales/                # runtime UI locale packs (en-US, ja-JP, zh-CN, ...)
│   │   ├── src/                    # app, state/, theme, i18n/, components/, views/, main
│   │   └── tests/                  # headless workflow, interaction, and layout regressions
│   └── fefw-extractor/             # extracted RomFS reader + rkyv catalog generator
│       ├── src/                    # main, data, diagnostics, romfs, msbt, item_table, export
│       └── tests/                  # CLI extraction logging and native item-kind regressions
├── tools/                          # Catalog bootstrap, UI verification, native CI, main sync, regressions
└── docs/
    ├── architecture/               # architectural specifications & save format
    ├── development/                # developer workflows (git-workflow, etc.)
    └── testing/                    # test architecture, cross-platform driver, visual oracle
```

Shared dependencies (workspace-level): `clap`, `nucleo-matcher`, `rkyv`, `serde`, `serde_json`,
`serde_yaml`, `thiserror`, `tracing`, `tracing-subscriber`, `zstd`, `tar`, `sha2`, `redb`.
`fefw-ui` adds `nsh-core` with the `svg` feature (inline SVG icon rendering), `nsh-base`, and the
per-OS `nsh-platform-{macos,windows,linux}` backend selected with `cfg(target_os)`. NSH default
features stay off: the editor composes base widgets only, so the workspace dependency entries for
`nsh-base`, `nsh-engine`, `nsh-testing`, and the per-OS platform crates carry
`default-features = false` — in the workspace table, not on each member's `workspace = true` line,
because cargo 1.97 (the declared MSRV) rejects a member that disables a feature the workspace entry
left enabled — and the JS engine, syntax highlighter, rich-text editor, terminal, math, plot,
emoji-picker, and shader stacks are not compiled in. `clap` is used by `fefw-cli` and
`fefw-extractor`, not by `fefw-core`. The UI uses
`fefw_core::infra::hash::content_sha256` to hash file bytes. `fefw-extractor` depends directly
on `sha2` for hex digests in catalog release manifests. Identities are plain `u64` values
(`infra::id::next_id` for minted ids,
`WorkspaceId::from_folder_path` for the deterministic folder id), so the workspace has no
UUID dependency.

## 3. Architecture & format documents

- [Domain model](domain.md) — `SaveFile` aggregate root and child aggregates
- [Application layer](application.md) — commands, memento, diff, search, batch
- [Workspace editing](workspace-editing.md) — accepted baselines, working documents, stable record identities, typed edit intents, and scoped discard
- [Infrastructure layer](infrastructure.md) — binary container, AST, pointer relocation, atomic persistence
- [Game catalog data](data.md) — language-free topology, on-demand catalogs, No-Fallback
- [Asset extraction tool](extractor.md) — RomFS/MSBT asset extractor, zero-copy catalog generator, structured diagnostics
- [CI and release](ci.md) — shared inputs, GitHub builds/releases, and native CNB verification
- [Main synchronization](main-sync.md) — main-only fast-forward updates, retained objects, and persistent history protection
- [Workspace toolbar](workspace-toolbar.md) — directory commands, slot selection, save and draft projection
- [Presentation layer](presentation.md) — NSH shell, reactive state, views
- [CLI adapter](cli.md) — `fefw-editor` commands and dependency boundary
- [Save file format](save-format.md) — game save container, block tree, and domain field specifications
