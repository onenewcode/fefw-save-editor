# Editor Catalog Capabilities (`fefw-assets`)

`crates/fefw-assets/src/catalog/capabilities.rs` exposes language-free catalog capability and
fingerprint data without changing the published `catalog.rkyv` or `common.rkyv` schema. The
module is registered from the assets catalog root and re-exported with the other catalog
types.

## Current capability boundary

The shipped archives contain display metadata and the language-free support topology, but no
verified item stack/home table, material set, or skill semantic-kind table. The capability snapshot
therefore reports:

- every catalog item remains searchable and displayable, whether or not it is currently held;
- every item has `CatalogStackability::Unknown(RuleMetadataUnavailable)`;
- write access is `Unknown` and `allows_write()` is false;
- item kind is metadata, not stackability evidence;
- localized names and the active language are not inputs to the fingerprint or rule decision.

`CatalogItemCapability` can be projected from an `ItemDisplayInfo` or `ItemDisplayRef` through
`catalog_capability()`. A missing IID resolves to `Unknown(UnknownItem)` through the snapshot.

## Consumer boundary

The capability snapshot stays display-only. Write rules for a concrete save come from the
registered converter instead: `fefw-catalog-bridge::project_save_topology` projects the snapshot
plus the save's observed layout into core rules. The assets crate never infers a stack home from
a localized name, an `ItemKind`, or a current holder.

## Resolver integration

`CatalogResolver` builds one `CatalogCapabilitySnapshot` from the newly validated archive before it
commits the loaded language. A failed language load therefore preserves the previous catalog and
capability snapshot. Snapshot constructors return typed errors for duplicate or unsorted item and
skill identities instead of overwriting or deduplicating entries. The resolver exposes:

- `catalog_capabilities()` for the whole immutable snapshot;
- `item_capability(iid)` for one known item;
- `item_stackability(iid)` for an item rule or an explicit unknown result.

`load_common()` does not reset item capabilities because the common archive carries support
topology, not item rules.

## Fingerprint

`AssetsCatalogFingerprint` is the assets-local opaque FNV-1a 64 drift fingerprint over canonical
bytes. The core crate owns the canonical domain `CatalogFingerprint`. The assets value remains
local until the `fefw-catalog-bridge` converter maps it into the core type without making core
depend on assets. Schema version 1 covers
sorted item hashes, parsed item kinds, sorted skill hashes, and a `no complete stack/home table`
marker. It excludes language codes, localized item names,
localized skill names, and display order. Switching language therefore keeps the same fingerprint
when the language-free item and skill identities are unchanged.

The fingerprint is a drift check, not proof that a catalog rule is correct.
