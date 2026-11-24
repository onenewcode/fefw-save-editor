# Architecture — Domain Model

`SaveFile` is the aggregate root. It owns the `SaveContainer`, `BlockTable`, and `SaveTree`,
and exposes typed accessors that locate and parse child aggregates on demand:

| Aggregate | Responsibility | Key invariants |
| :--- | :--- | :--- |
| `UnitAggregate` | One unit record with 9 gained stats (s16 in the order HP, Str, Mag, Dex, Spd, Lck, Def, Res, Cha), level/EXP, HP, person/class IDs, masteries, class list, carried items, and skill lists | Carried items use `0x41` (5 bytes) or `0x61` (13 bytes). `SaveFile::write_skill_list` writes a `0x00`, `u16` count, `0x00` prefix and defaults to tag `0x43` for new IDs. That writer and `SaveFile::write_carried_items` pad to 4 bytes, splice the section, then reparse it before reporting success. |
| `ConvoyAggregate` | Transporter warehouse | Serialization and repair normalize to 1,329 slots. Empty slots take 2 bytes and occupied slots take 7 or 15 bytes. |
| `SupportMatrixAggregate` | Support point pairs + conversation flags | 12-byte entries; points 0..3200; `extra` word preserved |
| `FlagRegistryAggregate` | `GameUserData` flag maps | Narrow entries take 5 bytes (`hash,u8`) and wide entries take 9 bytes (`hash,0xFF,i32`). Width transitions, additions, and removals use aligned splice and AST read-back through `SaveFile`. |
| `EconomyAggregate` | Gold, renown, karma shards | tag 23 at `node.start + 4`; gold @ body + 6, renown @ body + 10, karma @ body + 15 within `GameUserData` body |
| `RidePool` / `LegionPool` | Mount / battalion storage | 200 rides, 300 legions; unused slots padded with 0x00 single-byte markers |
| `UnitPreset` | Serializable unit build templates | JSON import/export; god-mode / base-reset templates |

In-place writers (e.g. `write_stats_in_place`, `write_gold_in_place`) mutate fixed-width
fields directly; variable-length changes (items, skills, flags, convoy, unit lifecycle)
route through `splice`. Field-level binary semantics belong to the save-format
specification.

`SaveFile::set_gold`, `set_currencies`, and `set_settings` are the shared fixed-width
mutation entry points for commands and batch synchronization. They return an error when
the corresponding block is missing. The economy parser checks field offsets against the
payload length. The settings setter passes the `Header` block slice to its writer.
Preset JSON failures carry contextual `SaveError::Corrupted` messages.

`SaveFile::new_unit` synthesizes a fresh record at level 1 with 0 EXP, 20/20 HP, and empty
inventory, arts, skills, masteries, and class history. Creation rejects an existing Person ID.
Loaded saves can contain duplicate PIDs, which the workspace tracks with distinct record IDs.
`SaveFile::unit_count` and `find_unit_index_by_pid` inspect header offsets and Person IDs
without deserializing unit bodies. Scoped discard uses the crate-internal `copy_unit_from`
to replace a current record and `insert_unit_from` to reinsert a deleted one. Reinsertion
uses a single aligned splice that relocates references to surviving records.
`UnitPreset` covers identity, class, level/EXP, HP, gained stats, and mastery EXP.

`SaveFile::set_flag` rewrites an existing entry in its original map when its width changes.
`SaveFile::remove_flag` splices the entry out of its map. The internal `rewrite_flag_map`
helper serializes one map through aligned splice and AST read-back. Workspace discard uses
the same helper to restore an entry's original width or remove a newly added entry.

`convoy_topology` is a separate, language-free capability model; it does not mutate `SaveFile`.
`EvidenceProfile` records a build label, optional save version, `FormatFamily`, codec version,
`ScopeId` (`Main` or an indexed embedded payload plus member path), a `CatalogFingerprint`, and
per-`EditAction` evidence. `EvidenceLevel` distinguishes `Unknown`, `Inferred`,
`SourceConfirmed`, `SampleValidated`, and `GameValidated`; only `GameValidated` admits a write,
and a missing action entry stays `Unknown`. `EvidenceProfile::source_confirmed_131072` records
the externally documented 1.1.1 / 131072 shape as `SourceConfirmed` without claiming a save or
game round trip.

`ConvoyTopology::try_new_131072` describes the candidate 999-regular-slot plus 330-fixed-stack
layout: regular slots are `0..=998`, stack ordinal `n` has home `999 + n`, and capacity is
validated in `1..=999`. Construction rejects a wrong or duplicate home, duplicate item rule, or
out-of-range capacity. `ConvoyLayoutState` keeps observed counts as `Uninitialized` (`0`),
`Initialized` (1329), `Anomalous`, or `Unknown` without normalizing them. An item without a
verified rule stays `Stackability::Unknown`; no name, translation, current holder, or UI tab
becomes stackability evidence. `ScopeCapability` records a scope access state and a separate
`ActionCapability` for `Read`, `Set`, `Add`, `Replace`, `Remove`, `Batch`, and `Repair`; writes
require their own `GameValidated` evidence. The fingerprint is a drift check only, not a save
checksum and not proof that a rule is correct.

## Source files (`crates/fefw-core/src/domain/`)

| File | Contents |
| :--- | :--- |
| `save_file.rs` | `SaveFile` aggregate root; accessors, unit lifecycle and insertion, original-map flag reconstruction, `save_atomic` |
| `unit.rs` | `UnitAggregate`, `UnitStats`, `CarriedItem`, `WeaponMastery`, in-place writers |
| `convoy.rs` | `ConvoyAggregate`, `ConvoySlot`, `CONVOY_CAPACITY` (1329), salvage |
| `convoy_topology.rs` | `ConvoyTopology`, `EvidenceProfile`, `ScopeCapability`, `ActionCapability`, `Stackability`, `ConvoyLayoutState`, `CatalogFingerprint`, 131072 consts |
| `support_matrix.rs` | `SupportMatrixAggregate`, conversation flag hashing |
| `flag_registry.rs` | `FlagRegistryAggregate`, `FlagMap`, `FlagEntry` (narrow/wide) |
| `economy.rs` | `EconomyAggregate`, `GameSettings`, `Difficulty`, `GameMode` |
| `mounts.rs` | `RidePool` (200), `LegionPool` (300) |
| `preset.rs` | `UnitPreset` JSON templates |
