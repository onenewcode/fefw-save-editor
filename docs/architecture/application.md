# Architecture — Application Layer

The application layer (`fefw-core::app`) orchestrates domain mutations and queries.

- **Commands + Memento.** Edits are `Command` objects (`SetGoldCommand`,
  `SetUnitLevelExpCommand`, `SetUnitStatsCommand`, `SetUnitMasteryCommand`, `SetUnitClassCommand`,
  `SetUnitHpCommand`, `SetConvoySlotQtyCommand`, `ReplaceConvoySlotCommand`, `RepairConvoyCommand`,
  `MaxAllConvoyCommand`, `SetFlagCommand`, `SetGameSettingsCommand`, …) executed
  through `UndoRedoManager`, which keeps a bounded undo/redo stack of reversible
  snapshots with human-readable labels.
- **Shared in-place writes.** Commands and `BatchPropagator` delegate fixed-width edits to
  the `SaveFile` aggregate; a missing `GameUserData` or `Header` block returns an error
  instead of silently skipping that slot.
- **Diff.** `SaveDiff::compute(old, new)` produces a field-level delta list (Units matched by PID,
  Convoy, Economy, Settings, Flags) consumed by the pre-save visual diff drawer. Support matrices
  require a catalog-provided hash set and are intentionally excluded.
- **Search.** `SearchEngine` indexes units, items, and flags and queries them with
  `nucleo-matcher` fuzzy matching.
- **Batch.** `BatchPropagator` synchronizes gold, currencies, settings, convoy, and
  individual units across multiple `SaveFile` targets.

## Source files (`crates/fefw-core/src/app/`)

| File | Contents |
| :--- | :--- |
| `commands.rs` | `Command` trait; `SetGoldCommand`, `SetRenownCommand`, `SetKarmaCommand`, `SetUnitLevelExpCommand`, `SetUnitStatsCommand`, `SetUnitMasteryCommand`, `SetUnitClassCommand`, `SetUnitHpCommand`, `SetConvoySlotQtyCommand`, `ReplaceConvoySlotCommand`, `RepairConvoyCommand`, `MaxAllConvoyCommand`, `SetFlagCommand`, `SetSupportPairPointsCommand`, `BatchSetSupportPointsCommand`, `BatchUnlockSupportConversationsCommand`, `SetGameSettingsCommand` |
| `memento.rs` | `UndoRedoManager` (bounded undo/redo stack) |
| `diff.rs` | `SaveDiff::compute` |
| `search.rs` | `SearchEngine` (nucleo-matcher) |
| `batch.rs` | `BatchPropagator` (multi-slot sync) |
