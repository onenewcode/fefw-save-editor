# Architecture — Asset Extraction Tool (`crates/fefw-extractor`)

`fefw-extractor` is an offline extraction and packaging CLI tool. It inspects dumped Nintendo Switch RomFS assets, parses message catalogs, extracts GameData identifiers, and compiles localized catalog data into zero-copy binary archives (`catalog.rkyv`) and optional inspection YAML files consumed by `fefw-assets`. It has two subcommands: `extract` groups entities by canonical identifier prefixes and writes `data/<lang>/` only, while `common` compiles the tracked language-free topology source into `data/common/common.rkyv`. Item kinds are left unset by extraction and default to `ItemKind::Other` in the binary exporter.

---

## 1. Extraction Pipeline

```mermaid
flowchart TD
    RomFS["Dumped Switch RomFS<br/>(Msg/ & GameData/)"] --> Traversal["romfs::RomFsExtractor<br/>Language and identifier discovery"]
    Traversal --> MSBT["MSBT message parsing<br/>(Msg/<lang>/*.msbt)"]
    Traversal --> Identifiers["GameData strings and canonical identifiers"]
    MSBT --> Bundler["export::DualCatalogExporter"]
    Identifiers --> Grouping["Group entities by canonical identifier prefix"]
    Grouping --> Bundler
    Bundler --> Diag["diagnostics::ExtractionReport<br/>(Field-level warnings & summary)"]
    Bundler --> Rkyv["data/<lang>/catalog.rkyv<br/>(Zero-copy production archive)"]
    Bundler --> Yaml["data/<lang>/*.yml<br/>(Optional inspection format)"]
```

---

## 2. Pipeline Components

### RomFS Layout & Discovery (`romfs.rs`)

The RomFS extractor discovers language packs and identifiers in dumped filesystem trees:
- `Msg/<lang>/`: Localized text strings encoded in Nintendo MSBT binary files (`Person.msbt`, `Job.msbt`, `Item.msbt`, `Skill.msbt`, `Support.msbt`).
- `GameData/`: Embedded strings and identifiers used to build localized catalog entries; the current CLI does not decode native item parameter records.

### Binary Message Catalog Parser (`msbt.rs`)

Decodes Nintendo Switch MSBT message containers:
- Reads section headers: `LBL1` (label hash table and string identifiers), `TXT2` (UTF-16 LE encoded string values), and optional `ATR1` attributes.
- Maps internal game label keys (e.g., `MPID_Cai`, `MJID_Lord`, `MIID_IronSword`, `MSID_Vantage`) to clean, localized string values with control sequences stripped.

### Unwired Item Table Codec Source (`item_table.rs`)

This source file contains an `ItemTableReader`, but the current binary does not declare
or call its module. `main.rs` records `native_item_table_unavailable`; its diagnostic
mentions name-based classification, but the actual item entries have `kind: None` and
the binary exporter uses `ItemKind::Other`. The unused reader contains the following logic:
- Directly decodes fixed-stride binary records (`count`, `stride`, header offsets).
- Extracts null-terminated canonical item identifiers (`IID_*`, `MIID_*`).
- Maps raw weapon type bytes into strongly-typed `ItemKind` enum discriminants (`Sword`, `Lance`, `Axe`, `Bow`, `Fist`, `Magic`, `Staff`, `Item`, etc.).

### Dual-Pipeline Catalog Exporter (`export.rs`)

The exporter processes parsed entities and outputs artifacts in the desired format:
- **Zero-Copy Production Archive (`catalog.rkyv`)**:
  Serializes entity definitions (`units`, `jobs`, `items`, `skills`, `flags`) into zero-copy binary archives using `rkyv`. This allows `fefw-assets::CatalogResolver` to load and query localized data on-demand with minimal startup time and zero runtime deserialization overhead.
