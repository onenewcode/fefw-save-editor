# Editor Format Capabilities (`fefw-core`)

`crates/fefw-core/src/domain/convoy_topology.rs` is a language-free, read-only capability model for
an editor format profile. WP00 has registered the module from `domain/mod.rs` and re-exports its
public types at `fefw_core::domain::{ConvoyTopology, EvidenceProfile, ScopeId, ScopeCapability,
ActionCapability, Stackability, ...}`. `editor_actions` re-exports the same canonical `ScopeId`,
`PayloadPath`, `ActionCapability`, `CapabilityReason` and `CatalogFingerprint`, so application
targets and the format profile use one identity/capability model. `fefw-catalog-bridge` implements
the registered `pipeline::convert` entry point (`CatalogRuleInput -> CatalogRuleOutput`) with
typed schema/Unknown/fingerprint errors. The CLI composition root currently consumes the converter
through `fefw_cli::catalog_topology` when inspecting a save. The UI exposes only bridge
availability/schema accessors; injecting the converted topology into `WorkspaceApplication` and
the UI read model remains follow-up work. No real writer or game validation is claimed.

## Evidence profile

`EvidenceProfile` records the build label, save version, format family, codec version, `ScopeId`,
catalog fingerprint, overall evidence level, and per-action evidence. `EvidenceLevel` distinguishes
`Unknown`, `Inferred`, `SourceConfirmed`, `SampleValidated`, and `GameValidated`. Only
`GameValidated` can admit a write. Missing per-action evidence stays `Unknown` even when the overall
profile has a stronger label.

`EvidenceProfile::source_confirmed_131072` records the externally documented 1.1.1 / 131072 shape as
`SourceConfirmed`. It does not claim a save round trip or game-side acceptance.

`ScopeId` combines a payload path (`Main` or an embedded payload identified by block hash and
index) with a canonical AST member path. The known current-army convoy scope is
`Main / Transporter / TransporterData`.

## Convoy topology

`ConvoyTopology::try_new_131072` represents the candidate 999-regular-slot plus 330-fixed-stack-home
layout:

- regular slots are `0..=998`;
- stack ordinal `n` has home slot `999 + n`;
- the initialized total is 1329;
- stack capacity is validated as `1..=999`.

The fixed home table is generated, not copied from an item name, localized label, current holder
row, or UI tab. Item rules are supplied separately and keyed by IID hash. A missing rule is
`Stackability::Unknown { MissingCatalogRule }`; it is never defaulted to `Stack` or `Regular`.

Construction rejects a stack home whose slot is not `999 + ordinal` and rejects two item rules that
share a home. Stack capacity outside `1..=999` is also rejected.

Observed slot counts are represented without normalization:

| Observed count | `ConvoyLayoutState` | Write capability |
| :--- | :--- | :--- |
| `0` | `Uninitialized` | read-only |
| exactly 1329 | `Initialized` | still requires per-action `GameValidated` evidence |
| any other value | `Anomalous { observed, expected }` | read-only |
| not supplied | `Unknown` | read-only |

`ScopeCapability` records one access state and reason for the scope plus a separate
`ActionCapability` for `Read`, `Set`, `Add`, `Replace`, `Remove`, `Batch`, and `Repair`. An unknown
profile or scope reports `Unknown`; an uninitialized or anomalous count reports `ReadOnly`; write
actions require their own `GameValidated` evidence.

## Fingerprints

`CatalogFingerprint` is an opaque FNV-1a 64 drift fingerprint over canonical bytes. A zero value
means unavailable. `ConvoyTopology::rule_fingerprint` includes the profile build/version, format,
codec, scope, evidence, catalog fingerprint, observed layout count, fixed homes, item rules,
materials, destinations, and skill semantic kinds. Changing any canonical field changes the result.
This is not a save checksum and does not prove a rule correct.

## Tests

`crates/fefw-core/tests/editor_format_profiles.rs` covers the 999 + 330 layout, wrong and duplicate
homes or item identities, `n = 0`, anomalous counts, unknown or incomplete profiles, missing and
unverified catalog evidence, GameValidated admission, canonical scope identity, and profile-aware
fingerprint changes.
