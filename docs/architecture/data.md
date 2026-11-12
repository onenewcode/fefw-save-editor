# Architecture — Data Catalog & i18n

Entity data is decoupled by language and embedded at compile time with `include_str!`,
then parsed with `serde_yaml`:

```mermaid
flowchart LR
    RomFS["Switch RomFS dump"] -->|"fefw-extractor extract"| Lang["data/en/, data/ja/<br/>items, jobs, skills, units, flags"]
    Common["data/common/<br/>supports.yml, support_points.yml<br/>(tracked catalog data)"]
    Common --> Catalog["fefw-core::domain::catalog"]
    Lang --> Catalog
```

- `data/common/` is language-agnostic: canonical pair identifiers, rank thresholds, and
  32-bit flag hashes. No human-language strings. It is maintained as tracked catalog data;
  `fefw-extractor extract` does not regenerate it.
- `data/<lang>/` holds localized dictionaries keyed by 8-character lowercase hex FNV-1
  hashes. Character display names live in each language's `supports.yml`.
- UI strings are separate from entity data: `src/locales/{en-US,ja-JP,zh-CN}.yml`. The
  i18n engine resolves a locale with a fallback cascade and can register external
  community language packs (YAML/JSON) at runtime without recompilation.

## Source files

| Path | Contents |
| :--- | :--- |
| `crates/fefw-core/src/domain/catalog.rs` | `Catalog` engine; `include_str!` YAML, hash-keyed maps |
| `crates/fefw-core/src/infra/i18n.rs` | locale registry, fallback cascade, external pack registration |
| `crates/fefw-core/data/common/` | `supports.yml`, `support_points.yml` (language-free) |
| `crates/fefw-core/data/{en,ja}/` | `flags`, `items`, `jobs`, `skills`, `supports`, `units` (`.yml`) |
| `crates/fefw-core/src/locales/` | `en-US.yml`, `ja-JP.yml`, `zh-CN.yml` (UI strings) |
| `crates/fefw-extractor/src/{romfs,msbt,export}.rs` | RomFS/MSBT → per-language YAML generator |
