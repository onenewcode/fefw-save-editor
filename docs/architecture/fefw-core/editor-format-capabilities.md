# Editor Format Capabilities (`fefw-core`)

This document owns the language-free profile, scope, topology and capability conditions. The model
validates supplied facts; it neither loads catalog data nor mutates a `SaveFile`. Catalog
conversion belongs to `fefw-catalog-bridge`, and workspace authorization belongs to the
application layer.

## Profile and scope

`FormatProfile` records a build label, optional save version, `FormatFamily`, codec version,
`ScopeId` and `CatalogFingerprint`. It has no evidence ladder or per-action evidence field.

`ScopeId` combines a payload path (`Main` or an embedded payload identified by block hash and
index) with a canonical AST member path. The current-army convoy constructor names
`Main / Transporter / TransporterData`. Application targets re-use these canonical types;
translated labels are not scope identities.

## Topology and item rules

`ConvoyTopology::try_new_131072` constructs the candidate layout with:

- regular slots `0..=998`;
- 330 fixed stack homes, where ordinal `n` maps to slot `999 + n`;
- an initialized total of 1329 slots;
- stack capacity in `1..=999`.

Item rules are supplied separately by IID hash as `Regular`, `Stack { home, capacity }`, or
`Unknown`. Construction rejects duplicate item identities, out-of-range ordinals, a slot that
does not match its ordinal, shared homes, and invalid capacities. Missing rules remain
`Stackability::Unknown`; the topology does not infer them from names or item placement.

Observed counts are retained without normalization:

| Observed count | `ConvoyLayoutState` | Layout permits writing? |
| :--- | :--- | :--- |
| `0` | `Uninitialized` | No |
| exactly 1329 | `Initialized` | Yes, subject to the profile checks below |
| any other value | `Anomalous { observed, expected }` | No |
| not supplied | `Unknown` | No |

## Capability checks and boundaries

`ScopeCapability` holds the scope's access state and reason plus an `ActionCapability` for
each of `Read`, `Set`, `Add`, `Replace`, `Remove`, `Batch` and `Repair`.
`scope_capability` evaluates supplied profile fields in order:

| Condition | Scope result |
| :--- | :--- |
| Entirely unknown profile | `Unknown / UnknownProfile` |
| Unknown format family | `Unknown / UnknownFormat` |
| Empty build label | `Unknown / UnsupportedBuild` |
| Unknown scope | `Unknown / UnknownScope` |
| Missing save version | `Unknown / VersionMismatch` |
| Codec version zero | `Unknown / NoCodec` |
| Catalog fingerprint unavailable | `ReadOnly / UnknownCatalogFingerprint` |
| Unknown, uninitialized or anomalous layout | `ReadOnly` with the corresponding layout reason |
| All preceding checks pass | `Writable / Verified` |

The write actions require the same known profile fields and initialized layout. `Read` can
remain `Readable` with a known build, family and scope even when version, codec, fingerprint
or layout prevents writing. These checks establish presence and layout consistency; they do
not compare arbitrary supplied build/version values against a supported-version registry.

The model has no file, workspace session or record. A writable format capability therefore
does not authorize an edit by itself. The application separately checks parsed/protected file
state, target identity and revision, collection contents, and operation-specific constraints
such as known stackability, quantity validity, extended item state and inventory capacity.

## Fingerprints

`CatalogFingerprint` is an opaque FNV-1a 64 digest over canonical bytes; zero means unavailable.
`ConvoyTopology::rule_fingerprint` covers profile build/version, family, codec, scope, catalog
fingerprint, observed count, declared slot counts, fixed homes, item rules, material IDs,
destinations and skill semantic kinds. It detects drift in the supplied facts; it is neither
a save checksum nor proof that a rule is correct.

## Implementation entry points

`crates/fefw-core/src/domain/convoy_topology.rs` owns these decisions and rule fingerprints.
Keep the entry point and described mechanism current when the implementation moves or splits.
Verification exercises incomplete profiles, anomalous layouts, conflicting rules and fingerprint
changes; test organization and evidence limits belong to `docs/testing/`.
