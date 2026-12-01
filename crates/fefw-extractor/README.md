# fefw-extractor

`fefw-extractor` builds localized game catalogs from unpacked RomFS resources and manages
their release bundles. Extraction reads native GameData rows using a source-pinned layout
profile, then associates their explicit message references with names and descriptions.
Production output is one versioned, zero-copy `catalog.rkyv` per selected language.

A verified profile and original game resources are required. The extractor does not infer a
complete disk layout, invent entity IDs from message labels, or reconstruct missing control
codes from an old catalog. No production profile or newly rebuilt `data-v1` is included.

## Extract a catalog

Use a RomFS directory containing `GameData/` and `Msg/`, or its parent containing `romfs/`.
The profile names the exact source tables, their lowercase SHA-256 values, explicit descriptor/
row/string regions, verified string-reference types, and the row fields used for text and
classification. Its JSON format is extraction configuration; it is not a second catalog format.

```bash
cargo run -p fefw-extractor -- extract \
  --rom /path/to/romfs \
  --profile /path/to/verified-profile.json \
  --out /path/to/catalog-staging
```

| Option | Behavior |
| --- | --- |
| `-r`, `--rom` | Required unpacked resource root. |
| `--profile` | Required source-pinned JSON profile; omission fails extraction. |
| `-o`, `--out` | Output root; defaults to `crates/fefw-assets/data`. Use a separate staging directory when rebuilding. |
| `-l`, `--lang` | Optional normalized language, such as `en`, `ja`, `zh`, or `zh-TW`; otherwise all discovered languages. |

Regional folders are normalized, for example `JPja`→`ja`, `USen`/`EUen`→`en`, and `CNzh`→`zh`.
If both English regional directories exist, select one with
`"language_directories": {"en": "USen"}` in the profile. Ambiguity without an explicit selection
is an error. Language names must be safe path components, and `common` is reserved.

See the [architecture index](../../docs/architecture/ARCHITECTURE.md) for the extraction and
profile contracts, including a complete **synthetic** JSON example. Its fixture offsets and
fingerprint are not a production profile. At minimum, a real profile needs verified table
regions and pointer conventions, row identity fields, name/help reference fields, relevant
MSBT files for each language, and any category or table-replacement rules. Runtime struct
offsets and a save's existing holdings do not establish that complete resource layout.

## Identity, text and conflict handling

- Native row IDs are hashed using low32(FNV-1 64 over UTF-8). Message labels stay references;
  `MIID_*`/`MSID_*` do not generate additional `IID_*`/`SID_*` records.
- Text bindings select a descriptor field, a unique role and a language-relative message
  file. The row field supplies the exact label. `name` drives the display name; other roles
  preserve descriptions and their variants under the same entity.
- A missing translation leaves the identity intact. Missing names display the original ID;
  missing references, resources and labels remain distinct metadata states, and resolved
  empty text is distinct from each. Missing resource/label states retain their reference.
  No Japanese display-text
  reverse lookup or punctuation-based description filter is used.
- Different native IDs with the same display name are kept. Within one entity kind, different
  IDs with the same hash fail. Conflicting definitions require an explicit later
  `merge: "replace"`; `unique` is the default. Equal definitions combine distinct source rows;
  coalesced and replaced actions appear in the extraction report. Profile order is not inferred
  loader precedence.
- Item categories come from explicit numeric kind/usage mappings. Unmatched items use the
  display category `Item` and classification `Unmapped`, retaining raw values. An explicit
  `Mapped(Item)` remains distinguishable. These mappings are not a complete write-rule
  table for inventory, stacks, or skills.

## MSBT support

The parser reads raw or Zstandard-compressed `MsgStdBn` version 3. Supported profiles are
UTF-8 with little-endian metadata/controls, and UTF-16 with matching little-/big-endian order.
`MsgStrt2`, other versions, unsupported encodings and UTF-8 with big-endian metadata fail
explicitly rather than falling back to guessed layouts.

Header sizes/counts, section sizes/alignment, label buckets, duplicate labels, TXT2 indices,
individual message bounds, terminators and UTF encoding are validated. Source and decompressed
output are each capped at 64 MiB, with a separate 256 MiB decoded expansion budget.

Raw message bytes, encoding and ordered text/control tokens are preserved in schema 2.
`0x0E` retains its group, tag and argument payload; `0x0F` retains its closing group/tag.
The plain projection joins text tokens without trimming whitespace. Template rendering inserts
a caller-supplied placeholder at every unresolved control in order; unresolved state is
derived from tokens. The extractor does not guess dynamic parameters. Names may contain
controls too. A malformed message fails the file instead of silently exporting a truncated
sentence, and the catalog validator checks tokens against their raw message bytes.

