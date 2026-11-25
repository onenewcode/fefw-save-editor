# Editor Format Capabilities (`fefw-core`)

`crates/fefw-core/src/domain/convoy_topology.rs` is a language-free, read-only capability model for
an editor format profile. The module exports its public types at `fefw_core::domain::{ConvoyTopology,
FormatProfile, ScopeId, ScopeCapability, ActionCapability, Stackability, ...}`. `editor_actions`
re-exports the same canonical `ScopeId`, `PayloadPath`, `ActionCapability`, `CapabilityReason` and
`CatalogFingerprint`, so application targets and the format profile use one identity/capability
model. `fefw-catalog-bridge` implements the registered `pipeline::convert` entry point
(`CatalogRuleInput -> CatalogRuleOutput`) with typed schema/Unknown/fingerprint errors, plus
`project_save_topology`, the save-observed projection described below. Both adapters consume
that projection: `fefw_cli::catalog_topology` uses it for inspection, and the desktop
application injects the resulting topology into `WorkspaceApplication` and its read model.

## Format profile

`FormatProfile` records the build label, save version, format family, codec version, `ScopeId`, and
catalog fingerprint. It carries no evidence ladder and no per-action evidence: the profile states
*which* format is being edited, and the format-safety rules below decide *what* may be written.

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

The fixed home table is generated from the documented layout, not copied from an item name,
localized label, or UI tab. Item rules are supplied separately and keyed by IID hash. A missing
rule stays `Stackability::Unknown { MissingCatalogRule }` unless the save projection below
observed the item's placement; it is never defaulted by assumption.

Construction rejects a stack home whose slot is not `999 + ordinal` and rejects two item rules that
share a home. Stack capacity outside `1..=999` is also rejected.

## Save projection

`fefw-catalog-bridge::project_save_topology` is the single registered place that turns catalog
kinds and observed save facts into rules. The assets snapshot remains display-only, so admission
uses exactly two kinds of evidence:

- the catalog's `ItemKind::is_equipment` classifies equipment (swords through accessories) as
  `Regular`: such an item always occupies one regular slot, even before the save holds one;
- a material observed exactly once in the fixed-stack region keeps that slot as its `Stack`
  home, with the profile stack capacity.

Every other identity stays `Unknown` and therefore read-only.

The projection owns the documented profile identity constants (`1.1.1`, save version `131072`,
codec version `1`), so the CLI and the desktop application cannot drift apart on profile
fields. It records an absent observed slot count as an incomplete profile rather than guessing.

Observed slot counts are represented without normalization:

| Observed count | `ConvoyLayoutState` | Write capability |
| :--- | :--- | :--- |
| `0` | `Uninitialized` | read-only |
| exactly 1329 | `Initialized` | writable (format-safe) |
| any other value | `Anomalous { observed, expected }` | read-only |
| not supplied | `Unknown` | read-only |

`ScopeCapability` records one access state and reason for the scope plus a separate
`ActionCapability` for `Read`, `Set`, `Add`, `Replace`, `Remove`, `Batch`, and `Repair`. An unknown
profile or scope reports `Unknown`; an uninitialized or anomalous count, a protected/excluded file,
or a missing record reports `ReadOnly`. An initialized 1329-slot layout on a parsed, non-protected
file reports `Writable`, and the per-action rules (stackability known, quantity not anomalous, no
`0x61` extra state on a replaced regular slot, `< 6` carried items) decide each individual edit.

## Fingerprints

`CatalogFingerprint` is an opaque FNV-1a 64 drift fingerprint over canonical bytes. A zero value
means unavailable. `ConvoyTopology::rule_fingerprint` includes the profile build/version, format,
codec, scope, catalog fingerprint, observed layout count, fixed homes, item rules,
materials, destinations, and skill semantic kinds. Changing any canonical field changes the result.
This is not a save checksum and does not prove a rule correct.

## Tests

`crates/fefw-core/tests/editor_format_profiles.rs` covers the 999 + 330 layout, wrong and duplicate
homes or item identities, `n = 0`, anomalous counts, unknown or incomplete profiles, missing
catalog rules, unknown catalog fingerprints and missing build identity, per-action write admission
for a valid profile, canonical scope identity, and profile-aware fingerprint changes.
`crates/fefw-ui/tests/catalog_projection_contract.rs` covers the save projection end to end
(equipment kinds, catalog-only identities, unknown materials, observed layout, and profile
identity), and the bridge's own unit tests cover duplicate/regular-region and catalog-missing
cases.
