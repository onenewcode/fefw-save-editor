# Architecture — Workspace Storage (`crates/fefw-ui/src/application/storage/`)

These services describe the managed save folder and its committed history rather than the
save-file format, so they live with the application layer. `fefw-core` keeps only the
format-level infrastructure (`ast`, `container`, `endian`, `hash`, `id`, `pointer`, `splice`,
and the single-file `snapshot` helpers).

## 1. Dynamic Workspace Reader (`workspace_reader/`)

The workspace reader recursively enumerates save directories and captures file baselines:

- **Coverage and exclusion.** `managed-files-v2` excludes exact root `Global` and any entry
  whose final component ends in `.bak` under ASCII case-insensitive comparison. It records
  metadata only for excluded entries and skips their subtrees. A `subdir/Global` outside an
  excluded subtree remains eligible for capture.
- **Stability verification.** Enumerations `E0`, `E1`, and `E2` are compared by path and byte
  length. Reads `R1` and `R2` are compared by SHA-256 and length. The reader retries detected
  differences within its retry limit.
- **Deterministic manifest.** The reader hashes the captured managed files' manifest entries
  in `PathKey` order.

## 2. History Storage (`history/`)

The history layer keeps a plain version catalog and a content-addressed object store:

- **Version catalog (`mod.rs`).** The `redb` database at `<history_dir>/history.redb` uses
  `meta` for the schema marker and next display number, and `versions` for JSON `VersionRecord`
  values keyed by version ID. A publication commits the version record and next display number
  together. Each record contains its file entries (`path_key`, `display_path`, `content_sha256`,
  `byte_len`). A missing schema marker initializes missing metadata in place; a different stored
  marker triggers a rebuild that attempts to remove `history.redb`. Opening also attempts to
  remove the legacy `catalog.redb`.
- **Content-addressed object store (`objects.rs`).** Objects live at
  `objects/sha256/xx/xxxx...`. New bytes are hashed with `hash::content_sha256`, staged and
  file-synced before rename. Reads verify SHA-256; reusing an object checks its length.
- **Collection (`mod.rs`).** `delete_versions` removes records and then collects every object
  that no remaining version references. Deletion is permanent; there is no trash state.

## 3. Save Persistence, Recovery & Clean Export (`persist.rs`, `export.rs`)

Saves apply managed-file actions individually, with a marker for recovery.

- **Plan and validation (`persist.rs`).** `SavePlan::new` carries the workspace identity and
  sorts `Replace`, `Create`, `Remove`, and `Preserve` actions by path. Preflight compares
  on-disk hashes for `Replace`, `Remove`, and `Preserve` and checks target absence for `Create`.
  `Replace` and `Create` also compare the declared post-image hash to the matching payload entry.
- **Marker and file writes (`persist.rs`).** The executor stores history objects, writes and
  file-syncs `pending.json` before applying workspace actions, and copies each pre-image to
  `pending/<tx_id>/<index>.bak` before changing the target. `Replace` renames a same-directory
  temporary file over the target and compares the disk read-back hash; `Create` publishes with a
  no-clobber hard link. Directory sync is best-effort on Unix. On success the executor publishes
  the version, then removes the marker and pending copies.
- **Failure and recovery (`persist.rs`).** Apply or publication errors trigger best-effort
  rollback and cleanup, then return the original error. `recover_pending` reads `pending.json`:
  a transaction whose version is already published is treated as committed (only cleanup is
  finished); any other marker is rolled back from the pre-images and then cleared.
- **Clean export (`export.rs`).** The exporter reads and verifies the objects listed by the
  selected version, writes those files to a staging directory, and publishes it with a rename.

## Source files (`crates/fefw-ui/src/application/storage/`)

| File | Responsibility |
| :--- | :--- |
| `mod.rs` | Storage module definitions |
| `workspace_reader/mod.rs` | Workspace reader entry point and re-exports |
| `workspace_reader/entry.rs` | Registered entry models and `FileCapability` classification |
| `workspace_reader/capture.rs` | `CapturedFile`, `CapturedWorkspace`, and the deterministic manifest hash |
| `workspace_reader/reader.rs` | Recursive enumeration, root `Global` and `.bak` exclusions, and multi-round verification |
| `history/mod.rs` | `HistoryRepository`: two-table redb catalog (`meta`, `versions`), publication, comparison, deletion, and object collection |
| `history/objects.rs` | Content-addressed SHA-256 immutable object store |
| `history/version.rs` | `VersionRecord`, embedded file entries, and diff models |
| `persist.rs` | `SavePlan`, preflight, per-file replacement, sibling backups, and marker rollback |
| `export.rs` | Staged export of the files recorded in a version |

The single-file atomic write, copy, and one-time backup helpers stay in
`fefw-core::infra::snapshot` because `SaveFile::save_atomic` uses them.
