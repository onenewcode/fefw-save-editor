# Architecture — Workspace editing

The workspace application model owns accepted baselines, working domain documents,
stable record identities and pending differences. It has no NSH or catalog dependency.
The desktop adapter keeps an `AppState.save_file` projection. Roster creation and deletion
submit `EditIntent::CreateUnit` and `EditIntent::DeleteUnit` through the session. Economy and
campaign-setting controls resolve their active document through
`WorkspaceSession::numeric_target`, submit one validated candidate batch, and refresh
the projection only after publication. The unit overview resolves the selected row to
an `OpaqueRecordId`, then submits Level, EXP, current HP and maximum HP through
`record_numeric_target`; its input labels never become the mutation target.
The gained-stats panel sends its changed leaf fields as one record batch for an
individual edit, `Max all`, or reset, so the panel does not issue index-based commands
or publish partially updated attributes.
The mastery panel likewise resolves the selected row to an `OpaqueRecordId`; individual
edits and `Max all` address only the unit's existing mastery entries and publish them in
one validated record batch. A missing mastery position is unavailable rather than being
synthesized as a new zero-valued entry.
Convoy quantity controls resolve occupied document slots through
`NumericField::ConvoyQuantity`, accept only values from one through 99, and publish all
changed slot quantities as one typed intent. That intent validates every requested slot
against a private convoy copy and calls `replace_convoy` at most once. Empty or missing
slots are unavailable and reject the complete batch. Structural repair and slot clearing
still use their separate legacy command paths.

## State and source files

| File under `crates/fefw-core/src/app/workspace/` | Implemented responsibility |
| --- | --- |
| `identity.rs` | Workspace/session/file/generation and field/record identifiers; lossless Unix path components |
| `coverage.rs` | Managed-file coverage policy and metadata for exact root `Global` and case-insensitive `.bak` exclusions |
| `document.rs` | Raw baseline/working bytes, parsed baseline/working saves, baseline/current record indices, support hash context and document revision |
| `editing.rs` | Typed forward intents, batched convoy quantity replacement, candidate domain changes, no-op detection and structural identity updates |
| `fields.rs` | Stable document and unit-record numeric targets, range limits, packed level/EXP, HP and convoy-quantity merging, validated candidate preparation and atomic publication |
| `changes.rs` | Current semantic differences with stable field keys and a whole-file fallback when a dirty file has no semantic differences to display |
| `discard.rs` | Restore selected baseline values on private candidates and validate codec read-back |
| `session.rs` | Intent dispatch, session revision, discard preview validation and publication of all successful candidates |
| `mod.rs` | Module declarations and public exports |

The reader observes exact root `Global` and entries whose final component ends in `.bak`
as metadata only. The `.bak` suffix match uses ASCII case-insensitive comparison at any
depth. Excluded directories are skipped before traversal.

## Identity and pending differences

`DocumentBuffer` stores separate baseline and current `RecordIndex` values. IDs belong
to records rather than PIDs or array positions. A newly created record receives an ID at the
appended position used by `SaveFile::new_unit`; existing IDs keep their positions.
Deletion shifts surviving positions. Discard preserves baseline IDs and the allocation
watermark, so a subsequently created record cannot reuse an ID retired by discard.
When structural edits produce exactly the accepted bytes, intent and discard
publication reconcile baseline identities to the current record order without
resetting that watermark. A later field discard therefore cannot treat an equivalent
replacement as a newly added record and delete it.

The pending comparison matches baseline/current units by these IDs and uses fixed
field keys for level, EXP, HP, class and gained stats, plus
`unit.mastery.{index}` for each mastery entry. Economy and settings are compared per
field; convoy replacements keep the object and quantity in one dependency, while a
quantity change to the same object stays independent. Flag values are keyed by map, hash,
and repeated-hash occurrence. Support comparisons use hashes retained from typed support
intents rather than acquiring a dependency on the game catalog.

Unit numeric targets carry the stable record identity alongside the leaf field. A batch
that changes level and EXP submits one packed intent with both final values; current and
maximum HP likewise share one intent, while all changed gained stats for a record share
one stats intent. Existing mastery positions are validated during target resolution and
the same record can publish several mastery-exp updates in one batch. Targets for
different records remain independent even when the units have the same person ID.
Convoy quantities use `convoy.slot.{index}.qty` field keys. Multiple occupied slots merge
into one `SetConvoySlotQuantities` intent, and one candidate convoy replacement preserves
the per-slot pending differences without repeating the splice engine for every quantity.

