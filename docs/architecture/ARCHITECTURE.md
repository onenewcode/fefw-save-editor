# FEFW Save Editor — Architecture

Native save studio for *Fire Emblem: Fortune's Weave* (Rust 2024 / Longbridge NSH).
Hexagonal architecture, mapped to the actual workspace source tree:

| Layer | Source location | Document |
| :--- | :--- | :--- |
| Presentation | `crates/fefw-ui/src/` | [presentation.md](presentation.md) |
| CLI adapter | `crates/fefw-cli/src/` | [cli.md](cli.md) |
| Game catalog | `crates/fefw-assets/` | [data.md](data.md) |
| Application | `crates/fefw-core/src/app/` | [application.md](application.md) |
| Domain | `crates/fefw-core/src/domain/` | [domain.md](domain.md) |
| Infrastructure | `crates/fefw-core/src/infra/` | this document |
| Asset tool | `crates/fefw-extractor/src/` | this document |

This is the top-level architecture document. It contains the layering, workspace tree,
and infrastructure design, and points to one document per remaining layer. Detailed
documents never link back to it.

---

## 1. Layering

FEFW Save Editor uses a hexagonal (ports & adapters) layout with clear outward-facing
boundaries: `fefw-core` owns the domain, application, and infrastructure modules, while
`fefw-ui` and `fefw-cli` are adapters. The domain currently calls infrastructure helpers
(endianness, pointers, AST, splice) directly from the same crate, so dependency flow is
not yet strictly inward-only; adapters remain outside `fefw-core`.

```mermaid
flowchart TD
    subgraph Presentation["Presentation (crates/fefw-ui)"]
        Shell["NSH app shell + reactive state"]
        Views["Views: units / convoy / economy / supports / flags"]
        Components["Components: toolbar / sidebar / status_bar / welcome"]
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
        Hash["FNV-1 / FNV-1a / FNV-1 64"]
        IO["atomic write + .bak + _snapshots"]
        Sniffer["emulator save sniffer"]
    end

    subgraph Extractor["Asset tool (crates/fefw-extractor)"]
        RomFS["RomFS reader"]
        MSBT["MSBT parser"]
        Export["decoupled YAML exporter"]
        Diagnostics["structured field diagnostics"]
    end

    Presentation --> Application
    Presentation --> Assets
    Cli --> Application
    Cli --> Assets
    Application --> Domain
    Domain --> Infrastructure
    Extractor -.->|"generates data/ YAML"| Assets
```

### Dependency boundaries

- `fefw-core` has no dependency on any GUI, CLI, or YAML asset crate. It is a pure library
  handling binary codecs, AST, domain aggregates, and application commands; adapters consume it.
- `fefw-assets` provides on-demand game catalog resolution (`data/`) extracted from game RomFS,
  consumed by `fefw-ui` and `fefw-cli`. It does not store or manage UI-layer resources or strings.
- `fefw-ui` owns UI localization (`crates/fefw-ui/locales/` and `src/i18n/`) and static presentation
  assets (`assets/icons/`), and consumes `fefw-core` and `fefw-assets`. Edits go through domain aggregates
  and application commands, while display names are resolved via `fefw-assets`'s `CatalogResolver`.
- `fefw-cli` depends on `fefw-core`, `fefw-assets`, and `clap`; it exposes `detect`, `inspect`,
  `verify`, `repair-convoy`, and `locales` (catalog language discovery).
- `fefw-extractor` depends on `fefw-core` and `fefw-assets`; it produces the human-readable YAML datasets and zero-copy `catalog.rkyv` archives under `crates/fefw-assets/data/`. Every skipped, failed, or fallback field is recorded through `diagnostics::ExtractionReport`; the CLI emits per-field examples and a final severity/count summary.

## 2. Workspace decomposition

```text
fefw-save-editor/
├── Cargo.toml                      # workspace + shared dependency versions
├── crates/
│   ├── fefw-core/                  # engine + domain library (pure, no UI, no YAML)
│   │   ├── src/
│   │   │   ├── app/                # batch, commands, diff, memento, search
│   │   │   ├── domain/             # save_file, unit, convoy, support_matrix,
│   │   │   │                       # flag_registry, economy, mounts, preset
│   │   │   └── infra/              # ast, container, endian, hash, pointer,
│   │   │                           # snapshot, sniffer, splice
│   │   └── tests/acceptance_mutations.rs
│   ├── fefw-assets/                # game catalog data crate (extracted from RomFS)
│   │   ├── data/                   # zero-copy rkyv binary archives (common/, <lang>/)
│   │   └── src/                    # catalog resolver, model, common enums, locator
│   ├── fefw-cli/                   # headless CLI binary `fefw-editor` (clap)
│   │   ├── README.md               # command usage & safety notes
│   │   └── src/main.rs             # detect / inspect / verify / repair-convoy / locales
│   ├── fefw-ui/                    # Longbridge NSH desktop application
│   │   ├── assets/                 # static UI assets (icons/github.svg, etc.)
│   │   ├── locales/                # runtime UI locale packs (en-US, ja-JP, zh-CN, ...)
│   │   └── src/                    # app, state, theme, i18n/, components/, views/, main
│   └── fefw-extractor/             # RomFS unpacker + YAML & rkyv generator
│       ├── src/                    # main, diagnostics, romfs, msbt, export
│       └── tests/                  # CLI extraction logging regression
└── docs/
```

