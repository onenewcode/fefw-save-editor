# Architecture — Asset Extraction Tool (`crates/fefw-extractor`)

`fefw-extractor` is an offline extraction and packaging CLI tool. It inspects dumped Nintendo Switch RomFS assets, parses binary message catalogs and game tables, and compiles game catalog data into zero-copy binary archives (`catalog.rkyv`) and optional human-readable inspection YAML files consumed by `fefw-assets`.

---

## 1. Extraction Pipeline

```mermaid
flowchart TD
    RomFS["Dumped Switch RomFS<br/>(Msg/ & GameData/)"] --> Traversal["romfs::RomFsReader<br/>Layout validation"]
    Traversal --> MSBT["msbt::MsbtParser<br/>(Msg/<lang>/*.msbt)"]
    Traversal --> ItemBin["item_table::ItemTableReader<br/>(GameData/Item.bin)"]
    MSBT --> Bundler["export::DualCatalogExporter"]
    ItemBin --> Bundler
    Bundler --> Diag["diagnostics::ExtractionReport<br/>(Field-level warnings & summary)"]
    Bundler --> Rkyv["data/<lang>/catalog.rkyv<br/>(Zero-copy production archive)"]
    Bundler --> Yaml["data/<lang>/*.yml<br/>(Optional inspection format)"]
    Bundler --> Common["data/common/common.rkyv<br/>(Language-free support topology)"]
```

---

## 2. Pipeline Components

### RomFS Layout & Discovery (`romfs.rs`)

The RomFS reader inspects dumped filesystem trees and verifies critical engine directories:
- `Msg/<lang>/`: Localized text strings encoded in Nintendo MSBT binary files (`Person.msbt`, `Job.msbt`, `Item.msbt`, `Skill.msbt`, `Support.msbt`).
- `GameData/`: Binary parameter and structural tables (`Item.bin`).

### Binary Message Catalog Parser (`msbt.rs`)

Decodes Nintendo Switch MSBT message containers:
- Reads section headers: `LBL1` (label hash table and string identifiers), `TXT2` (UTF-16 LE encoded string values), and optional `ATR1` attributes.
- Maps internal game label keys (e.g., `MPID_Cai`, `MJID_Lord`, `MIID_IronSword`, `MSID_Vantage`) to clean, localized string values with control sequences stripped.

### Binary Item Table Codec (`item_table.rs`)

Parses Nintendo Switch `GameData/Item.bin` binary parameter tables:
- Directly decodes fixed-stride binary records (`count`, `stride`, header offsets).
- Extracts null-terminated canonical item identifiers (`IID_*`, `MIID_*`).
- Maps raw weapon type bytes into strongly-typed `ItemKind` enum discriminants (`Sword`, `Lance`, `Axe`, `Bow`, `Fist`, `Magic`, `Staff`, `Item`, etc.).

### Dual-Pipeline Catalog Exporter (`export.rs`)

The exporter processes parsed entities and outputs artifacts in the desired format:
- **Zero-Copy Production Archive (`catalog.rkyv`)**:
  Serializes entity definitions (`units`, `jobs`, `items`, `skills`, `flags`) into zero-copy binary archives using `rkyv`. This allows `fefw-assets::CatalogResolver` to load and query localized data on-demand with minimal startup time and zero runtime deserialization overhead.
- **Human-Readable Inspection Format (`*.yml`)**:
  When requested via `--format yaml` or `--format all`, generates individual YAML files (`flags.yml`, `items.yml`, `jobs.yml`, `skills.yml`, `supports.yml`, `units.yml`) keyed by 8-character lowercase hexadecimal FNV-1 hashes for debugging and inspection.
- **Common Support Topology Archive (`data/common/common.rkyv`)**:
  Extracts language-agnostic pair identifiers, rank thresholds, and 32-bit conversation flag hashes into a shared topology archive.

### Structured Extraction Diagnostics (`diagnostics.rs`)

Every skipped, fallback, or corrupted field is captured in a structured `ExtractionReport`:
- Records pipeline stage, error/warning reason, recommended action, entity identifier / path context, and a sample preview value.
- Provides per-field logging through `tracing` during extraction.
- Emits a final summary of error and warning counts before the tool terminates, ensuring extraction issues are surfaced clearly.

---

## 3. CLI Command & Options

The extractor is invoked via the `extract` subcommand:

```bash
fefw-extractor extract --rom <ROMFS_DIR> [--out <OUTPUT_DIR>] [--lang <LANG>] [--format <rkyv|yaml|all>]
```

| Argument | Description | Default |
| :--- | :--- | :--- |
| `-r, --rom <PATH>` | Path to dumped RomFS folder containing `Msg/` and `GameData/` | *(Required)* |
| `-o, --out <PATH>` | Destination output root directory | `crates/fefw-assets/data` |
| `-l, --lang <LANG>` | Target language code (`en`, `ja`, `zh`, etc.). Extracts all if omitted | All languages |
| `-f, --format <FMT>` | Output format: `rkyv` (binary archive), `yaml` (inspection YAML), or `all` | `rkyv` |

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
| `src/item_table.rs` | Binary decoder for `GameData/Item.bin` item category tables |
| `src/export.rs` | Dual-pipeline catalog generator (`catalog.rkyv` archives & YAML inspection files) |
| `src/diagnostics.rs` | `ExtractionReport` structured field diagnostics and final count summary |
| `tests/extraction_logging.rs` | CLI regression test validating diagnostic logging for missing and fallback fields |
