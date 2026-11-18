# Architecture — Domain Model

`SaveFile` is the aggregate root. It owns the `SaveContainer` and the parsed `SaveTree`,
and exposes typed accessors that locate and parse child aggregates on demand:

| Aggregate | Responsibility | Key invariants |
| :--- | :--- | :--- |
| `UnitAggregate` | One unit record: 9 gained stats (s16: HP, Str, Mag, Dex, Spd, Lck, Def, Res, Cha), level/exp (u16 cumulative EXP), HP, person/class ids, weapon masteries, class list, carried items, skill lists | level 1..99; items tagged `0x41` (5B) / `0x61` (13B); skills tagged `0x43`; a skill-list section body is `[0x00, count: u16, 0x00, (tag, id) * count]` padded to 4 bytes and can be resized through the splice engine (`SaveFile::write_skill_list`), which relocates the record end and following sections and re-parses the list before reporting success; the carried-items section body is a concatenation of tagged records padded to 4 bytes and can likewise be resized (`SaveFile::write_carried_items`) |
| `ConvoyAggregate` | Transporter warehouse | fixed 1,329 slots; empty = 2B, occupied = 7B/15B; salvage/repair locates damaged nodes and restores alignment |
| `SupportMatrixAggregate` | Support point pairs + conversation flags | 12-byte entries; points 0..3200; `extra` word preserved |
| `FlagRegistryAggregate` | `GameUserData` flag maps | narrow 5B (`hash,u8`) vs wide 9B (`hash,0xFF,i32`); width transitions, additions, and removals are spliced through `SaveFile` and re-parsed |
| `EconomyAggregate` | Gold, renown, karma shards | tag 23 at `node.start + 4`; gold @ body + 6, renown @ body + 10, karma @ body + 15 within `GameUserData` body |
| `RidePool` / `LegionPool` | Mount / battalion storage | 200 rides, 300 legions; unused slots padded with 0x00 single-byte markers |
| `UnitPreset` | Serializable unit build templates | JSON import/export; god-mode / base-reset templates |

In-place writers (e.g. `write_stats_in_place`, `write_gold_in_place`) mutate fixed-width
fields directly; variable-length changes (items, skills, flags, convoy, unit lifecycle)
route through `splice`. Field-level binary semantics belong to the save-format
specification.

`SaveFile::set_gold`, `set_currencies`, and `set_settings` are the shared fixed-width
mutation entry points. Application commands and batch synchronization reuse them, so
block lookup, bounds, and missing-block errors stay in one place. Preset and snapshot
metadata failures are reported as `SaveError::Corrupted` with JSON context, leaving the
public error enum unchanged. `SaveFile::set_flag` rewrites the containing map when the value
changes width, and `SaveFile::remove_flag` removes an entry from its containing map; both
operations route through `splice`.

`SaveFile::copy_unit_from` is crate-internal and only used by discard's replace path; `new_unit` synthesizes a fresh unit record from the documented layout (zeroed
inventory, arts, skills, masteries, and class history; level 1, 0 EXP, 20/20 HP) and rejects a
Person ID that already exists in the file, because a save holds one record per character
identity. There is no clone/copy entry point that duplicates a character: `CloneUnit`,
`copy_unit_within`, and the roster clone action were removed. Creation and restore paths splice
into the target pool without deep-cloning the `SaveFile`. `SaveFile::unit_count` and `find_unit_index_by_pid` inspect header
offsets and Person IDs without deserializing unit bodies.
Workspace record restoration uses internal `SaveFile::insert_unit_from`: it copies
one source record into a single aligned insertion while the splice engine relocates
existing references to surviving records.
`UnitPreset` covers identity, class, level/EXP, HP, gained stats, and mastery EXP;
inventory replacement is not part of the preset contract.

`SaveFile::set_flag` widens an existing narrow entry in its original map instead of
appending a duplicate hash. The internal `rewrite_flag_map` helper serializes one
map through aligned splice and AST read-back; workspace discard uses the same helper
to restore an entry's original width or remove a newly added entry.

## Source files (`crates/fefw-core/src/domain/`)

| File | Contents |
| :--- | :--- |
| `save_file.rs` | `SaveFile` aggregate root; accessors, unit lifecycle and insertion, original-map flag reconstruction, `save_atomic` |
| `unit.rs` | `UnitAggregate`, `UnitStats`, `CarriedItem`, `WeaponMastery`, in-place writers |
| `convoy.rs` | `ConvoyAggregate`, `ConvoySlot`, `CONVOY_CAPACITY` (1329), salvage |
| `support_matrix.rs` | `SupportMatrixAggregate`, conversation flag hashing |
| `flag_registry.rs` | `FlagRegistryAggregate`, `FlagMap`, `FlagEntry` (narrow/wide) |
| `economy.rs` | `EconomyAggregate`, `GameSettings`, `Difficulty`, `GameMode` |
| `mounts.rs` | `RidePool` (200), `LegionPool` (300) |
| `preset.rs` | `UnitPreset` JSON templates |
