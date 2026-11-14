# Architecture — Workspace editing

The workspace application model owns accepted baselines, working domain documents,
stable record identities and pending differences. It has no NSH or catalog dependency.
The desktop adapter's migration to this boundary is still in progress: existing domain
panes retain an `AppState.save_file` projection and some legacy mutation paths.

## State and source files

| File under `crates/fefw-core/src/app/workspace/` | Implemented responsibility |
| --- | --- |
| `identity.rs` | Workspace/session/file/generation and field/record identifiers; lossless Unix path components |
| `coverage.rs` | Managed-file coverage policy and exact root `Global` exclusion metadata |
| `document.rs` | Raw baseline/working bytes, parsed baseline/working saves, baseline/current record indices, support hash context and document revision |
| `editing.rs` | Typed forward intents, candidate domain changes, no-op detection and structural identity updates |
| `fields.rs` | Stable numeric field targets, range limits, validated candidate preparation and atomic publication |
| `changes.rs` | Current semantic differences with stable field keys; whole-file fallback for otherwise unexplained content changes |
| `discard.rs` | Restore selected baseline values on private candidates and validate codec read-back |
| `session.rs` | Intent dispatch, session revision, discard preview validation and publication of all successful candidates |
| `mod.rs` | Module declarations and public exports |

## Identity and pending differences

`DocumentBuffer` stores separate baseline and current `RecordIndex` values. IDs belong
to records rather than PIDs or array positions. A clone receives an ID at the appended
position used by `SaveFile::copy_unit_within`; existing IDs keep their positions.
Deletion shifts surviving positions. Discard preserves baseline IDs and the allocation
watermark, so a subsequently created record cannot reuse an ID retired by discard.
When structural edits produce exactly the accepted bytes, intent and discard
publication reconcile baseline identities to the current record order without
resetting that watermark. A later field discard therefore cannot treat an equivalent
replacement as a newly added record and delete it.

The pending comparison matches baseline/current units by these IDs and uses fixed
field keys for level, EXP, HP, class, gained stats and mastery entries. Economy and
settings are compared per field; convoy replacements keep the object and quantity in
one dependency, while a quantity change to the same object stays independent. Flags
include the map and repeated-hash occurrence. Support comparisons use hashes retained
from typed support intents rather than acquiring a dependency on the game catalog.

The dirty predicate compares real payload/header state or raw bytes. A missing or failed
semantic comparison cannot make changed bytes appear clean. An unexplained change is
shown as `document.content`, explicitly scoped to the whole file. This fallback does
not constitute complete semantic interpretation of unknown formats or arbitrary edits.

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

`encode_working` returns the original accepted bytes when payload/header content has
not changed, including when edits return a value to baseline. A change in compression
settings alone therefore does not create an edit. `accept_saved` updates raw bytes,
hash/length, parsed baseline and baseline record identities together. The desktop save
adapter advances the session revision after this handoff, invalidating older previews.

The desktop adapter returns `SaveOutcome::NoChange` without creating a new version,
reconciling byte-equivalent record identities and advancing the session revision if needed.
It rejects unsettled entries in `DraftTable` and never clears that table on completion.
The field-input settlement protocol and actual joint freeze are not implemented by
this guard; many current controls still keep their input locally. `try_freeze` still
constructs a token without enforcing the full input/admission contract.

## Verification scope

`tests/common/mod.rs` builds a deterministic legal container with two same-PID units,
economy, settings and two flag maps including repeated hashes. `edit_state_tests.rs`
uses that fixture unconditionally.
`edit_identity_regressions.rs` covers duplicate-PID differences, append identity,
partial stat discard, retired IDs, failure preservation, deleted-record restoration,
structural edit preservation, stale previews and acceptance of a saved clone.
It also covers external pointers to surviving records, equivalent-record normalization
after edits or scoped discard, original-map flag widening, restoring narrow encoding,
removing only a newly added flag, and rejecting cross-session/generation previews.
`workspace_fields_tests.rs` covers typed field target resolution, reading snapshots,
validated candidate preparation, range limits, value conflicts, duplicate field rejection,
stale revisions and identity boundaries.

These are application/codec tests. They do not verify the current controls, focus,
IME, complete draft settlement, source transaction failure handling or native UI.
