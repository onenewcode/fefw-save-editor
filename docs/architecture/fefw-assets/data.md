# Architecture — Game Catalog Data (`fefw-assets`)

Entity data and game catalog tables extracted from RomFS are owned by `fefw-assets`. `fefw-core` is purely language-free;
adapters (`fefw-ui` and `fefw-cli`) consume `fefw-assets` to resolve localized entity display names on demand:

```mermaid
flowchart LR
    RomFS["Switch RomFS dump"] -->|"fefw-extractor extract"| Lang["data/<lang>/catalog.rkyv (runtime zero-copy archive)"]
    Common["data/common/common.rkyv<br/>(zero-copy support topology)"]
    Common --> Catalog["fefw-assets::catalog::CatalogResolver"]
    Lang --> Catalog
    UI["fefw-ui / fefw-cli"] -->|"load_language on-demand"| Catalog
```

- `data/common/common.rkyv` is the language-free support topology archive. Each support pair
  stores its participants' canonical IDs, maximum rank, and rank-to-flag hashes. The archive
  also maps support-point hashes to participants and canonical support IDs to unit PID hashes
  (`support_char_pids`). Canonical support IDs are English identifiers. The resolver checks the
  `rkyv` root against the current layout before comparing `format_version` with
  `COMMON_CATALOG_FORMAT_VERSION` (`2`). A layout change can fail structural validation before
  the resolver can report a version mismatch.
- `data/<lang>/` holds one localized `catalog.rkyv` archive. Entity tables use `u32` hash keys
  parsed from hexadecimal keys during export. `support_chars` uses canonical IDs as keys.
  The binary archive is the extractor's sole catalog output format. At runtime the requested
  language code determines the directory and `active_language()`. The archived `lang` field
  is metadata and is not compared with the request.
- With **No-Fallback**, each entity query uses the loaded language archive. Missing hashes
  return explicit placeholders such as `Unknown Unit 0x...`. Support names try a nonempty
  `support_chars` value, then a nonempty unit name in the same archive via the common PID
  mapping, then the canonical ID. A direct support name remains available without the common
  archive. Support-pair hash lookups require the common topology.
- `character_choices()` derives selectable PID hashes from `support_char_pids` and uses the
  support name lookup for labels. The list is empty when the common mapping is unavailable.
  `class_choices()` approximates native IDs with non-ASCII `JID_` identifiers, excluding IDs
  containing `_H_` and `JID_無職`. It also skips empty labels, labels equal to the ID, and labels
  containing a newline. Each display name keeps the lowest hash, so translations can change
  the offered hash set. Both lists are generated on query and sorted by display name, then hash.
- `CatalogResolver` validates each loaded `rkyv` root once. It checks strictly ascending keys
  in all six language tables and in the common support-point table. Queries borrow from the
  validated immutable buffers. Display views and known names borrow their data, and missing
  entity labels allocate formatted placeholders. The resolver materializes support pairs,
  flags, and lookup indices into owned collections.
- `load_language` tries `common/common.rkyv` when `common/` exists and the resolver has yet to
  load a common archive. An unusable common archive in that directory is logged as a warning
  and the localized catalog still loads. An already loaded common archive is reused even if
  the requested language comes from a different root. `load_common` explicitly replaces the
  topology on success. Errors returned by either load method preserve the previous state.
- `catalog/capabilities.rs` exposes a language-free `CatalogCapabilitySnapshot` built from the
  same validated language archive. It keeps every catalog item searchable/displayable and adds
  no verified stack/home table, material set, or skill semantic-kind table when the archive does
  not carry one. In the current archives every item reports
  `CatalogStackability::Unknown(RuleMetadataUnavailable)` and `CatalogWriteAccess::Unknown`;
  item kind remains display metadata, not stackability evidence. A missing IID resolves to
  `Unknown(UnknownItem)`, never `Stack` or `Regular`.
- `CatalogResolver` builds the capability snapshot before committing a new language load, so a
  failed load keeps the previous catalog and snapshot. It exposes
  `catalog_capabilities()`, `item_capability(iid)`, and `item_stackability(iid)`.
  `load_common()` does not reset item capabilities because the common archive carries support
  topology, not item rules.
- `AssetsCatalogFingerprint` is an opaque FNV-1a 64 drift fingerprint over canonical bytes; zero means
  unavailable. Schema version 1 covers sorted item hashes, parsed item kinds, sorted skill
  hashes, the no-complete-stack-rule marker, and unknown rule evidence. It excludes language
  codes, localized names, and display order, so switching language leaves the fingerprint
  unchanged when language-free identities are unchanged. It is not proof that a rule is correct.
- `AssetLocator` uses an explicit `FEFW_DATA_DIR` when set and returns a path-specific I/O
  error if it cannot resolve the override to a directory. Automatic discovery accepts the
  first existing directory among executable-relative resource paths (`../Resources/data`
  or `data`), Cargo manifest and current-directory workspace paths, and platform data paths.
  The locator checks directory existence and leaves archive checks to the resolver. UI locale
  packs and i18n are owned separately by `fefw-ui`.

## Source files

