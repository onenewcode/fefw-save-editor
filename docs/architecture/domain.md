# Architecture — Domain Model

`SaveFile` is the aggregate root. It owns the `SaveContainer` and the parsed `SaveTree`,
and exposes typed accessors that locate and parse child aggregates on demand:

| Aggregate | Responsibility | Key invariants |
| :--- | :--- | :--- |
| `UnitAggregate` | One unit record: 9 gained stats (s16), level/exp, HP, person/class ids, weapon masteries, class list, carried items, skill lists | level 1..99; items tagged `0x41` (5B) / `0x61` (13B); skills tagged `0x43` |
| `ConvoyAggregate` | Transporter warehouse | fixed 1,329 slots; empty = 2B, occupied = 7B/15B; salvage/repair restores alignment |
| `SupportMatrixAggregate` | Support point pairs + conversation flags | 12-byte entries; points 0..3200; `extra` word preserved |
| `FlagRegistryAggregate` | `GameUserData` flag maps | narrow 5B (`hash,u8`) vs wide 9B (`hash,0xFF,i32`); promotion triggers a splice |
| `EconomyAggregate` | Gold, renown, karma shards | gold @ +6, renown @ +10, karma @ +15 within `GameUserData` |
| `RidePool` / `LegionPool` | Mount / battalion storage | 200 rides, 300 legions |
| `Catalog` | Static entity metadata | embedded YAML, keyed by 32-bit id hash |
| `UnitPreset` | Serializable unit build templates | JSON import/export; god-mode / base-reset templates |

In-place writers (e.g. `write_stats_in_place`, `write_gold_in_place`) mutate fixed-width
fields directly; variable-length changes (items, skills, flags, convoy, unit lifecycle)
route through `splice`. Field-level binary semantics belong to the save-format
specification.

## Source files (`crates/fefw-core/src/domain/`)

| File | Contents |
| :--- | :--- |
| `save_file.rs` | `SaveFile` aggregate root; accessors, unit lifecycle, `save_atomic` |
| `unit.rs` | `UnitAggregate`, `UnitStats`, `CarriedItem`, `WeaponMastery`, in-place writers |
| `convoy.rs` | `ConvoyAggregate`, `ConvoySlot`, `CONVOY_CAPACITY` (1329), salvage |
| `support_matrix.rs` | `SupportMatrixAggregate`, conversation flag hashing |
| `flag_registry.rs` | `FlagRegistryAggregate`, `FlagMap`, `FlagEntry` (narrow/wide) |
| `economy.rs` | `EconomyAggregate`, `GameSettings` |
| `mounts.rs` | `RidePool` (200), `LegionPool` (300) |
| `catalog.rs` | `Catalog` — embedded YAML entity metadata |
| `preset.rs` | `UnitPreset` JSON templates |
