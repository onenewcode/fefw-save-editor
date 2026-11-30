# Editor Catalog Capabilities (`fefw-assets`)

Catalog capabilities are an immutable, language-free view over loaded display metadata. This
document owns snapshot decisions and fingerprint scope. Game Catalog Data owns archive validation,
compatibility, classifications and atomic loading; the bridge owns save-specific rule projection.

## Snapshot decisions

Published display/common archives contain no complete verified stack/home, material or skill-kind
rule table. Their snapshot therefore reports:

- Every catalog item remains resolvable for display, including items not currently held.
- Known items have unknown stackability with `RuleMetadataUnavailable`.
- Write access is `Unknown`; `allows_write()` is false.
- A missing IID resolves to `UnknownItem`.
- Item kind is display metadata, not stackability evidence.

Snapshot construction rejects duplicate/unsorted item and skill identities rather than overwriting
or deduplicating entries. It is prepared with the new language archive before active installation.
The common archive supplies support topology and does not change item rules.

## Consumer boundary

The resolver exposes the complete snapshot and per-item projections. The assets crate does not
infer stack homes from translated names, categories or current holders. The bridge can combine
catalog facts with the active save's observations without changing this assets snapshot.

Source-backed selectable identities are separate from capability rules. The application's command
contract combines identity admission, format capability and target checks; displayability and
provenance alone cannot authorize insertion or an equipped-list role.

## Fingerprint contract

`AssetsCatalogFingerprint` is an opaque assets-local FNV-1a 64 digest of canonical bytes. The bridge
maps it into core's `CatalogFingerprint` without introducing an assets dependency into core.
Schema version 1 includes sorted item hashes, parsed editor item kinds, sorted skill hashes and a
`no complete stack/home table` marker. It excludes language codes, localized names, display order,
source provenance and message templates.

Changing language retains the fingerprint when those identity/kind sets are unchanged. `Unmapped`
and explicit `Mapped(Other)` share a display category and are not distinguished by this fingerprint;
bundle validation therefore checks classification states separately under Game Catalog Data's
contract. A drift fingerprint does not prove that a rule is correct.

## Implementation entry points

`crates/fefw-assets/src/catalog/capabilities.rs` owns snapshot construction and fingerprinting;
`resolver.rs` installs it with catalog state. Keep these references current after source changes.
