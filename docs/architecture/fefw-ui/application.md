# Architecture — Application Layer

The application layer (`fefw_ui::application`) orchestrates domain mutations and the
workspace use cases: open, guarded edits, save, restore, and version delete/export. It lives in
the UI crate because only the desktop editor needs a workspace session, edit intents, and a save
transaction; `fefw-cli` works directly with `fefw-core`.

- **Commands.** Callers execute `Command` objects against a save; the workspace applies them to
  private candidates before publication. Desktop roster creation and deletion enter the session
  through `EditIntent::CreateUnit` and `EditIntent::DeleteUnit`.
- **Shared in-place writes.** Commands delegate fixed-width edits to
  the `SaveFile` aggregate; a missing `GameUserData` or `Header` block returns an error
  instead of silently skipping that slot. Support-point commands validate targets and
  propagate write failures.
- **Workspace.** Workspace identity (`WorkspaceId`, `SessionId`, `FolderGeneration`,
  `DocumentGeneration`, `PathKey`, `FileId`, `OpaqueRecordId`, `FieldId`) and coverage policy
  (`CoveragePolicy`, `ExcludedObservation`, `VersionCoverage`) are domain vocabulary; the
  application layer re-exports them for adapter compatibility. The `managed-files-v2` policy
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
  The save transaction is application-owned: `save_transaction::prepare_session_save` freezes the
  workspace binding, save plan, payload bytes, and post-save baselines; `SaveSnapshot::execute` runs
  the disk transaction off-thread through `storage::persist::execute_save_outcome`, which reports a
  typed `ExecutionOutcome`; `save_transaction::finish_session_save` accepts the baselines only when
  the frozen binding (workspace, session, folder generation, and revision) still matches the live
  session. A completion whose rollback failed returns the typed `RecoveryRequired` action error and
  the adapter names the recovery state instead of a generic failure. Adapters drive those two
  functions with the session they own, so there is no second operation-state machine. Pending-save
  recovery runs on open; the editor has no separate post-failure recovery flow beyond reopening the
  folder.
- **Adapter boundary.** Presentation code imports the application layer for every
  use case and shared vocabulary: `HistoryStore` and the version types, `FileCapability`,
  `SlotInfo`, and `id_hash`. No presentation module imports `fefw_core::infra` directly. The
  state layer projects the active save through `fefw_catalog_bridge::project_save_topology` and
  injects the resulting topology; feature views never call the bridge themselves.
- **Editor application boundary (W0).** `workspace/editor_actions.rs` defines
  language-independent, document-bound targets and actions: numeric, flag, support, and typed
  inventory targets, `EditorIntent`, `EditorError`, `WorkspaceActionError`, and W0 capability
  decisions. `workspace/read_model.rs` returns owned, read-only workspace/file/unit/convoy/
  economy/support/flag/pending projections without exposing `SaveFile`, `RecordIndex`, payload,
  or infrastructure handles. `workspace/operations.rs` provides the `WorkspaceApplication`
  facade over the only session; `targets.rs`, `intents.rs`, `validation.rs`, and `capabilities.rs`
  hold its split responsibilities.
  `editor_actions` re-exports the canonical domain `ScopeId`, `PayloadPath`,
  `ActionCapability`, `CapabilityReason` and `CatalogFingerprint`, so application targets and
  `FormatProfile`/`ConvoyTopology` use one scope/capability model. The separate
  `fefw-catalog-bridge` crate implements the single assets-to-core `pipeline::convert`
  (`CatalogRuleInput -> CatalogRuleOutput`). The CLI runtime consumes it through
  `fefw_cli::catalog_topology`; the UI projects the active save through the same bridge and injects
  the resulting topology into `WorkspaceApplication` and the read model. `submit_intent` loads the
  target document, derives
  `ActionCapability` from that file's `FileCapability` (a parsed, non-protected file is
  `Writable`; protected, excluded, raw, unknown-format and decoding-failed files are `ReadOnly`
  with their own `CapabilityReason`), and rejects `CapabilityDenied` before mutating anything.
  Numeric, flag, support, economy and typed inventory intents then run through the session's
  prepared-edit path. Pending-save recovery runs on open; reopen means opening the folder again.

