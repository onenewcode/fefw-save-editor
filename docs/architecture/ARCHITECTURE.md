# FEFW Save Editor — Architecture

Native save studio for *Fire Emblem: Fortune's Weave* (Rust 2024 / Longbridge NSH).
This index maps the hexagonal architecture to the workspace source tree. Detail documents
live under their owning crate and link from this index only.

## Document map

| Crate | Document | Source location |
| :--- | :--- | :--- |
| `fefw-core` | [Application and workspace](fefw-core/application.md) | `crates/fefw-core/src/app/` |
| `fefw-core` | [Editor command contracts](fefw-core/editor-command-contracts.md) | `crates/fefw-core/src/app/workspace/` |
| `fefw-core` | [Editor format capabilities](fefw-core/editor-format-capabilities.md) | `crates/fefw-core/src/domain/convoy_topology.rs` |
| `fefw-core` | [Domain model](fefw-core/domain.md) | `crates/fefw-core/src/domain/` |
| `fefw-core` | [Infrastructure](fefw-core/infrastructure.md) | `crates/fefw-core/src/infra/` |
| `fefw-core` | [Save file format](fefw-core/save-format.md) | `crates/fefw-core/src/infra/`, `crates/fefw-core/src/domain/` |
| `fefw-ui` | [Presentation](fefw-ui/presentation.md) | `crates/fefw-ui/src/` |
| `fefw-ui` | [Editor UI components](fefw-ui/editor-ui-components.md) | `crates/fefw-ui/src/ui/{catalog_picker,readonly_state,action_error}.rs` |
| `fefw-cli` | [CLI adapter](fefw-cli/cli.md) | `crates/fefw-cli/src/` |
| `fefw-assets` | [Game catalog data](fefw-assets/data.md) | `crates/fefw-assets/` |
| `fefw-assets` | [Editor catalog capabilities](fefw-assets/editor-catalog-capabilities.md) | `crates/fefw-assets/src/catalog/capabilities.rs` |
| `fefw-extractor` | [Asset extraction tool](fefw-extractor/extractor.md) | `crates/fefw-extractor/src/` |

This document describes overall layering, workspace decomposition, and architectural dependency
boundaries. Detailed documents never link back to it.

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
        SharedUi["Shared UI: picker / read-only / action-error / invalid input"]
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
        FormatRules["ConvoyTopology / EvidenceProfile / capability model"]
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
  history APIs. `CatalogResolver` supplies game entity display names. `fefw-ui` also declares
  `fefw-catalog-bridge` and exposes `catalog_bridge_available()` /
  `catalog_bridge_schema_version()` at its composition root; feature views must not call the
  converter directly.
- `fefw-cli` depends on `fefw-core`, `fefw-assets`, `fefw-catalog-bridge`, `clap`, `tracing`, and
  `tracing-subscriber`.
  It exposes `detect`, `inspect`, `verify`, `repair-convoy`, `history`, and `locales`. It uses the save
  aggregate for inspection and repair and calls infrastructure APIs for discovery and verification.
  Its library exposes the same catalog-bridge availability/schema accessors at the composition
  root; command bodies must not copy converter mappings.
- `fefw-extractor` uses `fefw-core` for entity hashes and `fefw-assets` for the archive schema.
  Its `extract` subcommand groups identifiers by canonical prefix and scans `GameData/Item.bin`
  for identifiers and adjacent item kind bytes. It applies a lexical language-code guard and
  writes one `data/<lang>/catalog.rkyv` at a time. The published asset supplies `data/common/`.
  The `data` subcommand packs, verifies, fetches, and uploads the catalog archive.
  `ExtractionReport` emits bounded examples for recorded pipeline diagnostics and summarizes
  counts by severity. Fatal extraction errors yield a nonzero exit status.
- `fefw-catalog-bridge` is a workspace member outside both `fefw-core` and `fefw-assets`. It
  depends on both crates and implements the single `pipeline::convert` entry point
  (`CatalogRuleInput -> CatalogRuleOutput`) with typed schema/Unknown/fingerprint errors. Both
  `fefw-ui` and `fefw-cli` declare it as a workspace dependency and expose composition-root
  accessors; neither core nor assets depends on it. The CLI consumes the converter at runtime
  through `catalog_topology` during inspection. The UI has not yet injected the converted
  topology into `WorkspaceApplication` or its read model; that wiring remains follow-up work.

## 2. Workspace decomposition

