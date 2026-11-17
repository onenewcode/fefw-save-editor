# Architecture — Game Catalog Data (`fefw-assets`)

Entity data and game catalog tables extracted from RomFS are owned by `fefw-assets`. `fefw-core` is purely language-free;
adapters (`fefw-ui` and `fefw-cli`) consume `fefw-assets` to resolve localized entity display names on demand:

```mermaid
flowchart LR
    RomFS["Switch RomFS dump"] -->|"fefw-extractor extract"| Dual["data/<lang>/catalog.rkyv (runtime)<br/>data/<lang>/*.yml (optional inspection)"]
    Common["data/common/common.rkyv<br/>(zero-copy support topology)"]
    Common --> Catalog["fefw-assets::catalog::CatalogResolver"]
    Dual --> Catalog
    UI["fefw-ui / fefw-cli"] -->|"load_language on-demand"| Catalog
```

- `data/common/common.rkyv` is the language-agnostic zero-copy topology archive: canonical pair
  identifiers, rank thresholds, 32-bit flag hashes, and the canonical support id to unit PID hash
  mapping (`support_char_pids`) that lets a bond resolve its participants' names from the active
  language catalog. Canonical support ids are English names and each mapping also records the PID
  it was derived from, but no localized display name is stored. The archive carries
  `format_version` (`COMMON_CATALOG_FORMAT_VERSION`): an archive from another layout generation is
  rejected with an explicit "regenerate the catalog data" message instead of an `rkyv` pointer
  error. `load_language` treats an unusable `common.rkyv` as auxiliary, so localized unit, item and
  class names still load while bonds fall back to their canonical ids.
- `data/<lang>/` holds localized dictionaries keyed by 8-character lowercase hex FNV-1
  hashes. It supports a dual-pipeline architecture:
  - Zero-copy binary archives (`catalog.rkyv`) as the default production runtime format.
  - Human-readable `.yml` files (`flags`, `items`, `jobs`, `skills`, `supports`, `units`)
    produced optionally via `--format yaml` or `--format all` for manual inspection and troubleshooting.
- `CatalogResolver` operates under a strict **No-Fallback** architecture:
  entities missing from the active language return explicit placeholders
  (`Unknown Unit 0x...` or the raw key) rather than silently falling back to a different language.
- Choice queries used by record creation keep to real game identities:
  `character_choices()` derives the playable cast from `support_char_pids` (canonical id → PID
  hash, named by the active language) and returns an empty list when that language-free mapping
  is unavailable, instead of exposing every named unit as a potential character.
  `class_choices()` offers one row per display name and only accepts native identifiers (the
  catalog's derived Latin aliases such as `JID_Hunter` hash a different string than the class id
  stored in records). Restricting to native ids also makes the offered hash set identical in
  every shipped language. Both lists are sorted by localized name and re-derived per language
  load.
- `CatalogResolver` validates each `rkyv` root once in `load_language` / `load_common`, including
  the strictly ascending, duplicate-free sort order required by binary-search queries; query
  methods then borrow the validated immutable archive without re-running validation. Display
  lookups return borrowed views, and name helpers return `Cow<str>` so only fallback names allocate. Support-pair
  topology is materialized into owned lookup tables at load time. A failed load leaves the
  previously loaded catalog intact.
- Dynamic asset resolution is handled by `AssetLocator`: prioritizing `FEFW_DATA_DIR`
  override, executable bundle resource paths (`Contents/Resources/data` or `./data`),
  workspace development directories, and platform-standard data directories. An invalid
  explicit override returns an I/O error with the configured path; UI locale packs and i18n
  are owned separately by `fefw-ui`.

## Source files

| Path | Contents |
| :--- | :--- |
| `crates/fefw-assets/src/catalog/resolver.rs` | `CatalogResolver` on-demand zero-copy `rkyv` binary catalog engine, `find_data_dir` discovery, and archive validation |
| `crates/fefw-assets/src/catalog/common.rs` | language-free domain enums (`Discipline`, `MasteryGrade`, `SkillListSlot`, `ItemKind`, `FlagCategory`) and EXP thresholds |
| `crates/fefw-assets/src/catalog/model.rs` | `rkyv`-archived display metadata models, `LanguageCatalogArchive`, and `CommonCatalogArchive` |
| `crates/fefw-assets/src/locator.rs` | `AssetLocator` data directory resolution with explicit override and ordered discovery |
| `crates/fefw-assets/src/catalog/mod.rs` | catalog module exports |
| `crates/fefw-assets/src/lib.rs` | crate-level catalog, enum, error, and locator exports |
| `crates/fefw-assets/src/error.rs` | `AssetError` (`Io`, `CatalogNotFound`, `Corrupted`) |
| `crates/fefw-assets/catalog-source/support_topology.yml` | Tracked language-free support topology source; `fefw-extractor common` compiles it into `data/common/common.rkyv` |
| `crates/fefw-assets/build.rs` | Build-time guard that fails compilation when the fetched catalog data is missing |
| `crates/fefw-assets/data/common/` | `common.rkyv` (compiled zero-copy topology archive), fetched from the release asset |
| `crates/fefw-assets/data/<lang>/` | `catalog.rkyv` (runtime zero-copy archive) and optional `*.yml` (inspection files), fetched from the release asset |

## Data distribution

The generated catalog is **not tracked by Git**. It is published as the
`fefw-assets-data.tar.zst` GitHub Release asset (with a detached `.sha256`) and fetched into
`crates/fefw-assets/data/` before a build can succeed:

- `crates/fefw-assets/build.rs` fails the build when `data/common/common.rkyv` or every
  `data/<lang>/catalog.rkyv` is absent. The error names the fetch commands. `FEFW_DATA_DIR`
  points the check (and the runtime locator) at an existing catalog; `FEFW_DATA_BOOTSTRAP`
  is the narrow escape hatch used by `tools/fetch_data.sh`, because the fetch command itself
  lives in `fefw-extractor`, which depends on this crate.
- `fefw-extractor data pack` writes `fefw-assets-data.tar.zst` plus its `.sha256`; the archive
  holds `manifest.json` (archive layout version, generator, `COMMON_CATALOG_FORMAT_VERSION`,
  sorted language list, and a SHA-256 and byte length per file) followed by the `data/` tree.
- `fefw-extractor data verify` re-reads an archive, or the installed catalog, and rejects a
  checksum, length, or manifest mismatch, an unexpected file, or a path outside `data/`.
- `fefw-extractor data fetch` resolves a release (explicit `--tag`, `FEFW_DATA_RELEASE_TAG`,
  or the newest release carrying the asset), downloads through the GitHub API asset endpoint
  with the `GITHUB_TOKEN`/`GH_TOKEN`/`gh auth token` credential, verifies the detached
  checksum, and installs the catalog into a sibling staging directory that is renamed into
  place, so an interrupted install never leaves a half-written catalog.
- `fefw-extractor data upload --tag <tag>` creates the release when needed and publishes the
  archive and checksum, replacing an existing asset of the same name.
- `fefw-extractor data export-topology` regenerates the tracked
  `crates/fefw-assets/catalog-source/support_topology.yml` from a fetched
  `data/common/common.rkyv`. `fefw-extractor common` compiles that tracked source back into
  `data/common/common.rkyv`; `tests/catalog_source_roundtrip.rs` proves the shipped archive is
  byte-identical to the archive rebuilt from the tracked source.

`tools/fetch_data.sh` wraps the bootstrap path (`FEFW_DATA_BOOTSTRAP=1 cargo run -p
fefw-extractor -- data fetch`) for a fresh checkout and for CI.