Shared dependencies (workspace-level): `clap`, `nucleo-matcher`, `rkyv`, `serde`, `serde_json`,
`serde_yaml`, `thiserror`, `tracing`, `tracing-subscriber`, `zstd`; UI adds `nsh-core`, `nsh-base`, `nsh-macros`,
`rfd`, and the per-OS `nsh-platform-{macos,windows,linux}` backend selected with
`cfg(target_os)`. `clap` is used by `fefw-cli` and `fefw-extractor`, not by `fefw-core`.

## 3. Infrastructure (`crates/fefw-core/src/infra/`)

The infrastructure layer implements the binary codec, the payload AST, pointer
relocation, and safe persistence. This section describes the mechanisms; byte-level field
tables belong to the save-format specification.

### Binary container

A save slot is a fixed header followed by a single Zstandard frame, with two independent
checksums using different FNV variants:

- **Header checksum** — FNV-1a 32 (xor-then-multiply) over a dynamic window starting at
  `0x1F`; the window length is read from `0x04`, defaulting to `0xE0`.
- **Payload checksum** — FNV-1 32 (multiply-then-xor) over the entire decompressed
  buffer. Block-table name hashes and embedded sub-save checksums also use FNV-1 32.
- **Entity identifiers** (PID / JID / IID / SID / flag names) — low 32 bits of FNV-1 64
  over the UTF-8 identifier string.

Compression defaults to Zstandard level 19 for committed saves; the frame is located by
scanning for the Zstandard magic rather than assuming a fixed offset.
`SaveContainer::to_bytes` re-heals embedded sub-save checksums, recompresses, and rewrites
the length, magic, and both checksum fields before persistence.

### Payload AST & pointer relocation

The decompressed payload is a tree of variable-length nodes addressed by 24-bit biased
pointers packed into little-endian 32-bit words. The low 24 bits hold `target + 32`; the
high 8 bits hold a member count (struct nodes) or zero (leaf nodes).

```text
decode: target = (word & 0x00FF_FFFF) - 32
encode: word   = (top_byte << 24) | ((target + 32) & 0x00FF_FFFF)
```

Payload offset `0x000` points to the block table: a sequence of 8-byte
`(name_hash, start_ptr)` tuples. Each block's first word points to its end. `SaveTree`
walks this graph into `Node { start, end, is_struct, parent, is_leaf }` and
`Ref { at, target, is_end, owner }` records, with alignment (`at & 3 == 0`) and bounds
checks. Domain-specific subtrees (unit records, convoy arrays, flag maps, embedded saves)
are classified as leaves.

When a mutation changes a node's length, `splice` performs an atomic, 4-byte-aligned
resize:

```mermaid
sequenceDiagram
    participant Cmd as Application command
    participant Sp as splice
    participant Tree as SaveTree
    participant C as SaveContainer
    Cmd->>Sp: splice(owner, at, length, insert)
    Sp->>Sp: assert delta % 4 == 0 and bounds inside owner
    Sp->>Tree: shift downstream bytes; rewrite every affected pointer
    Sp->>Tree: propagate delta to ancestors + block table
    Sp->>Tree: re-read to assert no node lost/gained
    Cmd->>C: to_bytes -> heal embedded hashes, recompress, re-checksum
```

`copy_object` relocates a cloned subtree (used by unit cloning) through the same
pointer-rewrite path.

### Persistence & safety

- **Atomic swap.** `save_atomic` writes the new container to `<path>.tmp`, then renames
  it over the target, so a crash mid-write cannot leave a partial slot.
- **Shared persistence helpers.** `save_atomic` and snapshot restore reuse the same
  `.tmp` + rename and one-time `.bak` helpers in `snapshot.rs`, keeping both paths under
  one durability contract.
- **Virgin backup.** The original file is copied to `<path>.bak` once, before the first
  overwrite, and never clobbered afterward.
- **Snapshot timeline.** Milestone snapshots are preserved under an adjacent
  `_snapshots/` directory with metadata for multi-stage rollback. Restoring a snapshot
  uses the same `.tmp` + rename path and preserves a one-time `.bak` of the target slot.
- **Embedded healing.** Nested sub-saves (inner `0xCDEFBCDD`, version word `1`) are
  scanned deepest-first and their FNV-1 32 checksums recomputed over
  `payload[at + 32 .. at + 32 + size]` on every serialization.
- **Emulator discovery.** The sniffer locates Fortune's Weave save directories
  (Title ID `04007EF01F8AE000`) across Eden, Ryujinx, and Yuzu on all three platforms.

### Infrastructure source files

| File (`crates/fefw-core/src/infra/`) | Responsibility |
| :--- | :--- |
| `container.rs` | `SaveContainer`, checksums, Zstandard, `fix_embedded_hashes`, `save_atomic` |
| `ast.rs` | `SaveTree`, `Block`, `BlockTable`, `Node`, `Ref` |
| `pointer.rs` | `decode_ptr` / `encode_ptr` (24-bit biased) |
| `splice.rs` | `splice`, `copy_object` |
| `hash.rs` | `fnv1_32`, `fnv1a_32`, `fnv1_64`, `id_hash` |
| `endian.rs` | little-endian read/write helpers |
| `snapshot.rs` | `_snapshots/` milestone manager and shared atomic file helpers |
| `sniffer.rs` | emulator save discovery |

## 4. Layer documents

- [Domain model](domain.md) — `SaveFile` aggregate root and child aggregates
- [Application layer](application.md) — commands, memento, diff, search, batch
- [Data catalog & i18n](data.md) — runtime locale packs, lazy loading, No-Fallback
- [Presentation layer](presentation.md) — NSH shell, reactive state, views
- [CLI adapter](cli.md) — `fefw-editor` commands and dependency boundary
