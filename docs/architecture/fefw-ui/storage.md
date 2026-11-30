# Workspace Storage

Workspace storage captures managed folders and persists their history, save/restore transactions
and exports. This document owns capture, persistent history layout and disk outcome/recovery
conditions. Application Layer owns live-session acceptance; single-file persistence stays in core.

## Workspace reader

The workspace reader recursively enumerates save directories and captures file baselines:

- **Coverage and exclusion.** `managed-files-v2` excludes exact root `Global` and any entry
  whose final component ends in `.bak` under ASCII case-insensitive comparison. It records
  metadata only for excluded entries and skips their subtrees. A `subdir/Global` outside an
  excluded subtree remains eligible for capture.
- **Stability verification.** Enumerations `E0`, `E1`, and `E2` are compared by path and byte
  length. Reads `R1` and `R2` are compared by SHA-256 and length. The reader retries detected
  differences within its retry limit. `R1` retains bytes and classifies the container; `R2`
  streams only the hash and byte count through the same chunk reader, without retaining another
  file buffer or decoding the container again. A zero configured chunk size uses one byte so
  capture cannot silently treat a nonempty file as empty.
- **Deterministic manifest.** The reader hashes the captured managed files' manifest entries
  in `PathKey` order.

## History

The history layer keeps a plain version catalog and a content-addressed object store:

- **Version catalog.** The `redb` database at `<history_dir>/history.redb` uses
  `meta` for the schema marker and next display number, and `versions` for JSON `VersionRecord`
  values keyed by version ID. A publication commits the version record and next display number
  together. Each record contains its file entries (`path_key`, `display_path`, `content_sha256`,
  `byte_len`). A missing schema marker initializes missing metadata in place; a different stored
  marker triggers a rebuild that attempts to remove `history.redb`. Opening also attempts to
  remove the legacy `catalog.redb`.
- **Content-addressed object store.** Objects live at
  `objects/sha256/xx/xxxx...`. New bytes are hashed with `hash::content_sha256`, staged and
  file-synced before rename. Reads verify SHA-256; reusing an object checks its length.
- **Collection.** Version deletion removes records and then collects every object
  that no remaining version references. Deletion is permanent; there is no trash state.

## Save, restore and recovery

The transaction applies a sorted `SavePlan` of `Replace`, `Create`, `Remove` and `Preserve` actions.
It checks the workspace identity and refuses a new transaction while a pending marker exists.
The transaction is a sequence of per-file writes with recovery, not an atomic folder swap:

1. Validate payload hashes/lengths and plan membership. Check on-disk pre-image hashes for
   Replace/Remove/Preserve, target absence for Create, and post-images for Replace/Create.
2. Store history objects, then stage and verify every pre-image under `pending/<tx_id>/`.
   Only after these copies succeed, write and file-sync `pending.json`.
3. Recheck targets before Replace/Remove. Replace publishes a same-directory temporary file by
   rename; Create uses a no-clobber hard link. Both verify the disk read-back hash. Replace/Remove
   keep a one-time sibling `.bak`. Directory sync is best-effort on Unix.
4. Recheck preserved files, publish the version with its transaction ID, then attempt to clear
   the marker and pending copies.

`execute_save_outcome` and `execute_restore_outcome` preserve the result of disk work:

| Outcome | Meaning |
| --- | --- |
| `NotWritten` | No workspace file changed; objects or staging material may already exist. |
| `Committed` | Writes and version publication completed. Cleanup failure is logged and does not turn this into a failed save. |
| `RolledBack` | Apply/publication failed and pre-images were restored. Returns the original error; cleanup is best-effort. |
| `RecoveryRequired` | Rollback also failed. Retains recovery material and reports both failures. |

`recover_pending` verifies that a marker belongs to the folder being opened. If its transaction
already has a published version, it only finishes cleanup; otherwise it rolls back and clears
the marker after success. Rollback rejects conflicting external content instead of overwriting
bytes the transaction did not write. The compatibility `execute_save`/`execute_restore` APIs
collapse these outcomes to `Result<VersionRecord>`.

Export verifies the objects listed in the selected version, writes clean save files to a
staging directory and publishes the package by rename.

## Implementation entry points

`crates/fefw-ui/src/application/storage/` owns these services: `workspace_reader/` handles capture,
`history/` owns versions and immutable objects, `persist.rs` coordinates transactions and recovery,
and `export.rs` publishes version packages. Core's `infra::snapshot` remains the single-file helper
boundary. Update these entry points when the source structure changes.
