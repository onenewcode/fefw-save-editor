# Architecture — Asset Extraction Tool (`crates/fefw-extractor`)

`fefw-extractor` is an offline extraction and packaging CLI tool. It inspects dumped Nintendo Switch RomFS assets, parses message catalogs, extracts GameData identifiers, and compiles localized catalog data into zero-copy binary archives (`catalog.rkyv`) consumed by `fefw-assets`. It has two subcommand groups: `extract` groups entities by canonical identifier prefixes and writes `data/<lang>/` only, and `data` packs, verifies, fetches, and uploads the released catalog archive. `extract` also decodes native `GameData/Item.bin` records to supply item kinds; when that table is missing or unreadable, the binary exporter falls back to `ItemKind::Other`.

The tool emits no textual catalog format: every extracted artifact is an `rkyv` archive. The language-free topology archive (`data/common/common.rkyv`) is not generated here; it is published as part of the same fetched catalog release asset.

---

## 1. Extraction Pipeline

```mermaid
flowchart TD
    RomFS["Dumped Switch RomFS<br/>(Msg/ & GameData/)"] --> Traversal["romfs::RomFsExtractor<br/>Language and identifier discovery"]
    Traversal --> MSBT["MSBT message parsing<br/>(Msg/<lang>/*.msbt)"]
    Traversal --> Identifiers["GameData strings and canonical identifiers"]
    Traversal --> ItemTable["Native GameData/Item.bin<br/>item kinds"]
    MSBT --> Bundler["export::CatalogExporter"]
    Identifiers --> Grouping["Group entities by canonical identifier prefix"]
    Grouping --> Bundler
    ItemTable --> Bundler
    Bundler --> Diag["diagnostics::ExtractionReport<br/>(Field-level warnings & summary)"]
    Bundler --> Rkyv["data/<lang>/catalog.rkyv<br/>(Zero-copy production archive)"]
```

---

## 2. Pipeline Components

### RomFS Layout & Discovery (`romfs.rs`)

The RomFS extractor discovers language packs and identifiers in dumped filesystem trees:
- `Msg/<lang>/`: Localized text strings encoded in Nintendo MSBT binary files (`Person.msbt`, `Job.msbt`, `Item.msbt`, `Skill.msbt`, `Support.msbt`).
- `GameData/`: Embedded strings and identifiers used to build localized catalog entries. Top-level `GameData/*.bin` files supply identifiers, and `GameData/Item.bin` supplies native item parameter records (item kinds).

### Binary Message Catalog Parser (`msbt.rs`)

Decodes Nintendo Switch MSBT message containers:
- Reads section headers: `LBL1` (label hash table and string identifiers), `TXT2` (UTF-16 LE encoded string values), and optional `ATR1` attributes.
- Maps internal game label keys (e.g., `MPID_Cai`, `MJID_Lord`, `MIID_IronSword`, `MSID_Vantage`) to clean, localized string values with control sequences stripped.

### Native Item Table Codec (`item_table.rs`)

Bounded identifier/kind scan for `GameData/Item.bin`; `romfs::RomFsExtractor::load_item_table`
reads the file and records a diagnostic instead of failing extraction when the table is missing,
unreadable, or empty:
- Scans for `IID_`/`MIID_` identifiers and reads the native type byte that follows each
  null-terminated identifier.
- Maps raw weapon type bytes into strongly-typed `ItemKind` enum discriminants via
  `ItemKind::from_raw_type` (`Sword`, `Lance`, `Axe`, `Bow`, `Fist`, `Magic`, `Staff`, `Item`, etc.).
- A truncated identifier/type pair is recorded as a `truncated_item_kind` diagnostic and skipped.
- Identifiers without a native record keep `kind: None`, so the binary exporter falls back to
  `ItemKind::Other`.

### Zero-Copy Catalog Exporter (`export.rs`)

`export::CatalogExporter::export_language_bundle` serializes one language bundle into
`data/<lang>/catalog.rkyv` with `rkyv`:
- Builds `LanguageCatalogArchive` tables (`units`, `jobs`, `items`, `skills`, `flags`, and
  `support_chars`) from the parsed entity maps, then sorts their indices so binary-search queries
  work without runtime deserialization. `fefw-assets::CatalogResolver` loads these archives
  directly and with minimal startup cost.