- **Human-Readable Inspection Format (`*.yml`)**:
  When requested via `--format yaml` or `--format all`, generates entity YAML files (`flags.yml`, `items.yml`, `jobs.yml`, `skills.yml`, `units.yml`) keyed by 8-character lowercase hexadecimal FNV-1 hashes for debugging and inspection. The exporter writes `supports.yml` only for nonempty support character input; the current CLI passes an empty map, so it does not generate that file.
- **Tracked Common Catalog (`data/common/`)**:
  `data/common/support_topology.yml` is the tracked, language-free source of truth: support pairs with their rank flag hashes, the 32-bit support point hashes, and the canonical support id to unit PID hash mapping. `fefw-extractor common` compiles it into `data/common/common.rkyv` (layout version `COMMON_CATALOG_FORMAT_VERSION`). The `extract` command never writes `common.rkyv`; only `common` does, and it refuses to write an archive whose topology or character mapping is empty. Every mapping's `pid_hash` is re-derived from its recorded `pid` and rejected on mismatch, so a hand edit cannot silently bind a bond to the wrong unit.

### Structured Extraction Diagnostics (`diagnostics.rs`)

Every skipped, fallback, or corrupted field is captured in a structured `ExtractionReport`:
- Records pipeline stage, error/warning reason, recommended action, entity identifier / path context, and a sample preview value.
- Provides per-field logging through `tracing` during extraction.
- Emits a final summary of error and warning counts before the tool terminates, ensuring extraction issues are surfaced clearly.

---

## 3. CLI Commands & Options

The extractor exposes two subcommands.

### `extract`

```bash
fefw-extractor extract --rom <ROMFS_DIR> [--out <OUTPUT_DIR>] [--lang <LANG>] [--format <rkyv|yaml|all>]
```

| Argument | Description | Default |
| :--- | :--- | :--- |
| `-r, --rom <PATH>` | Path to dumped RomFS folder containing `Msg/` and `GameData/` | *(Required)* |
| `-o, --out <PATH>` | Destination output root directory | `crates/fefw-assets/data` |
| `-l, --lang <LANG>` | Target language code (`en`, `ja`, `zh`, etc.). Extracts all if omitted | All languages |
| `-f, --format <FMT>` | Output format: `rkyv` (binary archive), `yaml` (inspection YAML), or `all` | `rkyv` |

### `common`

```bash
fefw-extractor common [--source <DIR>] [--out <DIR>]
```

| Argument | Description | Default |
| :--- | :--- | :--- |
| `--source <PATH>` | Directory holding `support_topology.yml` | `crates/fefw-assets/data/common` |
| `--out <PATH>` | Archive output directory | The `--source` directory |

Relative defaults resolve against the current directory, so run it from the workspace root. The command writes `common.rkyv` through `.tmp` + rename and fails instead of writing an archive whose pairs, support points, or character mapping came out empty.

---

## 4. Dependency Boundaries

```text
fefw-extractor → fefw-core (Result, errors, hashing)
               → fefw-assets (ItemKind, catalog model, rkyv schemas)
               ↘ no UI, no CLI adapter dependencies
```

- `fefw-extractor` operates strictly as an offline asset generator.
- `fefw-core`, `fefw-ui`, and `fefw-cli` do not depend on `fefw-extractor`.

---

## 5. Source Files

| Path (`crates/fefw-extractor/`) | Responsibility |
| :--- | :--- |
| `src/main.rs` | CLI entry point, argument parsing via `clap`, extraction pipeline orchestration |
| `src/romfs.rs` | RomFS directory layout validation and path resolution |
| `src/msbt.rs` | Nintendo MSBT binary message catalog parser (UTF-16 LE, label tables) |
| `src/item_table.rs` | Existing `ItemTableReader` codec source; not used by the current extraction command |
| `src/export.rs` | Dual-pipeline catalog generator (`catalog.rkyv` archives & YAML inspection files) and `compile_common_catalog` (`support_topology.yml` → `common.rkyv`) |
| `src/diagnostics.rs` | `ExtractionReport` structured field diagnostics and final count summary |
| `tests/extraction_logging.rs` | CLI regression test validating diagnostic logging for missing and fallback fields |
