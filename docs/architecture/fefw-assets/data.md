# Architecture — Game Catalog Data (`fefw-assets`)

Game catalogs own entity display metadata, source provenance and language-free support topology.
UI strings and icons belong to `fefw-ui`. This document owns runtime archive, compatibility,
loading and bundle-validation conditions. Editor Catalog Capabilities owns rule snapshots and
fingerprints; Extraction Profile Contract owns source configuration; Asset Extraction Tool owns
preparation and publication.

## Runtime archives and identity

`data/common/common.rkyv` stores language-free support pairs, maximum ranks, rank-to-flag hashes,
support-point identities and canonical-support-to-unit mappings. Canonical support IDs are English
identifiers. Loading first validates the rkyv root and then common format version 2; a changed
layout may fail structural validation before a version mismatch can be reported.

`data/<lang>/catalog.rkyv` stores localized entity tables and support names. Entity keys use the
native-ID hashing specified by the save format, not message labels or translated names. Support
names use canonical IDs. Runtime query views borrow validated immutable buffers; support pairs,
flags and lookup indices are materialized. Missing entity placeholders allocate only when needed.
All six language tables and the common support-point table require strictly ascending keys.

| Language archive | Compatibility and admission |
| --- | --- |
| Headerless legacy | Display lookups and known-ID sets remain available. Item/skill insertion sets are empty; lost native definitions, descriptions and controls cannot be reconstructed from display data. |
| Envelope version 1 | Unpublished format, explicitly rejected rather than interpreted as the current layout. |
| Envelope version 2 | A 32-byte `FEFWCAT\0` header records version, header size, payload length and reserved zero bytes before an aligned versioned rkyv payload. Display records correspond one-to-one with sorted `(entity kind, hash)` definitions. |

The requested language selects the directory and active code. A differing archived language is
rejected before active state changes. Entity validation checks native namespaces and hashes,
source evidence, unique roles, classification and matching display names. Message/help-derived
IID/SID identities are rejected. New item/skill candidate sets contain validated native definitions;
a known display hash alone is not an insertion identity.

## Source evidence and text preservation

Each definition retains its native ID, raw kind/usage and a nonempty collection of source rows.
Rows carry canonical path, SHA-256, byte length and row offset. Duplicate rows, out-of-bounds rows,
or contradictory size/fingerprint evidence for one source path fail validation. Equal definitions
can retain multiple contributing rows. Runtime validation checks internal consistency; it does
not reopen original RomFS resources or certify the supplied disk profile.

| Text state | Meaning and retained evidence |
| --- | --- |
| `NoReference` | The configured source field has no reference. |
| `MissingResource` | The referenced file is absent; preserve the file-scoped reference. |
| `MissingLabel` | The resource lacks the label; preserve the file-scoped reference. |
| `Resolved` | Preserve encoding, bounded raw bytes and ordered text/control tokens, including resolved empty text. |

Controls retain start/end kind, group, tag and argument bytes. Validation compares tokens and the
terminator against raw bytes; source-interval bytes after the terminator remain preserved. Unknown
controls retain their positions in template rendering through a caller-supplied marker. Unresolved
state derives from tokens rather than a second boolean. Plain projection concatenates text tokens.
For names, `render_with_arg` substitutes a resolved `name_arg` for `group=1, tag=0` start controls
and omits other controls in that projection; raw/token evidence remains unchanged. Other game-specific
control semantics are not inferred.

Borrowed text views expose role/state/reference and optional raw encoding/bytes. Plain/template
projections allocate on demand. Classification retains `Unmapped` separately from `Mapped(category)`;
unmapped items display as `Item`, while mapped categories must parse and match display metadata.
Non-item definitions cannot carry an item classification. Category codes are editor categories,
not byte-for-byte GameData enum values, and do not establish stack or skill-write rules.

## Resolution and atomic language loading