- Rejects an unsafe language code before creating any directory, so an extracted catalog can never
  escape the output root or collide with the reserved `common/` topology directory.
- Records a diagnostic for every entity whose hash or identifier cannot be turned into a valid
  archive entry instead of aborting the whole language: an invalid hash is skipped, while a missing
  identifier or kind falls back to an empty identifier or the table's default kind.
- Writes only the archive; the command has no textual inspection output.

### Catalog Data Release Tooling (`data.rs`)

`fefw-extractor data` owns the published catalog archive lifecycle. The generated catalog is
not tracked by Git, so the tool is the only supported way to publish and install it:

- `pack` scans `crates/fefw-assets/data`, hashes every file, and writes
  `fefw-assets-data.tar.zst` (`manifest.json` plus the `data/` tree, Zstandard-compressed tar)
  and its detached `.sha256`.
- `verify` re-reads an archive or the installed catalog and rejects checksum, length,
  manifest, unexpected-file, and path-escape problems.
- `fetch` resolves a release, downloads the asset through the GitHub API asset endpoint,
  verifies the detached checksum, and installs the catalog through a sibling staging
  directory that is renamed into place.
- `upload` creates the release when needed and publishes both assets, replacing a previous
  asset of the same name.

HTTP is delegated to the system `curl` binary and credentials come from `GITHUB_TOKEN`,
`GH_TOKEN`, or `gh auth token`, so the tool adds no TLS or HTTP crate to the workspace.

### Structured Extraction Diagnostics (`diagnostics.rs`)

Every skipped, fallback, or corrupted field is captured in a structured `ExtractionReport`:
- Records pipeline stage, error/warning reason, recommended action, entity identifier / path context, and a sample preview value.
- Provides per-field logging through `tracing` during extraction.
- Emits a final summary of error and warning counts before the tool terminates, ensuring extraction issues are surfaced clearly.
- Keeps examples bounded per `(severity, stage, reason)` key while counting every occurrence, and
  deduplicates fatal entries so one aborted export reports one `error` diagnostic.
- Restricts language codes to a single non-reserved path component before writing
  `data/<lang>/`, so `data/common/` stays language-free catalog data.

`fefw-extractor` records each ignored, failed, and fallback field with a stage, reason, action,
path/identifier context, and example value. MSBT source and decompression output are capped at
64 MiB, and label bucket, member, and text offset counts are bounded by the MSBT file length.
Fatal export errors produce one `ExtractionReport` error diagnostic before the CLI exits with a
nonzero status.

---

## 3. CLI Commands & Options

The extractor exposes the `extract` and `data` subcommand groups.

### `extract`

```bash
fefw-extractor extract --rom <ROMFS_DIR> [--out <OUTPUT_DIR>] [--lang <LANG>]
```

| Argument | Description | Default |
| :--- | :--- | :--- |
| `-r, --rom <PATH>` | Path to dumped RomFS folder containing `Msg/` and `GameData/` | *(Required)* |
| `-o, --out <PATH>` | Destination output root directory | `crates/fefw-assets/data` |
| `-l, --lang <LANG>` | Target language code (`en`, `ja`, `zh`, etc.). Extracts all if omitted | All languages |

Each run writes one `catalog.rkyv` archive per selected language. It never writes `data/common/`
and has no output-format switch: the zero-copy archive is the only catalog artifact.

### `data`

`data` has the `pack`, `verify`, `fetch`, and `upload` subcommands described above. Relative
defaults resolve against the current directory, so run it from the workspace root.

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
| `src/item_table.rs` | Bounded `GameData/Item.bin` identifier/kind scan used by the extraction command |
| `src/export.rs` | Zero-copy `catalog.rkyv` archive generator for one language bundle |
| `src/data.rs` | Catalog release archive: manifest, pack/verify/install, and GitHub Release fetch/upload via `curl` |
| `src/diagnostics.rs` | `ExtractionReport` structured field diagnostics and final count summary |
| `tests/extraction_logging.rs` | CLI regression test validating diagnostic logging, native item kinds, and language guards |