```text
fefw-save-editor/
├── Cargo.toml                      # workspace + shared dependency versions
├── .github/workflows/              # reusable CI, releases, main-only sync controller
├── .cnb.yml                       # CNB fast checks, Linux verification, and catch-up triggers
├── .cnb/                          # Linux CI environment image
├── .ci/config.json                # shared compiler and pinned catalog inputs
├── crates/
│   ├── fefw-core/                  # engine + domain library (pure, no UI, no YAML)
│   │   ├── src/
│   │   │   ├── app/                # batch, commands, diff, memento, search, workspace/
│   │   │   │                       # workspace/{editor_actions,read_model,operations}
│   │   │   ├── domain/             # save_file, unit, convoy, convoy_topology,
│   │   │   │                       # support_matrix, flag_registry, economy, mounts, preset
│   │   │   └── infra/              # ast, container, endian, hash, pointer,
│   │   │                           # snapshot, sniffer, splice, persist, export,
│   │   │                           # workspace_reader/, history/
│   │   └── tests/                  # domain, workspace, history and persistence tests
│   ├── fefw-assets/                # game catalog data crate (extracted from RomFS)
│   │   ├── build.rs                # fails the build when the fetched catalog is missing
│   │   ├── data/                   # fetched release asset: zero-copy rkyv archives (common/, <lang>/)
│   │   └── src/                    # catalog resolver, model, common enums, locator
│   ├── fefw-catalog-bridge/        # shared assets->core rule converter (no UI/CLI)
│   │   ├── src/                    # lib, typed error, fingerprint, pipeline converter
│   │   └── tests/                  # registration/converter tests
│   ├── fefw-cli/                   # headless CLI binary `fefw-editor` (clap)
│   │   ├── README.md               # command usage & safety notes
│   │   ├── src/lib.rs              # library target exposing command API and `run`
│   │   ├── src/commands.rs         # command definitions, dispatch, and output
│   │   ├── src/main.rs             # tracing, argument parsing, `run`, and failure exit status
│   │   └── tests/cli.rs            # command adapter regression tests
│   ├── fefw-ui/                    # Longbridge NSH desktop application
│   │   ├── assets/                 # static UI assets (icons/github.svg, etc.)
│   │   ├── locales/                # runtime UI locale packs (en-US, ja-JP, zh-CN, ...)
│   │   ├── src/                    # app, state/, theme, i18n/, components/, views/, ui/, main
│   │   │                           # ui/{catalog_picker,readonly_state,action_error}
│   │   └── tests/                  # headless workflow, interaction, and layout regressions
│   └── fefw-extractor/             # extracted RomFS reader + rkyv catalog generator
│       ├── src/                    # main, data, diagnostics, romfs, msbt, item_table, export
│       └── tests/                  # CLI extraction logging and native item-kind regressions
├── tools/                          # Catalog bootstrap, UI verification, CI helpers, regressions
│   └── ci/                         # Shared CI checks and GitHub/CNB main sync
└── docs/
    ├── architecture/
    │   ├── ARCHITECTURE.md          # this index
    │   ├── fefw-assets/             # game catalog
    │   ├── fefw-cli/               # CLI adapter
    │   ├── fefw-core/              # application, domain, infrastructure, save format
    │   ├── fefw-extractor/         # asset extraction
    │   └── fefw-ui/                # presentation
    ├── development/                # shared VCS workflow and developer guides
    └── testing/                    # test architecture, cross-platform driver, visual oracle
```

Shared dependencies (workspace-level): `clap`, `nucleo-matcher`, `rkyv`, `serde`, `serde_json`,
`serde_yaml`, `thiserror`, `tracing`, `tracing-subscriber`, `zstd`, `tar`, `sha2`, `redb`.
`fefw-ui` adds `nsh-core` with the `svg` feature (inline SVG icon rendering), `nsh-base`, and the
per-OS `nsh-platform-{macos,windows,linux}` backend selected with `cfg(target_os)`. NSH default
features stay off: the editor composes base widgets only, so the workspace dependency entries for
`nsh-base`, `nsh-engine`, `nsh-testing`, and the per-OS platform crates carry
`default-features = false` — in the workspace table, not on each member's `workspace = true` line,
because Cargo 1.97 rejects a member that disables a feature the workspace entry
left enabled — and the JS engine, syntax highlighter, rich-text editor, terminal, math, plot,
emoji-picker, and shader stacks are not compiled in. `clap` is used by `fefw-cli` and
`fefw-extractor`, not by `fefw-core`. The UI uses
`fefw_core::infra::hash::content_sha256` to hash file bytes. `fefw-extractor` depends directly
on `sha2` for hex digests in catalog release manifests. Identities are plain `u64` values
(`infra::id::next_id` for minted ids,
`WorkspaceId::from_folder_path` for the deterministic folder id), so the workspace has no
UUID dependency.
