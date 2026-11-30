# Architecture — Asset Extraction Tool (`fefw-extractor`)

The extractor turns explicitly identified GameData records and message references into versioned
rkyv language catalogs. Its `data` commands manage release bundles. Extraction Profile Contract
owns configuration, bounded table decoding and resource limits; Game Catalog Data owns runtime
schema, text projections, compatibility and bundle validation. This document owns the extraction
pipeline, MSBT syntax, publication and diagnostics.

## Pipeline and evidence

```mermaid
flowchart TD
    Profile[Source-pinned profile] --> Tables[Bounded table decoding]
    RomFS[RomFS root] --> Tables
    RomFS --> Languages[Selected language directories]
    Tables --> Definitions[Native definitions and field references]
    Languages --> Messages[Referenced message resources]
    Definitions --> Localize[Localized definitions and provenance]
    Messages --> Localize
    Localize --> Prepare[Validate archives and serialize reports]
    Prepare --> Publish[Publish reports then catalogs]
```

The supplied profile establishes disk regions, pointer/string types, text roles, categories and
explicit merge order for exact source fingerprints. The pipeline does not infer disk layout from
runtime structs or discover game patch precedence. A verified production profile is not bundled.
JSON configures extraction; rkyv is the production catalog representation.

Definitions are decoded once and localized per selected language. Native record identity remains
separate from message labels. Hash collisions between different native IDs fail; equal definitions
can coalesce their provenance, while conflicts follow the profile's explicit merge policy.
Malformed table inputs abort extraction rather than publishing partial definitions. Repeated
GameData display field names receive deterministic `name#2`, `name#3` keys instead of losing bytes.

## Resource and language discovery

The input root may contain `Msg/` directly or a child `romfs/Msg/`. Direct language directories are
enumerated in filename order and normalized to safe components other than `common`:

| Input names | Code |
| --- | --- |
| `JPja`, `ja` | `ja` |
| `USen`, `EUen`, `en` | `en` |
| `CNzh`, `zh-CN`, `zh` | `zh` |
| `TWzh`, `zh-TW` | `zh-TW` |
| `FRfr`, `EUfr`, `USfr`, `fr` | `fr` |
| `GEde`, `EUde`, `de` | `de` |
| `ITit`, `EUit`, `it` | `it` |
| `SPes`, `EUes`, `USes`, `es` | `es` |
| `KRko`, `ko` | `ko` |

Other safe names pass through. A requested language with multiple normalized sources needs an
explicit profile selection. Case-insensitive `--lang` filtering runs before ambiguity checks so
unselected regional duplicates do not block extraction.

Table paths are RomFS-relative; message paths are selected-language-relative. Only referenced
resources are opened, and labels remain scoped to that resource. Text binding and classification
conditions are defined by the profile contract, with resulting typed states defined by catalog
schema. Descriptions are never inferred from punctuation, length, nearby TXT2 positions or equal
translated text.

## MSBT syntax and unknown controls

The parser supports `MsgStdBn` version 3: UTF-8 with little-endian metadata/controls, or UTF-16 with
matching little-/big-endian order. `MsgStrt2`, other versions, unsupported encodings and UTF-8 with
big-endian metadata are rejected. Source, decompression and decoded-expansion limits are defined
in the profile's resource limits.

Parsing walks sections and validates BOM, file size, section count, declared section sizes and
16-byte alignment. It checks label buckets, UTF-8 labels, duplicate labels, TXT2 indices and text
offsets. Distinct sorted offsets bound each message; shared offsets do not allow a missing
terminator or oversized control argument to consume another message.

Each message retains encoding, bounded raw bytes and ordered text/control tokens. `0x0E` retains
group, tag, argument length and payload; `0x0F` retains group and tag. Compatibility text concatenates
text tokens without trimming whitespace. Catalog projections may bind a name argument under the
catalog contract; other controls preserve opaque semantics. A malformed existing message fails
its resource rather than becoming truncated complete metadata.

## Preparation and publication

Before the first publication, every selected language archive is encoded and validated. Its
source/coverage report is built, JSON-serialized and checked against report and combined-output
size limits. All archive/report bytes are prepared before writing. Report-to-catalog semantic
validation runs later during packing, installed-directory verification or installation under the
Game Catalog Data bundle contract.

For each language, publish `extraction-report-<catalog-sha256>.json` before
`catalog.rkyv`, using separate atomic writes. The report's digest name binds it to exact archive
bytes. A failed catalog write can leave an extra report while the previous catalog still selects
its old report. Earlier languages can remain published after a later failure; there is no
whole-output-directory transaction.

Publication rejects linked/non-directory language targets and linked/non-file archive targets.
It creates a unique sibling temporary file, syncs it, verifies byte-for-byte read-back and renames
it into place. Cleanup is best effort; ancestor directories are not all checked. Use an independent
output directory when rebuilding.

`extract` leaves support-name mappings empty and does not regenerate `common/common.rkyv`.
`data rebuild-common` can remap legacy support-to-PID identities to native Unit hashes using a
reference extracted language. Runtime compatibility and bundle requirements are defined by Game
Catalog Data; successful local extraction does not publish a release or change CI pins.

## Reports and diagnostics

The persisted report contains selected language directory, profile/catalog digests, generator
identity and an ordered input inventory. Present inputs record exact bytes read, byte length and
SHA-256, including compressed `.zst` bytes. Missing message resources have an explicit state; table
inputs remain recorded even when their definitions are replaced during merging.

Coverage records entity-kind counts, text-role resolution, unresolved/empty resolved messages,
classification and coalesced/replaced merge events. Bundle/runtime validation compares the report
against the loaded catalog and inventory; report construction during extraction does not invoke
that validator. Generator identity includes package version and
available build-time Git revision/dirty state; absent Git metadata leaves those fields null. Dirty
tracking covers relevant manifests and extractor/assets/core sources.

Pipeline diagnostics record stage, reason, action and context, with counts and at most 12 examples
per key. MSBT diagnostics transfer after each resource. An unrecorded fatal extraction failure
receives an `extraction_aborted` event and a nonzero exit. JSON reports remain provenance and
diagnostics, not an alternative runtime catalog.

## Release tooling and implementation entry points

Release commands pack, verify, fetch/install and upload under Game Catalog Data's bundle contract.
HTTP uses system `curl`, with credentials from `GITHUB_TOKEN`, `GH_TOKEN` or `gh auth token`.
Tool guides own executable recipes and CI pins; remote publication is separate from local validation.

`crates/fefw-extractor/src/extraction.rs` owns profile-driven preparation; `game_data.rs` owns bounded
table decoding; `msbt.rs` owns message syntax; `export.rs` owns publication; `extraction_report.rs`
owns persisted reports; `data.rs` owns bundles. Update these focused entry points when source
responsibility moves or splits.
