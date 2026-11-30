# Application Layer

The workspace application in `fefw-ui` owns open sessions, document state, pending changes,
discard, save coordination, restore and version operations. The CLI operates on a single save
and does not consume this layer. Editor Command Contracts owns complete edit admission conditions;
Workspace Storage owns disk transaction and recovery semantics.

## State and read ownership

| Logical component | Responsibility |
| --- | --- |
| Workspace application | Workspace/session identity, documents, generations, revisions and captured manifest state |
| Document buffer | Saved baseline and working content, parsed save access and saved-baseline acceptance |
| Record index | Stable record identities independent of positions, including duplicate Person IDs |
| Pending changes | Semantic differences between baseline and working values |
| Read models | Owned workspace, file, domain and pending-change projections for adapters |
| History facade | Read-side access to committed versions, comparisons, objects and version operations |

Application and document state are private. Adapters inspect identities, revisions, coverage,
metadata, bytes and domain values through narrow read-only accessors. They cannot obtain writable
save, record-index or infrastructure handles. Selected-file projection can borrow the live document
without cloning it into a temporary workspace.

Retired record IDs are not reused. Net-zero content changes reconcile identities, and unchanged
documents retain their original container bytes. Workspace identity and coverage types come from
core; capture, sessions and transactions remain application concerns.

## Pending changes and discard

Pending changes compare saved and working values. When a dirty document cannot be compared
semantically, or semantic comparison finds no differences, it receives a whole-file
`document.content` difference rather than disappearing from review.

Scoped discard reconstructs candidates from baseline values instead of replaying commands. It
supports field, record, file and workspace scopes, validates codec read-back and preserves stable
record identity during replacement or reinsertion. Its preview is invalidated by a changed
open-session identity, application revision or document generation. Presentation additionally
guards the raw drafts included in a confirmation.

## Composition and application services

The composition root injects bridged format topology and source-backed catalog identities.
Feature views use application vocabulary for capabilities, targets and history; they do not
import core infrastructure or perform catalog conversion. Catalog language changes refresh the
installed identity policy. The policy's complete rules live in Editor Command Contracts.

All mutations, including numeric batches, typed commands, discard, save acceptance and restore,
remain on `WorkspaceApplication`. Narrow test-only fault injection does not expose writable
application or document state.

## Save coordination

| Phase | Acceptance and ownership |
| --- | --- |
| Prepare | Verify the caller's workspace binding and freeze the plan, payload and post-save baselines. |
| Execute | An owned snapshot supplies the blocking worker and obtains a typed storage outcome. |
| Finish | Accept committed baselines only while workspace identity, open-session identity, folder generation and application revision still match. Failed rollback surfaces as `RecoveryRequired`. |

These completion checks are wider than a document edit binding because they accept the result of
a workspace operation. A stale completion must not install baselines into a replacement session.
Changed parsed saves serialize at compression level 19; numeric edit/discard candidates use level 3
for codec read-back.

## Open, restore and version jobs

Open receives a folder and an already resolved history root, selects the workspace-ID subdirectory,
recovers pending disk work, captures the folder and establishes history. It does not discover
application directories or read process environment.

Open, save, version delete and export run on blocking workers. The adapter holds the workspace
operation guard through completion installation, including object collection after deletion.
Restore executes synchronously so disk transaction and replacement-session installation share one
guard. It resumes from verified version payloads while retaining the history handle, workspace
and folder identities and existing exclusion evidence. It replaces session/document bindings
without rescanning the folder or reopening history.

A save that requires recovery is recovered by reopening the folder. There is no separate recovery
screen. Storage owns the pending marker protocol and disk-conflict behavior.

## Implementation entry points

`crates/fefw-ui/src/application/workspace/` owns application composition and its private editing,
read-model, changes, save and restore implementations. `application/history.rs` is the history
facade; `application/storage/` owns storage services. Keep these entry points current when code
is moved or split; file-by-file implementation listings are not maintained here.