The dirty predicate compares the parsed saves' payload and raw container bytes when both
are available, and otherwise compares the raw document buffers. For a dirty file, the
pending list shows `document.content` when semantic comparison fails or yields an empty
list. That entry applies to the whole file. If the comparison finds field differences,
the pending list shows those entries alone.

## Scoped discard and publication

`preview_discard` returns the exact current differences, session identity and revision,
folder generation, and every document's identity, generation and revision.
`apply_discard` checks these bindings and recomputes the preview before applying it.
Missing file/record targets fail without changing any document. `discard_pending` is
the immediate form, producing and applying a preview in one call.

Each affected document is cloned privately. Field reconstruction restores that field's
baseline value while keeping the current values of unrelated fields; it does not
replay earlier commands or batch presets. Record reconstruction copies the accepted
record or removes a record added after the baseline. A deleted baseline record is
reinserted relative to surviving baseline records, preserving current records and IDs.
The domain insertion uses a single zero-length splice, so pointers to surviving
records move with them instead of being retargeted by repeated record replacement.
File/workspace discard restores the corresponding complete baseline.

Candidates are encoded, decoded, checked for header/payload integrity and checked
against the identity count. Only after every candidate succeeds are document buffers
published and the session revision advanced. Unsupported granular reconstruction
returns an error; it never silently expands the scope. The `unit.record` structural
scope explicitly previews all changes to that record. Individual item/skill/class-list
reconstruction is not yet implemented.

`rewrite_flag_map` in the domain layer uses the aligned splice engine and AST
read-back. Widening an existing narrow flag updates that entry instead of appending a
duplicate; discard can restore its original width or remove an added entry.

## Encoding and accepted saves

When the dirty predicate is false, `encode_working` returns the original accepted bytes,
including when edits return the document to baseline. Changed parsed saves use compression
level 19. `accept_saved` installs the supplied raw bytes, hash, and length and copies the
working save and record index into the parsed baseline and baseline index. It advances the
document revision. The desktop save adapter also advances the session revision after this
handoff, invalidating older previews.

The desktop adapter returns `SaveOutcome::NoChange` without creating a new version,
reconciling byte-equivalent record identities and advancing the session revision if needed.
Successful save paths clear the adapter's legacy dirty flag after the session has no
pending changes. The save guard rejects unsettled `DraftTable` entries anywhere in the
directory, including
legacy unscoped entries. The toolbar count and pending review include all of these inputs.
Directory-wide discard clears every draft; document discard clears only that document.
Save completion preserves the table. A successful folder open clears the prior session's
drafts only after the replacement has loaded successfully.

On open, the desktop coordinator opens the history repository, invokes marker recovery,
then captures the folder. It rejects a capture without managed files and builds the session
from the recovered capture.

## Verification scope

`tests/common/mod.rs` builds a deterministic legal container with two same-PID units,
economy, settings, a Convoy block with two occupied slots, and two flag maps including
repeated hashes. `edit_state_tests.rs` uses that fixture unconditionally.
`edit_identity_regressions.rs` covers duplicate-PID differences, append identity,
partial stat discard, retired IDs, failure preservation, deleted-record restoration,
structural edit preservation, stale previews and acceptance of a saved clone.
It also covers external pointers to surviving records, equivalent-record normalization
after edits or scoped discard, original-map flag widening, restoring narrow encoding,
removing only a newly added flag, and rejecting cross-session/generation previews.
`workspace_fields_tests.rs` covers typed field target resolution, reading snapshots,
validated candidate preparation, range limits, value conflicts, duplicate field rejection,
stale revisions, identity boundaries, record/document target-shape validation, and a
unit batch that proves packed-field values and multiple mastery entries are merged
without changing a duplicate-PID sibling. It also verifies an absent mastery position is
rejected rather than treated as a new entry. Convoy coverage verifies occupied-slot
targeting, exact quantity keys, one-through-99 bounds, multi-slot publication, and
atomic rejection of a batch containing an empty slot.
`workspace_numeric_edits.rs` in `fefw-ui` covers the adapter batch path for all economy
and campaign fields: one session revision for the batch, exact pending field keys,
projection refresh, successful save, and persisted values read back from a synthetic
container. It also publishes level/EXP, HP and gained-stat batches through a stable
record identity, covers all nine stat-array positions, and verifies that a duplicate-PID
sibling remains unchanged; mastery entries use the same batch and persisted read-back
path. The synthetic convoy block verifies multi-slot quantity publication and saved
read-back through the desktop adapter.

These are application/codec tests. They do not verify the current controls, focus,
IME, complete draft settlement, source transaction failure handling or native UI.
