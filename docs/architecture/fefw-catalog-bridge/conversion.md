# Catalog Rule Conversion

`fefw-catalog-bridge` maps assets metadata into core format rules. It depends on both crates;
neither depends on it. UI and CLI compose the bridge so an identical catalog and save yield the
same topology. This document owns conversion and save-observed projection conditions.

## Converter

The single converter validates assets/core schema IDs and versions, rejects duplicate item
identities, maps explicit unknowns to `MissingCatalogRule`, and delegates fixed-home/capacity
validation to the core topology constructor. Errors retain typed schema, duplicate, home,
capacity and expected-fingerprint causes. Conversion neither guesses from translated names nor
writes a save.

The input assets fingerprint becomes the profile's catalog fingerprint. The topology's canonical
rule fingerprint is returned and checked against an optional expected value. The reserved archive
path is `common/editor_rules.rkyv`; the bridge does not read it. Format and catalog fingerprint
schemas are defined by their owning capability documents.

## Save-observed projection

Projection reads convoy/unit inventories and combines observed IDs with catalog IDs. Its registered
profile is build `1.1.1`, save version `131072`, codec `1`, main Transporter scope. It preserves
observed slot count; an absent convoy leaves the profile incomplete and read-only.

| Observation | Derived rule |
| --- | --- |
| Catalog equipment kind | Regular, including equipment not yet held. |
| Catalog non-equipment observed once in fixed-stack slots `999..1328` | That slot is its home, with capacity `999`. |
| Unobserved material, duplicate occurrence, regular-region occurrence or absent catalog identity | Unknown. |
| Unavailable catalog fingerprint | No derived rules. |

Projection leaves the assets snapshot unchanged and does not grant workspace write permission.
Save parse errors preserve their source; unit errors include record index. Application command
admission and core layout validation retain their independent contracts.

## Implementation entry points

`crates/fefw-catalog-bridge/src/pipeline.rs` owns conversion; `save_projection.rs` owns observed
projection; the crate root exposes the composition boundary. Update these references when moved.