| Path | Contents |
| :--- | :--- |
| `crates/fefw-assets/src/catalog/resolver.rs` | On-demand archive loading and validation, borrowed catalog lookups, and the `find_data_dir` convenience method |
| `crates/fefw-assets/src/catalog/common.rs` | language-free domain enums (`Discipline`, `MasteryGrade`, `SkillListSlot`, `ItemKind`, `FlagCategory`), `CatalogRuleEvidence`, and EXP thresholds |
| `crates/fefw-assets/src/catalog/capabilities.rs` | `CatalogCapabilitySnapshot`, `CatalogItemCapability`, `CatalogStackability`, `CatalogWriteAccess`, `CatalogCapabilityReason`, `CatalogCapabilityError`, `AssetsCatalogFingerprint` |
| `crates/fefw-assets/src/catalog/model.rs` | `rkyv`-archived display metadata models, `LanguageCatalogArchive`, and `CommonCatalogArchive` |
| `crates/fefw-assets/src/locator.rs` | `AssetLocator` data directory resolution with explicit override and ordered discovery |
| `crates/fefw-assets/src/catalog/mod.rs` | catalog module exports |
| `crates/fefw-assets/src/lib.rs` | crate-level catalog, enum, error, and locator exports |
| `crates/fefw-assets/src/error.rs` | `AssetError` (`Io`, `CatalogNotFound`, `Corrupted`) |
| `crates/fefw-assets/build.rs` | Build-time archive presence checks and the bootstrap override |
| `crates/fefw-assets/data/common/` | `common.rkyv` (compiled zero-copy topology archive), fetched from the release asset |
| `crates/fefw-assets/data/<lang>/` | `catalog.rkyv` (runtime zero-copy archive), fetched from the release asset |

## Data distribution

The generated catalog is distributed outside the Git tree as a GitHub Release asset named
`fefw-assets-data.tar.zst` with a detached `.sha256`. A standard checkout fetches it into
`crates/fefw-assets/data/` for compilation and runtime use.

- `crates/fefw-assets/build.rs` checks for the `common/common.rkyv` file and at least one
  `<lang>/catalog.rkyv` file under the crate's `data/` directory or the build environment's
  `FEFW_DATA_DIR`. The check covers file presence. If files are missing, the exact value
  `FEFW_DATA_BOOTSTRAP=1` allows the build with a warning. Otherwise the build fails with
  fetch instructions. The runtime locator reads `FEFW_DATA_DIR` from its own environment.
- `fefw-extractor data pack` writes the catalog archive and its `.sha256`. The archive contains
  `manifest.json` followed by the `data/` tree. The manifest records the archive layout
  version, generator, sorted languages, and the SHA-256 and byte length of each file.
  `common_format_version` comes from the build's `COMMON_CATALOG_FORMAT_VERSION` constant.
  Packing checks that the common archive and each listed language load through the runtime
  resolver before publishing the archive and checksum pair.
- `fefw-extractor data verify --archive` checks paths, file lengths, and SHA-256 digests against
  the manifest inside the archive. `data verify` on an installed directory scans the current
  files to build a manifest and checks the directory against that scan.
- `fefw-extractor data fetch` resolves a release by explicit `--tag`, then
  `FEFW_DATA_RELEASE_TAG`, then the latest release or the first match on the first release-list
  page. Only an explicit 404 or a successful latest-release response without the asset triggers
  that fallback. Authenticated downloads use the API asset endpoint; anonymous downloads use
  the browser URL. The command checks the detached checksum if supplied
  and logs a warning when it is absent. It verifies the prepared sibling staging directory
  against the archive manifest and validates runtime loading before replacing the live directory. When a live directory
  exists, `fetch` renames it aside, then moves staging into place. The target path is absent
  between the two renames. An interruption can leave the old installation at the retired
  path, and a failed second rename triggers a best-effort restore.
  Install and pack recover an interrupted install's retired directory and clear stale staging
  directories before preparing another operation.
- `fefw-extractor data upload --tag <tag>` creates the release when needed and publishes the
  archive and checksum, replacing an existing asset of the same name.
- The language-free topology archive (`data/common/common.rkyv`) is published inside the same
  release asset as the localized catalogs. `fefw-extractor extract` writes the selected
  language directories. `data fetch` installs both the localized and common archives.

`tools/fetch_data.sh` runs `FEFW_DATA_BOOTSTRAP=1 cargo run --quiet -p fefw-extractor -- data fetch`
for a fresh local checkout. The flag allows building the extractor, which depends on
`fefw-assets`, before the first download. CI pins the catalog tag and SHA-256 in
`.ci/config.json`; the GitHub fast-check job publishes them as outputs for the platform jobs.
GitHub platforms verify the cached or downloaded archive before extraction, without bootstrapping
the extractor. Releases reuse verified data on the same runner and attach the original catalog
archive with a generated SHA-256 sidecar.

CNB uses an identical bootstrap copy attached to the same repository's pinned commit in
`cnb_catalog`. Its temporary build token downloads that attachment with code-read access;
the same SHA-256 and extractor manifest checks apply. This adds no Git tag or persistent
GitHub credential and does not alter the extractor's GitHub release commands.
