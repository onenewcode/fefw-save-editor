# Extraction Profile Contract

`fefw-extractor extract --profile <FILE>` consumes JSON configuration describing how to
read specific, SHA-256-pinned GameData files. It does not infer table regions from runtime
memory layouts, identifier prefixes, or localized text. This document describes the
implemented profile version 1. It owns accepted profile fields, bounded table decoding and resource
limits. It does not provide a verified layout for a production dump.

The profile is extraction configuration, not another catalog format. Production output is
still the versioned `catalog.rkyv` archive. No source tables, full message files, or generated
release assets are committed with the profile interface.

## Required evidence and inputs

For a real extraction, provide:

1. An unpacked RomFS root containing the exact GameData files and `Msg/` language folders.
2. SHA-256 values for every source table and verified descriptor, row, and string regions for
   each table/sheet being decoded. Verify disk fields against the source bytes; runtime
   structs alone do not establish disk offsets or pointer bases.
3. Verified key offsets and exact descriptor type names for eight-byte string references.
   The built-in numeric types are `u8` and `b8`; unrecognized fields stay opaque.
4. Explicit row-field-to-message bindings: source field, text role, and message filename in
   each selected language directory. The row contains the label. A name/description match
   must follow this reference, not translated text equality or adjacent TXT2 positions.
5. For item categorization, the relevant numeric field names and confirmed kind/usage
   mappings. Include required patch tables in an explicit order; record replacement is a
   profile choice and does not automatically reproduce the game's loader precedence.
6. When multiple regional folders normalize to a single language, an explicit
   `language_directories` selection, such as `{"en":"USen"}`.

The published legacy `data-v1` catalog is not a substitute for these inputs: it lacks the
source row identities and original message controls needed for a complete reconstruction.
Without original resources and a verified profile, the tool cannot repair it automatically.

## Profile fields

Unknown JSON fields are rejected. The input is capped at 4 MiB.

| Field | Meaning and validation |
| --- | --- |
| `format_version` | Must be `1`. This is independent of catalog and bundle versions. |
| `language_directories` | Optional map from normalized language code to one direct `Msg/` directory name; both must be safe path components. |
| `tables` | Between 1 and 256 entries, processed in the supplied order. |

Each table entry has these fields:

| Field | Meaning and validation |
| --- | --- |
| `path` | Nonempty relative path below the resolved RomFS root, using normal path components and `/`; no absolute path, `..`, or backslash. |
| `sha256` | Exactly 64 lowercase hexadecimal characters. The file must match before any records are decoded. |
| `kind` | `item`, `skill`, `unit`, `job`, or `flag`. This declares the owning entity domain. |
| `layout` | All fields in the disk-layout table below are explicit. |
| `texts` | Optional list of text bindings, default empty. Each role is nonempty and unique within the entry. |
| `raw_kind_field` | Optional/null name of a decoded `u8`/`b8` field. The raw value is retained. |
| `raw_usage_field` | Optional/null name of a decoded `u8`/`b8` field. The raw value is retained. |
| `item_categories` | Optional list of category rules, default empty; allowed only for `kind: "item"`. |
| `merge` | `unique` by default, or `replace`; controls conflicting definitions from earlier table entries. |

One source path may appear in several entries to describe separate sheets or record regions;
all entries for that path must supply the same source SHA-256. Regions and relationships
between sheets are supplied by the profile. The reader does not discover or enumerate them.
Table and message paths must use their exact canonical relative spelling: single `/` separators,
no `.` components and no trailing `/`. Language-directory mappings require single safe components.

## Disk-layout fields

All ranges use JSON objects `{"start": N, "end": M}` and half-open byte intervals `[N, M)`.
Offsets are zero-based. JSON numbers are decimal integers, not hexadecimal strings.

| Field | Contract |
| --- | --- |
| `descriptor_range` | Nonempty source interval whose length is a multiple of 32. |
| `row_range` | Source interval containing exactly `row_count * row_size` bytes. |
| `row_size` | Positive multiple of 8. |
| `row_count` | At most 65,536; an extraction with no resulting entities fails. |
| `string_range` | Bounds for every referenced field-name, type-name, key, and text-reference string. |
| `pointer_base` | Address added to nonzero little-endian u64 string pointers. Must be inside the source file. |
| `key_offset` | Eight-byte row-key pointer offset within each row. |
| `string_types` | Exact descriptor type names verified to hold eight-byte string pointers. Names must be nonempty, distinct, and different from `u8`/`b8`. |

Descriptor, row, and string regions must be within the source and must not overlap. Each
32-byte descriptor contains a field-name pointer at `+0`, type-name pointer at `+8`, signed
little-endian i32 size at `+24`, and signed little-endian i32 row offset at `+28`. Negative
sizes/offsets, zero sizes, overlapping fields and out-of-row fields are rejected.

The decoder requires size 1 for `u8`/`b8` and size 8 for a declared string type. Other field
types retain opaque bytes; naming such a field in a text or category binding is an error.
Zero string pointers mean absence. Nonzero pointers must reach NUL-terminated UTF-8 within
`string_range`, with at most 16 KiB of text. Empty/null row keys are errors.

Additional per-table limits are 64 MiB of source bytes, 4,096 descriptors, one million decoded
cells and 64 MiB of decoded content. These limits apply before publishing records.

### Pipeline resource limits