## Source files (`crates/fefw-ui/src/application/`)

| File | Contents |
| :--- | :--- |
| `mod.rs` | Application module declarations and re-exports |
| `storage/` | Managed-workspace services: capture, pending-save recovery, save transaction, redb history, and export — see [Workspace storage](storage.md) |
| `history.rs` | `HistoryStore`: read-side facade for committed versions (list, get, compare, read object bytes, delete) plus the version vocabulary re-exported for adapters |
| `ids.rs` | `id_hash` re-export so adapter identity lookups go through the application boundary |
| `commands.rs` | Save-file mutation commands: `SetGoldCommand`, `SetRenownCommand`, `SetKarmaCommand`, `SetUnitLevelExpCommand`, `SetUnitStatsCommand`, `SetUnitMasteryCommand`, `SetUnitItemsCommand`, `SetUnitSkillListCommand`, `SetUnitSkillCommand`, `SetUnitClassCommand`, `SetUnitHpCommand`, `ReplaceConvoySlotCommand`, `SetFlagCommand`, `SetSupportPairPointsCommand`, `SetGameSettingsCommand` |
| `workspace/mod.rs` | Workspace module declarations and re-exports |
| `workspace/document.rs` | `DocumentBuffer`, `DocumentEntry`, `DocumentRevision`, baseline/current `RecordIndex`, allocation watermark, support hash context, unchanged-container preservation and saved-baseline acceptance |
| `workspace/editing.rs` | Strongly-typed `EditIntent`, document-bound intents with private immutable identity, atomic execution, and `EditResult` |
| `workspace/editor_actions.rs` | Bound numeric/flag/support/inventory targets, `EditorIntent`, canonical domain scope/capability re-exports, `EditorError`, `WorkspaceActionError` |
| `workspace/operations.rs` | `WorkspaceApplication` facade: session ownership, read snapshots, binding capture, direct intent application |
| `workspace/targets.rs` | Numeric target resolution and per-field capability decisions |
| `workspace/intents.rs` | Guarded intent submission, session intent execution, and inventory dispatch |
| `workspace/validation.rs` | Target binding, expected value, and flag/support/inventory/action-shape validation |
| `workspace/capabilities.rs` | `ActionCapability` derivation from the target and the file's `FileCapability` |
| `workspace/save_transaction.rs` | Application-owned save transaction: `prepare_session_save`, binding-frozen `SaveSnapshot`/`SaveCompletion`, `SaveFinished`, typed disk outcome and recovery-required error |
| `workspace/open.rs` | `OpenJob`/`OpenedWorkspace`: pending-save recovery, managed-file capture, first history baseline, and slot projection; the adapter runs it on a blocking worker |
| `workspace/restore.rs` | `restore_workspace`: builds the restore plan from a committed version and runs the restore transaction; it composes synchronously so the reopened session can be installed |
| `workspace/versions.rs` | `HistoryDeleteJob` and `ExportJob`: delete a committed version or export a version package; the adapter dispatches both on blocking workers |
| `workspace/read_model.rs` | Owned read-only workspace/file/unit/convoy/economy/support/flag/pending projections; no mutable save or infrastructure handles |
| `workspace/fields.rs` | Stable document and unit-record numeric targets, range limits, packed level/EXP, HP and convoy-quantity merging, validated candidate preparation and atomic publication |
| `workspace/changes.rs` | `PendingChangeSet`, `PendingDiff`, `DiscardScope`, `DiscardPreview` |
| `workspace/discard.rs` | Candidate reconstruction for field/record/file/workspace scopes and codec read-back; stable record restoration without command replay |
| `workspace/session.rs` | `WorkspaceSession` coordinating document buffers, revision-checked bound intent application, revision-bound discard previews and all-candidate publication |
