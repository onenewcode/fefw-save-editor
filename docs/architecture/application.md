# Architecture — Application Layer

The application layer (`fefw-core::app`) orchestrates domain mutations and queries.

- **Commands + Memento.** Callers can execute reversible `Command` objects directly or use
  `UndoRedoManager`, which keeps a bounded undo/redo history of command objects with inverse
  state and human-readable descriptions. Typed workspace edits can execute commands on their
  private candidates. Desktop roster creation and deletion enter the session through
  `EditIntent::CreateUnit` and `EditIntent::DeleteUnit`.
- **Shared in-place writes.** Commands and `BatchPropagator` delegate fixed-width edits to
  the `SaveFile` aggregate; a missing `GameUserData` or `Header` block returns an error
  instead of silently skipping that slot. Support-point commands validate targets and
  propagate write failures; batch flag unlock stages edits and commits only after all
  writes succeed.
- **Diff.** `SaveDiff::compute(old, new)` produces a field-level delta list for Units,
  Convoy, Economy, Settings, and Flags. Units are matched by PID through a map, so multiple
  unit records with the same PID collapse to one entry per side. Support matrices require
  a catalog-provided hash set and are intentionally excluded. The current UI does not
  call this API. Workspace pending changes use a separate comparison keyed by baseline
  and working record identities. `SaveDiff` remains a partial legacy semantic comparison.
- **Search.** `SearchEngine` indexes units, items, and flags and queries them with
  `nucleo-matcher` fuzzy matching.
- **Batch.** `BatchPropagator` synchronizes gold, currencies, settings, convoy, and
  individual units across multiple `SaveFile` targets.
- **Workspace.** Workspace session identity (`WorkspaceId`, `SessionId`, `FolderGeneration`,
  `DocumentGeneration`, `PathKey`, `FileId`, `OpaqueRecordId`, `FieldId`) and coverage policies
  (`CoveragePolicy`, `ExcludedObservation`, `VersionCoverage`). The `managed-files-v2` policy
  excludes exact root `Global` and final path components with a `.bak` suffix at any depth,
  using an ASCII case-insensitive suffix match. The reader records metadata for these entries,
  skips their subtrees when they are directories, and manages the remaining regular files.
  Provides `DocumentBuffer`, `RecordIndex` for stable entity position mapping, typed `EditIntent`
  with candidate publication and no-op suppression. `PendingChangeSet` compares baseline
  and working values using stable record IDs, including duplicate PIDs. Scoped discard
  constructs and validates candidates from current values and the accepted baseline;
  it does not replay a command log. Previews carry a session revision and stale previews
  are rejected, including mismatched session identities or document generations.
  Net-zero content changes reconcile record identities without reusing retired IDs.
  The dirty predicate compares actual content. A dirty file gets the whole-file
  `document.content` difference when semantic comparison fails or returns no differences.

## Source files (`crates/fefw-core/src/app/`)

| File | Contents |
| :--- | :--- |
| `mod.rs` | Application module declarations and re-exports |
| `commands.rs` | `Command` trait and implementations: `SetGoldCommand`, `SetRenownCommand`, `SetKarmaCommand`, `SetUnitLevelExpCommand`, `SetUnitStatsCommand`, `SetUnitMasteryCommand`, `SetUnitItemsCommand`, `SetUnitSkillListCommand`, `SetUnitSkillCommand`, `SetUnitClassCommand`, `SetUnitHpCommand`, `SetConvoySlotQtyCommand`, `ReplaceConvoySlotCommand`, `RepairConvoyCommand`, `MaxAllConvoyCommand`, `SetFlagCommand`, `SetSupportPairPointsCommand`, `BatchSetSupportPointsCommand`, `BatchUnlockSupportConversationsCommand`, `SetGameSettingsCommand` |
| `memento.rs` | `UndoRedoManager` (bounded undo/redo stack) |
| `diff.rs` | `SaveDiff::compute` |
| `search.rs` | `SearchEngine` (nucleo-matcher) |
| `batch.rs` | `BatchPropagator` (multi-slot sync) |
| `workspace/mod.rs` | Workspace module declarations and re-exports |
| `workspace/identity.rs` | Workspace identity types (`WorkspaceId`, `SessionId`, `FolderGeneration`, `DocumentGeneration`, `ScanGeneration`, `FileId`, `OpaqueRecordId`, `FieldId`, `PathKey` with lossless Unix components). `WorkspaceId::from_folder_path` uses FNV-1 64 on the canonical path when available. |
| `workspace/coverage.rs` | Coverage policy `managed-files-v2`, exact root `Global` and case-insensitive `.bak` exclusions, `ExcludedObservation`, `VersionCoverage` |
| `workspace/document.rs` | `DocumentBuffer`, `DocumentEntry`, `DocumentRevision`, baseline/current `RecordIndex`, allocation watermark, support hash context, unchanged-container preservation and saved-baseline acceptance |
| `workspace/editing.rs` | Strongly-typed `EditIntent`, atomic execution, and `EditResult` |
| `workspace/fields.rs` | Stable document and unit-record numeric targets, range limits, packed level/EXP, HP and convoy-quantity merging, validated candidate preparation and atomic publication |
| `workspace/changes.rs` | `PendingChangeSet`, `PendingDiff`, `DiscardScope`, `DiscardPreview` |
| `workspace/discard.rs` | Candidate reconstruction for field/record/file/workspace scopes and codec read-back; stable record restoration without command replay |
| `workspace/session.rs` | `WorkspaceSession` coordinating document buffers, intent application, revision-bound discard previews and all-candidate publication |