## Output and compatibility

```text
<output>/
├── en/
│   ├── catalog.rkyv
│   └── extraction-report-<catalog SHA-256>.json
└── zh/
    ├── catalog.rkyv
    └── extraction-report-<catalog SHA-256>.json
```

Archives retain source row identity, contributing table paths/hashes/byte lengths/offsets,
explicit classification, profile fingerprint and file-scoped text states/references/templates.
The report inventories table and attempted message inputs with the exact bytes read, including
compressed-file SHA-256 and length for `.zst`. Missing message resources, entity counts, role
resolution/empty/unresolved counts, category coverage and merge decisions are recorded.
Generator identity includes package version and build-time Git revision/dirty state where
available. JSON here is diagnostics and provenance, not another catalog format.

All selected languages and reports are prepared before output publication. Each language
writes its digest-named report first, then the catalog, using unique temporary files, sync,
byte-for-byte read-back and rename. An error can leave an extra unreferenced report or earlier
languages published. The existing catalog still selects its own digest-named report; there
is no transaction across the two files or the entire directory.

`extract` does not generate the language-free support topology at `common/common.rkyv` and
leaves the per-language `support_chars` table empty. A complete release bundle needs compatible
common data alongside its language archives. Generated data stays outside Git.

Legacy headerless catalogs remain readable for display lookups. Their item/skill records do
not establish definition-backed insertion candidates, so those candidate lists remain empty
until a new catalog is installed. Downloading `data-v1` again does not fix its extraction
semantics. Rebuilding requires the original resources and a verified profile. The unpublished
version-1 envelope is rejected explicitly; current entity-backed archives use version 2.

## Catalog release tooling

```bash
tools/fetch_data.sh
cargo run -p fefw-extractor -- data fetch --tag data-v1 --data /tmp/catalog
cargo run -p fefw-extractor -- data pack --data /path/to/complete-data --out /path/to/bundles
cargo run -p fefw-extractor -- data verify --data /path/to/complete-data
cargo run -p fefw-extractor -- data verify --archive /path/to/bundles/fefw-assets-data.tar.zst
cargo run -p fefw-extractor -- data install --archive /path/to/bundles/fefw-assets-data.tar.zst
```

`data` defaults to `FEFW_DATA_DIR`, or `crates/fefw-assets/data` when unset. The archive contains
`manifest.json`, common data, language archives and current extraction reports, with file sizes
and SHA-256 values. Pack, installation and installed-directory verification validate runtime
loading and require a report matching each current catalog's digest, language, profile,
input provenance and coverage. Legacy archives need no report. Archive-only verification
checks manifest declarations, required report presence, and archived file bytes; installation
also validates report contents against the loaded catalogs.

`data install --archive <PATH> [--data <DIR>]` verifies the archive, stages it beside the target,
validates the staged catalogs, and only then replaces the installed directory. A failed install
keeps the previous directory in place; it never publishes a half-written catalog. The optional
`--data` overrides the same default described above.

Fetch selects an explicit `--tag`, then `FEFW_DATA_RELEASE_TAG`, then the latest matching
release. It verifies a detached checksum when present and warns when absent. It prepares
and validates a sibling staging tree, moves the existing installation aside, and renames
staging into place; a failed final rename attempts to restore the old installation. The
bootstrap script permits compiling the extractor before catalog data exists.

Remote operations use system `curl` and optionally `GITHUB_TOKEN`, `GH_TOKEN`, or `gh auth token`.
`data upload --tag <TAG> --archive <PATH>` publishes the archive and checksum, creating a release
when needed. Local rebuild/verification does not perform upload or change CI release pins.

## Diagnostics and validation

```bash
RUST_LOG=fefw_extractor=debug cargo run -p fefw-extractor -- extract \
  --rom /path/to/romfs --profile /path/to/verified-profile.json --out /path/to/catalog-staging
cargo test -p fefw-extractor
cargo test -p fefw-assets
```

Diagnostics identify a stage, reason, action and context. The final summary contains recorded
counts and up to 12 examples per key. Structural failures, source-hash mismatches, ambiguous
identity conflicts and invalid references fail with a nonzero exit status. Missing translation
resources/labels are reported without discarding valid entity identities.

Regression tests generate their own synthetic descriptor tables, profiles and MSBT files.
They exercise identity isolation, description roles, controls, language consistency and
malformed-input bounds. Passing synthetic tests does not certify an unprovided production
dump or imply that a release asset has been regenerated.