| Scope | Limit |
| --- | --- |
| Text bindings in one table profile | 64 roles |
| Combined source tables / combined decoded field content | 256 MiB each |
| One MSBT source / decompressed resource | 64 MiB each |
| One MSBT decoded text, record and alias expansion | 256 MiB |
| Per-language raw-message inputs / expanded entity text | 256 MiB each |
| One persisted extraction report | 64 MiB |
| All prepared language archives and reports | 512 MiB |

Profile byte size, table count, row count and string length are specified with their fields above.

## Text bindings

A binding is `{"field":"…","role":"…","message_file":"…"}`. `message_file` is a normal
relative path beneath the selected language directory. Its exact filename is used across
selected languages. `field` identifies the descriptor field whose decoded value supplies
the MSBT label. The association is scoped to that file; identical labels in other files do
not override it.

The `name` role supplies a display name. Other roles, such as `help`, `help_enhanced`, or
`command_help`, remain separate metadata records; their exact availability and meaning depend
on the verified source fields. The profile does not infer a variant's activation condition.
Every configured role retains the text-resolution and raw/token evidence defined by Game Catalog
Data. Empty/missing names use native identity, and missing descriptions do not remove the entity.
The optional `name_arg` role can supply the catalog's supported name projection. A role binding does
not establish arbitrary game-specific control semantics. Asset Extraction Tool defines supported
MSBT syntax and malformed-resource failure behavior.

## Category rules and identity conflicts

A category rule has `raw_kind`, optional/null `raw_usage`, and a category accepted by
`ItemKind` (for example `Sword`, `Shield`, `Accessory`, or `Item`). A missing `raw_usage`
matches any usage for the given kind. More than one matching rule is an error, including a
general rule overlapping a specific rule. No matching rule means display category `Item`
and classification `Unmapped`. A matching rule stores `Mapped(category)`, so an explicit
mapping to `Item`/`Other` remains distinguishable from no mapping. Original numeric values
are stored in both cases.

These are explicit mappings, not a direct cast from raw values to the editor enum. A mapping
does not supply stack homes/capacities, skill roles, or all conditions needed for a write.

The row key is hashed as its original UTF-8 bytes. Message namespaces (`MIID_`, `MSID_`,
`MPID_`, `MJID_`) and derived help identities are rejected as native records. Different
native IDs remain separate even when their translated names are identical. Different IDs
with the same hash in one entity kind fail rather than silently replacing an entry.

Duplicate IDs inside one decoded table fail. Across table entries, identical decoded fields
and selected metadata are retained once with their distinct source rows combined. The report
records a coalesced merge. Conflicting definitions fail under `unique`.
Under `replace`, a later entry may replace an earlier definition with the same native ID;
the report records both table paths and a replaced action. It cannot replace a different ID
that happens to collide. The profile must establish the
intended ordering from verified game/resource behavior.

## Complete synthetic example

**This JSON is a configuration-shape example for an invented fixture, not a real FEFW
profile.** `FixtureItem.bin`, `fixture_text_ref`, all offsets, the kind/usage values, and
the all-zero SHA-256 below are deliberately artificial. There is no bundled source file
matching this fingerprint. Replace these values only after measuring a corresponding input;
do not apply the example's offsets or category values to production game data.

```json
{
  "format_version": 1,
  "language_directories": {
    "en": "USen"
  },
  "tables": [
    {
      "path": "GameData/FixtureItem.bin",
      "sha256": "0000000000000000000000000000000000000000000000000000000000000000",
      "kind": "item",
      "layout": {
        "descriptor_range": { "start": 32, "end": 160 },
        "row_range": { "start": 160, "end": 256 },
        "row_size": 48,
        "row_count": 2,
        "string_range": { "start": 256, "end": 768 },
        "pointer_base": 32,
        "key_offset": 8,
        "string_types": ["fixture_text_ref"]
      },
      "texts": [
        {
          "field": "FixtureNameRef",
          "role": "name",
          "message_file": "FixtureItem.msbt.zst"
        },
        {
          "field": "FixtureHelpRef",
          "role": "help",
          "message_file": "FixtureItem.msbt.zst"
        }
      ],
      "raw_kind_field": "FixtureKind",
      "raw_usage_field": "FixtureUsage",
      "item_categories": [
        { "raw_kind": 200, "raw_usage": 201, "category": "Sword" }
      ],
      "merge": "unique"
    }
  ]
}
```

For this invented layout the four descriptors would define two eight-byte string-reference
fields at row offsets 24 and 32, and two one-byte numeric fields at offsets 40 and 41. The
two 48-byte rows would carry their independent native keys at row offset 8. Message keys
stored in the fields would resolve in `Msg/USen/FixtureItem.msbt.zst`. This illustrates the
separation of identities and text references; it does not establish any actual game field.

## Output boundary and implementation entry points

The exact profile-file bytes are hashed into the language archive; changing JSON formatting changes
that digest. Publication order, read-back and report contents are defined by Asset Extraction Tool;
runtime compatibility and bundle validation are defined by Game Catalog Data. The synthetic example
above establishes configuration shape, not evidence for a production dump.

`crates/fefw-extractor/src/extraction.rs` validates profiles and bindings; `game_data.rs` implements
bounded decoding. Update these references after source movement or splitting, together with any
changed fields, validation conditions or limits.
