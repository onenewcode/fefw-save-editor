# FEFW Save Editor — Architecture

Native save studio for *Fire Emblem: Fortune's Weave* (Rust 2024 / Longbridge NSH).
This index owns system decomposition and dependency boundaries. Detail documents own the
contracts listed below and live under their owning crate. Architecture details link from this
index only.

## Document and ownership map

Implementation locations are navigation aids, not an exhaustive source inventory. Update them
when source files move, split or change responsibility. A structural refactor must also update
any affected ownership, mechanism or contract description.

| Owner | Contract or mechanism | Implementation boundary |
| --- | --- | --- |
| `fefw-core` | [Domain aggregates and mutation ownership](fefw-core/domain.md) | `crates/fefw-core/src/domain/` |
| `fefw-core` | [Binary save format, encoding and preserved bytes](fefw-core/save-format.md) | `crates/fefw-core/src/{domain,infra}/` |
| `fefw-core` | [Structural editing and single-file persistence](fefw-core/infrastructure.md) | `crates/fefw-core/src/infra/` |
| `fefw-core` | [Format profiles, topology and capability decisions](fefw-core/editor-format-capabilities.md) | `crates/fefw-core/src/domain/convoy_topology.rs` |
| `fefw-ui` | [Workspace lifecycle, changes, discard and save coordination](fefw-ui/application.md) | `crates/fefw-ui/src/application/workspace/` |
| `fefw-ui` | [Edit binding, admission and candidate publication](fefw-ui/editor-command-contracts.md) | `crates/fefw-ui/src/application/workspace/` |
| `fefw-ui` | [Capture, history, disk transactions and recovery](fefw-ui/storage.md) | `crates/fefw-ui/src/application/storage/` |
| `fefw-ui` | [Reactive ownership, routing and native window lifecycle](fefw-ui/presentation.md) | `crates/fefw-ui/src/{state,components,views}/` |
| `fefw-ui` | [Shared interaction, input, theme and feedback contracts](fefw-ui/editor-ui-components.md) | `crates/fefw-ui/src/ui/` |
| `fefw-assets` | [Catalog schema, loading, compatibility and distribution](fefw-assets/data.md) | `crates/fefw-assets/src/catalog/`, `crates/fefw-assets/src/locator.rs` |
| `fefw-assets` | [Catalog capability snapshot and fingerprint](fefw-assets/editor-catalog-capabilities.md) | `crates/fefw-assets/src/catalog/capabilities.rs` |
| `fefw-catalog-bridge` | [Catalog conversion and save-observed rule projection](fefw-catalog-bridge/conversion.md) | `crates/fefw-catalog-bridge/src/` |
| `fefw-extractor` | [Extraction pipeline, publication and diagnostics](fefw-extractor/extractor.md) | `crates/fefw-extractor/src/` |
| `fefw-extractor` | [Extraction configuration and bounded decoding contract](fefw-extractor/extraction-profile.md) | `crates/fefw-extractor/src/{extraction,game_data}.rs` |
| `fefw-cli` | [Single-save command and reporting boundary](fefw-cli/cli.md) | `crates/fefw-cli/src/` |
| `fefw-visual` | [Isolated native development host](fefw-visual/development-host.md) | `tools/ui-visual/` (independent workspace) |

Each complete rule belongs to the document named in this map. Other documents describe their
local use of that rule without copying its full admission conditions or state table. Exact binary
layouts belong to the save-format specification; verification methods and evidence limits belong
to `docs/testing/`; executable tool recipes belong to `tools/README.md` and the tool's own README.

## System boundaries

```mermaid
flowchart TD
    UI[Desktop presentation] --> App[Workspace application]
    UI --> Assets[Game catalog data]
    UI --> Bridge[Catalog bridge]
    CLI[Single-save CLI] --> Core[Save domain and format infrastructure]
    CLI --> Assets
    CLI --> Bridge
    App --> Core
    App --> Storage[Workspace storage]
    Storage --> Core
    Bridge --> Core
    Bridge --> Assets
    Extractor[Asset extractor] --> Core
    Extractor --> Assets
    Extractor -.->|produces catalog archives| Data[Release data]
    Data -.-> Assets
    Visual[Independent native development host] --> UI
```

| Boundary | Responsibility and dependency rule |
| --- | --- |
| Save engine | `fefw-core` owns domain aggregates, workspace identity/coverage vocabulary and format-level infrastructure. It has no GUI, CLI, catalog or workspace-service dependency. |
| Workspace application | Lives in `fefw-ui` because the desktop editor owns multi-file sessions, intents and transactions. It controls live workspace state and exposes read-only projections to presentation. |
| Workspace storage | Lives below the application in `fefw-ui`. It owns capture, save/restore recovery, redb history and export. Core retains only single-file format/persistence helpers. |
| Presentation | Composes application operations, shared native controls and UI localization. Feature views neither write disk data nor convert catalog rules directly. |
| Catalog assets | `fefw-assets` owns game metadata and archive resolution; UI strings and icons remain in `fefw-ui`. Core never depends on assets. |
| Catalog bridge | Depends on core and assets and owns their mapping. UI and CLI use it at their composition roots; neither core nor assets depends on it. |
| CLI | A thin adapter over one save file. It never opens a workspace or drives workspace history and transactions. |
| Extractor | Depends on core for identity hashing and assets for archive schema. Source-backed extraction and release tooling remain separate from runtime editing. |
| Native development host | Mounts the production UI with disposable storage. It is excluded from the root Cargo workspace and CI. |

## Main collaboration paths

- **Edit:** presentation resolves a target and submits an application command. The application
  applies the command contract and publishes a validated candidate through domain writers.
- **Save or restore:** the application coordinates operation ownership and live-session acceptance;
  storage performs disk work and reports its outcome. Presentation installs the result and feedback.
- **Catalog:** the resolver supplies display data and source-backed identities. The bridge derives
  core rules; the application combines them with command admission. Display availability alone
  does not grant edit permission.
- **Extraction:** an explicit source-pinned profile drives bounded decoding and localization.
  Prepared archives and diagnostic reports are published for distribution and runtime loading.

## Build and tool boundaries

`Cargo.toml` owns the six-crate workspace and shared dependency versions. The production UI uses
NSH 0.7 with the target-specific desktop backend and core `svg` feature. Default NSH features are
disabled, excluding the JS engine, editors, terminal, math, plot, emoji-picker and shader stacks.

Generated catalog data is fetched rather than committed. `crates/fefw-assets/build.rs` checks build
inputs; `.ci/config.json` pins CI catalog inputs, and `.github/ci/ci.sh` owns shared check recipes.
The independent `tools/ui-visual` workspace has its own development dependencies and lockfile.