Queries use only the active language. Support names try its nonempty direct support name, then a
nonempty unit name through the common PID mapping, then the canonical ID. Direct names work without
common data; support-pair lookup requires topology.

Character choices use common support-to-PID mappings, intersected with unit definitions for new
archives; a PID definition alone does not establish playability. New class choices use validated
job definitions, including ASCII IDs and ID fallback names. Legacy class choices retain the
non-ASCII JID heuristic, excluding `_H_`, `JID_無職`, ID-equal names and names containing newlines.
Choices sort by display name then hash and retain distinct identities with equal translated names.

A language load prepares archive and capability snapshot before committing active state. Failure
preserves the previous catalog, common topology and capabilities. Common topology is reused only
within the same normalized data root. A different root loads its own common archive; absent or
unusable common data clears old topology while allowing language loading. Explicit common loading
replaces topology only on success and does not reset item capability rules.

An explicit `FEFW_DATA_DIR` must resolve to a directory or produces a path-specific I/O error.
Automatic discovery tries executable-relative resource locations, workspace locations and platform
data paths in order, accepting the first root with a non-common language archive. An explicit
root needs only to exist as a directory; the resolver validates its contents.

## Distribution and validation boundary

The release artifact is `fefw-assets-data.tar.zst` with a detached `.sha256`. It contains
`manifest.json` and the data tree, including common topology. The manifest records layout version,
generator, sorted languages and each file's SHA-256/length. Common version comes from the build;
language version is 0 for legacy and 2 for current archives, with omitted legacy fields read as 0.
Mixed language generations are rejected.

Current catalogs require a digest-named `extraction-report-<catalog-sha256>.json` in the manifest.
Runtime bundle validation compares report/catalog/profile digests, source inventory and entity,
role and classification coverage. Across languages, profile digest, entity keys, explicit
classifications and language-free capability fingerprint must agree. Legacy archives require no
report. JSON is diagnostic/provenance data; rkyv is the runtime catalog representation.

| Operation | Validation boundary |
| --- | --- |
| Pack | Load common and every language through the runtime resolver, validate current reports and cross-language consistency, then publish archive/checksum. |
| Verify installed directory | Scan current files, check the resulting manifest, load catalogs and validate current reports/cross-language consistency. |
| Verify archive | Check safe paths, supported declarations, manifest shape, required report presence, file sizes and digests. It does not establish runtime/report semantics. |
| Install/fetch | Validate the prepared sibling tree's manifest and runtime/report semantics before replacing live data. |

These checks do not independently validate claimed source fingerprints against original RomFS.
Extraction report contents and per-language publication order are defined by Asset Extraction Tool.

Fetch selects an explicit tag, then `FEFW_DATA_RELEASE_TAG`, then latest/first matching release on
the first list page. Only explicit 404 or a successful latest response without the asset triggers
fallback. Authenticated downloads use the API asset endpoint; anonymous downloads use the browser
URL. A supplied detached checksum is checked; absence logs a warning.

Installation renames an existing live directory aside before moving staging into place. The target
is absent between renames. Interruption can retain the old tree at its retired path; second-rename
failure attempts restoration. Install and pack recover an interrupted retired tree and clear stale
staging before preparing another operation. Upload replaces same-named release assets and is a
separate remote publication operation.

## Build and implementation entry points

Catalog data is fetched, not committed. The build requires common topology and at least one language
archive under crate data or build-time `FEFW_DATA_DIR`. Only `FEFW_DATA_BOOTSTRAP=1` bypasses missing
inputs with a warning. Runtime directory resolution reads its own environment. CI pins and local
fetch/pack commands are maintained in the tool guides; legacy data is not upgraded by loading it.

`crates/fefw-assets/src/catalog/` owns schema, validation and lookup; `src/locator.rs` owns discovery;
`build.rs` owns presence checks. Bundle validation/install lives in `crates/fefw-extractor/src/data.rs`.
Update entry points when these responsibilities move or split.
