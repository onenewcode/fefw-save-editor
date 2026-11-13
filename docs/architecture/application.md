# Architecture — Application Layer

The application layer (`fefw-core::app`) orchestrates domain mutations and queries.

- **Commands + Memento.** Edits are `Command` objects (`SetGoldCommand`,
  `SetUnitLevelExpCommand`, `SetUnitStatsCommand`, `SetUnitMasteryCommand`, `SetUnitClassCommand`,
  `SetUnitHpCommand`, `SetConvoySlotQtyCommand`, `ReplaceConvoySlotCommand`, `RepairConvoyCommand`,
  `MaxAllConvoyCommand`, `SetFlagCommand`, `SetGameSettingsCommand`, …) executed
  through `UndoRedoManager`, which keeps a bounded undo/redo stack of reversible
  snapshots with human-readable labels.
- **Diff.** `SaveDiff::compute(old, new)` produces a field-level delta list consumed by
  the pre-save diff drawer.
- **Search.** `SearchEngine` indexes units, items, and flags and queries them with
  `nucleo-matcher` fuzzy matching.
- **Batch.** `BatchPropagator` synchronizes gold, currencies, settings, convoy, and
  individual units across multiple `SaveFile` targets.

## Source files (`crates/fefw-core/src/app/`)

| File | Contents |
| :--- | :--- |
| `commands.rs` | `Command` trait; `SetGoldCommand`, `SetUnitLevelExpCommand`, `SetUnitStatsCommand`, `SetUnitMasteryCommand`, `SetUnitClassCommand`, `SetUnitHpCommand`, `SetConvoySlotQtyCommand`, `ReplaceConvoySlotCommand`, `RepairConvoyCommand`, `MaxAllConvoyCommand`, `SetFlagCommand`, `SetGameSettingsCommand` |
| `memento.rs` | `UndoRedoManager` (bounded undo/redo stack) |
| `diff.rs` | `SaveDiff::compute` |
| `search.rs` | `SearchEngine` (nucleo-matcher) |
| `batch.rs` | `BatchPropagator` (multi-slot sync) |
