# Architecture — Asset Extraction Tool (`crates/fefw-extractor`)

`fefw-extractor` handles local extraction and catalog release management. The `extract`
command reads an unpacked Nintendo Switch RomFS, groups entities by identifier prefix, and
joins them with localized messages and item kinds. It writes zero-copy `catalog.rkyv` archives
for `fefw-assets`. The `data` subcommands pack, verify, fetch, and upload the catalog bundle.

`catalog.rkyv` is the sole extraction format. The fetched catalog bundle also supplies the
language-free topology archive (`data/common/common.rkyv`).

---

## 1. Extraction Pipeline

```mermaid
flowchart TD
    RomFS["Dumped Switch RomFS<br/>(Msg/ & GameData/)"] --> Traversal["romfs::RomFsExtractor<br/>Language and identifier discovery"]
    Traversal --> MSBT["MSBT message parsing<br/>(.msbt and .msbt.zst)"]
    Traversal --> Identifiers["GameData strings and canonical identifiers"]
    Traversal --> ItemTable["GameData/Item.bin<br/>item kind scan"]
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

The RomFS extractor discovers language packs and identifiers in unpacked directory trees.

- `Msg/<lang>/` holds localized messages in `.msbt` and `.msbt.zst` files. Discovery accepts
  basenames containing `.msbt` with extension `msbt` or `zst`. Message paths are sorted before
  merging, and the first value for a label wins across files.
- Top-level `GameData/*.bin` files supply identifier candidates from NUL-separated UTF-8
  chunks that pass length and character filters. The extraction command also derives
  `PID_`, `JID_`, `IID_`, and `SID_` aliases from their `M`-prefixed forms.

### Binary Message Catalog Parser (`msbt.rs`)

Source files and Zstandard decompression output have independent 64 MiB limits. The parser
accepts `MsgStdBn` and `MsgStrt2` magic and uses header bytes at `0x0C` and `0x0A` to choose
UTF-16LE or UTF-8 text. It reads numeric fields as little-endian.

- Locates `LBL1` and `TXT2` by scanning the section region, which starts after the 32-byte
  file header, so marker-like bytes in the header padding are not taken for sections. Each
  section's body is bounded by the `u32` length declared in its header (falling back to the
  file length when the declared length is zero or out of range), so label buckets, members
  and text offsets only read within their own section. The parser ignores `ATR1` attributes.
- Pairs label indices in `LBL1` with text in `TXT2`. The decoder advances once: on `0x0E` it
  skips the complete control record (record type plus declared argument length) before
  recognizing the terminator, so a NUL inside a control header or payload no longer ends the
  string early.

### Native Item Kind Scan (`item_table.rs`)

`RomFsExtractor::load_item_table` reads `GameData/Item.bin` and continues with a diagnostic if
the input is missing, unreadable, or yields an empty table.

- Scans for `IID_` and `MIID_` candidates. The scan stops the identifier at the first byte
  outside ASCII graphic characters and treats the next byte as its native type. An absent
  type byte yields `truncated_item_kind` and the candidate is skipped.
- Classifies native type bytes via `ItemKind::from_raw_type` and keeps the first result for
  each exact identifier. An unknown type byte or an item with no exact match exports as
  `ItemKind::Other`, stored as `Item`.

### Zero-Copy Catalog Exporter (`export.rs`)

`export::CatalogExporter::export_language_bundle` serializes a `LanguageCatalogArchive` to
`<out>/<lang>/catalog.rkyv` with `rkyv`.

- Converts the intermediate hexadecimal entity keys to `u32` hashes and sorts the `units`,
  `jobs`, `items`, `skills`, and `flags` tables by hash for binary search. The archive schema
  also has a `support_chars` table, which `extract` leaves empty.
- Checks that the language code is one normal path component and excludes `common`
  case-insensitively. This is a lexical check. Existing output entries resolve through the
  filesystem.
- Skips invalid hashes with a diagnostic and applies table-specific defaults for absent
  metadata. It serializes and writes each language archive directly to its final path.
  An error stops later exports, with earlier archives already written.

### Catalog Data Release Tooling (`data.rs`)

`fefw-extractor data` manages the catalog bundle distributed through GitHub Releases.

- `pack` requires `common/common.rkyv` and at least one language archive by file name. It
  hashes the visible regular files and writes `fefw-assets-data.tar.zst` (`manifest.json`
  plus the `data/` tree in a Zstandard-compressed tar) and its detached `.sha256`. Before
  publishing the pair, it checks the common layout version and loads the common archive and
  each language through the runtime resolver.
- `verify --archive` checks entry paths and compares file lengths and digests with the
  embedded manifest. For an installed directory, `verify` builds a manifest from the
  current files and checks a second read against that scan.
- `fetch` uses `--tag` or `FEFW_DATA_RELEASE_TAG` when supplied. Otherwise it checks the latest
  release and queries the first 30 list results when that request returns an explicit 404 or
  succeeds without the asset. Authenticated downloads use the GitHub API asset endpoint. Anonymous downloads use
  the asset's browser URL. `fetch` checks the detached checksum when present. On its absence,
  it warns and proceeds with manifest verification. The installer verifies files in a sibling
  staging directory and validates runtime loading, renames any existing install to a retired path, then renames staging into
  place. If the last rename fails, it attempts to restore the retired directory. `pack` and
  `install_archive` first call `recover_interrupted_install`, which restores a `.retired-*`
  copy when a hard kill left the data directory missing and clears stale `.staging-*`/
  `.retired-*` siblings, so install and packaging are reentrant.
- `upload` validates the archive, checksum, and canonical asset names before changing a release.
  It creates the release when needed and replaces the archive before the checksum. Application
  releases attach the original catalog archive and checksum pinned by their build configuration
  after all platform builds pass; they do not repack the catalog.

HTTP is delegated to the system `curl` binary and credentials come from `GITHUB_TOKEN`,
`GH_TOKEN`, or `gh auth token`, so the tool adds no TLS or HTTP crate to the workspace.

### Structured Extraction Diagnostics (`diagnostics.rs`)

`ExtractionReport` records selected ignored, failed, and fallback events from discovery,
parsing, and export. It records a stage, reason, action, and contextual detail for each
reported event. MSBT parser events are transferred to the report after each file is processed.

Individual events go through `tracing`. The final summary includes totals, counts by
`(severity, stage, reason)`, and up to 12 examples per key. Counts reflect recorded events,
including batched occurrences. If an extraction error reaches `run_extract` without a fatal
entry, it records a generic fatal diagnostic before logging the summary and returning the
error to the CLI.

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
| `-l, --lang <LANG>` | Filter by normalized language code (`en`, `ja`, `zh`, etc.), ignoring ASCII case | All discovered language codes |

The language code `common` is reserved. Fetched data supplies the language-free topology
archive in that directory.

### `data`

The default data directory for the `data` subcommands is `FEFW_DATA_DIR` when set, otherwise
`crates/fefw-assets/data` relative to the current directory. `data verify` checks that directory
when called without arguments and accepts either `--data` or `--archive` for an explicit target.
`data pack` defaults to writing the bundle next to the data directory. `data upload` looks
there by default.

---

## 4. Dependency Boundaries

```text
fefw-extractor → fefw-core (Result, errors, little-endian reads, identifier hashing)
               → fefw-assets (ItemKind, catalog model, rkyv schemas)
               → sha2 (catalog release manifest and archive digests)
               ↘ no UI, no CLI adapter dependencies
```

- `extract`, `data pack`, and `data verify` operate on local files. `data fetch` and `data upload` contact GitHub.
- `fefw-core`, `fefw-ui`, and `fefw-cli` do not depend on `fefw-extractor`.

---

## 5. Source Files

| Path (`crates/fefw-extractor/`) | Responsibility |
| :--- | :--- |
| `src/main.rs` | CLI entry point, argument parsing via `clap`, extraction pipeline orchestration |
| `src/romfs.rs` | RomFS path resolution, language discovery, message merging, and GameData scans |
| `src/msbt.rs` | Nintendo MSBT marker scan, UTF-8 and UTF-16LE decoding, and parser diagnostics |
| `src/item_table.rs` | `GameData/Item.bin` identifier and adjacent type-byte scan |
| `src/export.rs` | Zero-copy `catalog.rkyv` archive generator for one language bundle |
| `src/data.rs` | Catalog release archive: manifest, pack/verify/install, and GitHub Release fetch/upload via `curl` |
| `src/diagnostics.rs` | `ExtractionReport` structured field diagnostics and final count summary |
| `tests/extraction_logging.rs` | CLI regression test validating diagnostic logging, native item kinds, and language guards |
