# Editor Command Contracts

This document records the implemented application boundary for workspace edit
intents.

## Document binding

`DocumentBinding` captures the workspace ID, session ID, folder generation,
file ID, document generation, and document revision observed when a typed
`EditIntent` is resolved. Its fields are private and it does not implement
serde serialization, so callers can inspect a captured binding but cannot
forge one from external data. `EditIntent::bind` is the public constructor for
`BoundEditIntent`; the bound intent exposes read-only accessors and cannot be
changed after resolution. Binding capture does not mutate the session. The
binding does not include the global session revision: an edit for one file
remains valid when an unrelated file changes.

## Guarded application

`WorkspaceSession::apply_bound_intent` validates the binding before invoking
the existing candidate-based application path. It rejects changed
workspace, session, folder, document generation, or document revision, and it
rejects an intent whose file ID differs from its binding or whose document is
missing. The session performs these checks in one validation step before
candidate execution. These failures are reported as
`BoundEditError::Binding { binding, reason }`: the error retains the complete
captured `DocumentBinding`, while `reason` retains typed expected/actual
details. `BoundEditError::binding()` exposes the captured target for callers
that inspect the error generically. Rejection does not mutate the target
document or advance either its document revision or the session revision.

`EditIntent::apply` is crate-private and `EditIntent::execute_candidate` is
visible only within the workspace module. External callers therefore cannot
apply `BoundEditIntent::intent()` to a document or execute a candidate
directly. Compile-fail doctests guard both boundaries.

## Compatibility entry points

`WorkspaceSession::try_apply_intent` is the typed synchronous wrapper. It
captures a binding immediately and applies it without yielding `&mut self`
between capture and validation. In the current implementation it can return
`BoundEditError::Resolve` when no current document binding can be captured or
`BoundEditError::Edit` for domain and codec failures. It cannot currently
return `BoundEditError::Binding`; that variant is produced by
`apply_bound_intent` when an older retained binding is submitted. The complete
`BoundEditError` surface remains in the return type so callers can handle
synchronous wrappers and retained bindings uniformly.

`WorkspaceSession::apply_intent` is the legacy compatibility entry point. It
preserves the existing success, no-op, and domain-error semantics, but converts
typed binding failures into `SaveError::Corrupted`. Because it receives only an
`EditIntent`, neither synchronous wrapper can infer whether a delayed callback
created that value under an earlier session. Deferred or worker-produced edits
must retain a binding captured when they were resolved and call
`apply_bound_intent`.

## Adapter migration debt

The following public mutable state is still exposed because current UI/CLI
adapters use it. It can rewrite the identities and revisions checked by the
binding guard, so it is migration debt rather than evidence that C01 is fully
closed. This slice does not narrow these fields or methods.

- `WorkspaceSession` writable fields: `workspace_id`, `session_id`,
  `folder_generation`, `root_path`, `coverage`, `documents`,
  `session_revision`, and `baseline_manifest_hash`.
- `WorkspaceSession::get_document_mut` returns mutable document state.
- `DocumentBuffer` writable fields: `entry`, `baseline_bytes`, `working_bytes`,
  `parsed_baseline`, `parsed_working`, `record_index`,
  `baseline_record_index`, `known_support_hashes`, and `revision`.
- `DocumentBuffer::entry` exposes the mutable `DocumentEntry` fields, including
  `file_id`, `path_key`, `display_path`, `capability`, `byte_len`,
  `content_sha256`, and `document_generation`.
- `DocumentBuffer::working_save_mut`, `reconcile_unchanged_records`, and
  `accept_saved` mutate working, baseline, identity, or revision state.
- `RecordIndex::allocate_id`, `on_unit_added`, `on_unit_removed`, and
  `init_from_save` mutate record identity state.

Adapters must not use these entries to simulate an older binding or to publish
edits. Deferred and worker-produced edits must retain and submit a
`BoundEditIntent`. Narrowing the adapter access and registering a single
readonly/owner boundary is still outstanding; until that migration lands, the
mutation guard protects only callers that do not rewrite its prerequisite state.

The retained mutable entries do not restore an unbound intent execution path
because document application and candidate execution are no longer publicly
callable.

## Module dependency

`editing.rs` no longer imports `WorkspaceSession`; binding capture and
`EditIntent::bind` live on the session side, so the workspace modules depend in
one direction from session to editing. The `workspace::editing::*` path and the
workspace-root re-exports still coexist until a single public export path is
registered.

The binding guard is an application-layer precondition. It does not grant write capability to an
otherwise read-only document: `submit_intent` still resolves the file's `ActionCapability` and
rejects a `ReadOnly` one before preparing any edit.
