# Architecture — Presentation Assets & i18n (`fefw-assets`)

Entity data and UI strings are owned by `fefw-assets`. `fefw-core` is purely language-free;
adapters (`fefw-ui` and `fefw-cli`) consume `fefw-assets` to resolve localized display names
and interface strings on demand:

```mermaid
flowchart LR
    RomFS["Switch RomFS dump"] -->|"fefw-extractor extract"| Dual["data/<lang>/catalog.rkyv (runtime)<br/>data/<lang>/*.yml (optional inspection)"]
    Common["data/common/common.rkyv<br/>(zero-copy support topology)"]
    Common --> Catalog["fefw-assets::catalog::CatalogResolver"]
    Dual --> Catalog
    UI["fefw-ui / fefw-cli"] -->|"load_language on-demand"| Catalog
    Locales["locales/{en-US,ja-JP,zh-CN}.yml"] --> UiI18n["fefw-assets::i18n::UiI18n"]
    UI -->|"t(key) (No-Fallback)"| UiI18n
```

- `data/common/common.rkyv` is the language-agnostic zero-copy topology archive: canonical pair
  identifiers, rank thresholds, and 32-bit flag hashes. No human-language strings and zero runtime allocations.
- `data/<lang>/` holds localized dictionaries keyed by 8-character lowercase hex FNV-1
  hashes. It supports a dual-pipeline architecture:
  - Zero-copy binary archives (`catalog.rkyv`) as the default production runtime format.
  - Human-readable `.yml` files (`flags`, `items`, `jobs`, `skills`, `supports`, `units`)
    produced optionally via `--format yaml` or `--format all` for manual inspection and troubleshooting.
- Both `CatalogResolver` and `UiI18n` operate under a strict **No-Fallback** architecture:
  entities or strings missing from the active language return explicit placeholders
  (`Unknown Unit 0x...` or the raw key) rather than silently falling back to a different language.
- Dynamic asset resolution is handled by `AssetLocator`: prioritizing `FEFW_DATA_DIR`
  overrides, executable bundle resource paths (`Contents/Resources/data` or `./data`), and
  workspace development directories.

## Source files

| Path | Contents |
| :--- | :--- |
| `crates/fefw-assets/src/catalog/resolver.rs` | `CatalogResolver` on-demand zero-copy `rkyv` binary catalog engine & `find_data_dir` discovery |
| `crates/fefw-assets/src/catalog/common.rs` | language-free discipline names, EXP thresholds, grade labels, and item/flag categorization helpers |
| `crates/fefw-assets/src/catalog/model.rs` | `rkyv`-archived display metadata models, `LanguageCatalogArchive`, and `CommonCatalogArchive` |
| `crates/fefw-assets/src/i18n/engine.rs` | `UiI18n` locale engine (strict No-Fallback), external pack loader |
| `crates/fefw-assets/src/locator.rs` | `AssetLocator` dynamic asset directory resolution |
| `crates/fefw-assets/src/locale.rs` | `SupportedLocale` enum and BCP 47 / catalog folder mappings |
| `crates/fefw-assets/data/common/` | `common.rkyv` (language-free zero-copy topology archive) |
| `crates/fefw-assets/data/<lang>/` | `catalog.rkyv` (runtime zero-copy archive) and optional `*.yml` (inspection files) |
| `crates/fefw-assets/locales/` | `en-US.yml`, `ja-JP.yml`, `zh-CN.yml` (UI strings) |
| `crates/fefw-extractor/src/{romfs,msbt,export}.rs` | RomFS/MSBT → `catalog.rkyv` & YAML inspection extractor (configurable via `--lang`, `--out`, `--format`) |
