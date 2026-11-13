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
  identifiers, rank thresholds, and 32-bit flag hashes. No human-language strings are stored.
- `data/<lang>/` holds localized dictionaries keyed by 8-character lowercase hex FNV-1
  hashes. It supports a dual-pipeline architecture:
  - Zero-copy binary archives (`catalog.rkyv`) as the default production runtime format.
  - Human-readable `.yml` files (`flags`, `items`, `jobs`, `skills`, `supports`, `units`)
    produced optionally via `--format yaml` or `--format all` for manual inspection and troubleshooting.
- `CatalogResolver` operates under a strict **No-Fallback** architecture:
  entities missing from the active language return explicit placeholders
  (`Unknown Unit 0x...` or the raw key) rather than silently falling back to a different language.
- `CatalogResolver` validates each `rkyv` root once in `load_language` / `load_common`; query
  methods then borrow the validated immutable archive without re-running validation. Display
  lookups return borrowed views, and name helpers return `Cow<str>` so only fallback names allocate.
  Support-pair topology is materialized into owned lookup tables at load time.
- Dynamic asset resolution is handled by `AssetLocator`: prioritizing `FEFW_DATA_DIR`
  override, executable bundle resource paths (`Contents/Resources/data` or `./data`), and
  workspace development directories. UI locale packs and i18n are owned separately by `fefw-ui`.

## Source files

| Path | Contents |
| :--- | :--- |
| `crates/fefw-assets/src/catalog/resolver.rs` | `CatalogResolver` on-demand zero-copy `rkyv` binary catalog engine & `find_data_dir` discovery |
| `crates/fefw-assets/src/catalog/common.rs` | language-free domain enums (`Discipline`, `MasteryGrade`, `SkillListSlot`, `ItemKind`, `FlagCategory`) and EXP thresholds |
| `crates/fefw-assets/src/catalog/model.rs` | `rkyv`-archived display metadata models, `LanguageCatalogArchive`, and `CommonCatalogArchive` |
| `crates/fefw-assets/src/locator.rs` | `AssetLocator` dynamic catalog data directory resolution (`resolve_data_dir`) |
| `crates/fefw-assets/src/error.rs` | `AssetError` (`Io`, `CatalogNotFound`, `Corrupted`) |
| `crates/fefw-assets/data/common/` | `common.rkyv` (language-free zero-copy topology archive) |
| `crates/fefw-assets/data/<lang>/` | `catalog.rkyv` (runtime zero-copy archive) and optional `*.yml` (inspection files) |
| `crates/fefw-extractor/src/diagnostics.rs` | `ExtractionReport`: field-level ignored/failed/fallback logs and severity/count summary |
| `crates/fefw-extractor/src/{romfs,msbt,export}.rs` | RomFS/MSBT → `catalog.rkyv` & YAML inspection extractor (configurable via `--lang`, `--out`, `--format`); each module reports skipped and recovered fields |
| `crates/fefw-extractor/tests/extraction_logging.rs` | CLI regression test asserting diagnostic reasons for missing, ignored, and failed fields |

`fefw-extractor` records each ignored, failed, and fallback field with a stage, reason, action,
path/identifier context, and example value. `ExtractionReport` emits per-field diagnostics and a
final count summary; fatal export errors are logged before the CLI exits.
