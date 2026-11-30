# Editor Command Contracts

This document owns the application's complete edit binding, admission and candidate-publication
conditions. Application Layer owns document lifetime and workspace jobs; Editor Format Capabilities
owns format decisions; catalog archive compatibility is defined by Game Catalog Data.

## Bound targets

`DocumentBinding` captures workspace ID, session ID, folder generation, file ID, document generation
and document revision when an `EditIntent` is resolved. It excludes the global application revision:
an unrelated file edit does not invalidate the target document's binding.

Bindings have private fields and no serde deserialization. Only the live application constructs a
`BoundEditIntent`; callers can inspect it but cannot replace its captured target or intent. Capturing
a binding does not mutate application state.

## Admission and publication

The application exposes two command forms with different admission checks:

| Entry point | Admission before mutation |
| --- | --- |
| `submit_intent(EditorIntent)` | Validate the captured document binding, target identity, expected value and action shape, then derive the requested `ActionCapability` and require write access before dispatch. |
| `apply_intent(EditIntent)` | Validate applicable catalog policy, capture the current document binding, then use the private bound-candidate path. |
| `apply_bound_intent(BoundEditIntent)` | Validate applicable catalog policy and the retained binding, then use the same private bound-candidate path. |

Binding validation rejects changed workspace, session, folder generation, document generation or
document revision, a missing file, or an intent whose file differs from its binding. The bound
candidate also requires a domain-editable document and successful domain mutation.

The expected-value, action-shape and per-action capability checks in the first row belong to
`submit_intent`; direct EditIntent entry points do not run that typed-target pipeline. Its capability
decision keeps protected, excluded, raw, unknown-format and decoding-failed files read-only and
requires an admitted target/action even for a parsed editable file. Catalog identity and skill-list
conditions below apply where the dispatched edit introduces or changes those values.

Binding errors retain the complete captured target and typed expected/actual reason. A rejected
candidate does not change document content or advance document/application revisions. An equal
result does not advance revisions. Typed submissions perform their target/capability checks before
returning a no-op; direct edits retain their applicable catalog and collection-role validation.

Candidate validation follows the mutation mechanism: structural edits use domain splice/read-back
checks, and prepared numeric batches perform codec read-back. Fixed-width direct domain edits use
their writer checks; candidate publication does not imply a serialization round-trip for every edit.

The public boundary exposes no writable document or unbound commit API. Candidate execution and
commit helpers remain private to the workspace implementation; compile-fail contracts guard direct
application of an intent to a document. Adapter-facing command and binding types are exported through
`application::workspace`, independently of the private module layout.

## Catalog identity and collection rules

The composition root injects owned source-backed item/skill identity sets when a workspace opens
and refreshes them on catalog language changes. The default policy admits no new identities.
Catalog display availability and definition provenance do not themselves grant format capability.

| Operation | Identity requirement |
| --- | --- |
| Add item or skill | Require an admitted catalog identity, including when another copy is already held. |
| Replace with a different identity | Require the incoming identity and all target/role checks. |
| Replace with the same identity | No new catalog definition is required; target and collection shape must still be valid. |
| Remove or edit an existing quantity | No new identity is introduced; retain normal target and capability checks. |
| Convoy batch | Existing unknown identities may move, but their occupied-slot count must not increase. |

Application skill writes additionally enforce:

- Lists 0 and 1 allow replacement of existing entries only, within five equipped positions.
- List 5 allows learned-skill addition and removal. Derived lists 2/3 and all other unknown lists
  remain read-only.
- Removing a learned skill that is still equipped on the target unit is rejected.
- A changed equipped skill requires one unambiguous equipped-list role observed across units in
  the active save. Missing, conflicting and cross-role evidence is rejected.

These application rules do not infer complete game skill categories, stack rules or carry
eligibility. Low-level field codecs remain catalog-independent.

## Implementation entry points

`crates/fefw-ui/src/application/workspace/editing.rs` owns bound edits; `validation.rs` owns typed
target/shape validation; `catalog_identity.rs` owns identity and skill-role policy. The private
workspace modules share these guards. Update these entry points after source moves or splits.
