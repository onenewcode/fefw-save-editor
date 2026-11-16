# Architecture — Infrastructure Layer (`crates/fefw-core/src/infra/`)

The infrastructure layer implements binary serialization and deserialization, checksum computation, the decompressed payload AST, biased pointer relocation, structural splicing, safe persistence (atomic writes, backups, snapshots), and emulator directory sniffing.

It is a pure library module inside `fefw-core` and has no dependencies on GUI, CLI, or filesystem-specific user interfaces.

---

## 1. Binary Container (`container.rs`)

A save slot is a binary container wrapping a single Zstandard compressed frame with dual-layer integrity hashing:

```text
+===================================================================================+
|                              SAVE FILE CONTAINER LAYOUT                            |
+===================================================================================+
| Offset (Hex) | Offset (Dec) | Type   | Description                                |
+--------------+--------------+--------+--------------------------------------------+
| 0x000        | 0            | u32 LE | Magic Constant: 0xCDEFBCDD                 |
| 0x004        | 4            | u32 LE | Header FNV window length (default: 0xE0)   |
| 0x008        | 8            | u32 LE | Header Checksum: FNV-1a32 over 0x1F..0x1F+len |
| 0x00C..0x01E | 12..30       | bytes  | Reserved / System metadata                 |
| 0x01F        | 31           | byte   | Start of Header Checksum Window            |
| 0x024        | 36           | u8     | Load-screen summary signature (0x0F = 15)  |
| 0x026        | 38           | u8     | Cached Difficulty (0=Normal,1=Hard,2=Mad)  |
| 0x027        | 39           | u8     | Cached Play Mode (0=Casual, 1=Classic)     |
| 0x028..0x0FF | 40..255      | bytes  | Load screen metadata (Playtime, Chapter)   |
| 0x100        | 256          | u32 LE | Container Content Size: len(file) - 0x104   |
| 0x104        | 260          | u32 LE | Inner Magic Constant: 0xCDEFBCDD           |
| 0x108        | 264          | u32 LE | Compressed Zstandard Frame Length (Bytes)  |
| 0x10C        | 268          | u32 LE | Payload Integrity Hash: FNV-1 32(decomp)   |
| 0x110        | 272          | u32 LE | Compression Algorithm ID: 3 (Zstandard)    |
| 0x114..0x123 | 276..291     | bytes  | Reserved Header Padding (16 zero bytes)    |
| 0x124        | 292          | bytes  | Zstandard Frame Magic: \x28\xB5\x2F\xFD    |
|              |              |        | Raw Zstd Frame continues to EOF            |
+===================================================================================+
```

### Decompression & Compression

- **Decompression**: The compressed stream begins at offset `0x124`. `SaveContainer` locates the frame by scanning for the Zstandard magic (`0xFD2FB528` / `\x28\xB5\x2F\xFD`) rather than assuming a fixed offset. The frame is decompressed into a heap-allocated buffer (typically 1.2 MB to 3.8 MB).
- **Compression**: Configurable by use case:
  - Level 19 (`level = 19`): Default for committed saves, matching official Switch NAND writes.
  - Level 3 (`level = 3`): Used for instant in-memory draft saves during interactive UI editing.
- **Serialization (`to_bytes`)**: Serialization executes the following sequence:
  1. Scans for embedded sub-saves in reverse offset order and recomputes their FNV-1 32 checksums (`fix_embedded_hashes`).
  2. Compresses the decompressed payload buffer via Zstandard.
  3. Recomputes the decompressed payload checksum (FNV-1 32).
  4. Rewrites the container size, inner magic, compressed length, payload checksum, and algorithm ID in the secondary container header (`0x100..0x124`).
  5. Recomputes the header checksum (FNV-1a 32) over the dynamic window starting at `0x01F` with length read from `0x004`.
  6. Emits the unified binary container slice.

---

## 2. Checksum Computation (`hash.rs`)

The save format uses three distinct FNV hashing variants across different structures:

| Target Field | Offset | Algorithm | Basis | Prime | Formulation |
| :--- | :--- | :--- | :--- | :--- | :--- |
| Header Checksum | `0x008` | **FNV-1a 32** | `0x811C9DC5` | `0x01000193` | $h = ((h \oplus b) \times P) \pmod{2^{32}}$ |
| Payload Checksum | `0x10C` | **FNV-1 32** | `0x811C9DC5` | `0x01000193` | $h = ((h \times P) \pmod{2^{32}}) \oplus b$ |
| Block Table Name Hash | Block Table | **FNV-1 32** | `0x811C9DC5` | `0x01000193` | $h = ((h \times P) \pmod{2^{32}}) \oplus b$ |
| Embedded Save Checksum | Inner Save | **FNV-1 32** | `0x811C9DC5` | `0x01000193` | $h = ((h \times P) \pmod{2^{32}}) \oplus b$ |
| Entity IDs (PID / JID / IID / SID / Flags) | Domain Entities | **FNV-1 64 (low 32)** | `0xCBF29CE484222325` | `0x100000001B3` | $h = ((h \times P) \oplus b)$; $(h \ \& \ \text{0xFFFF\_FFFF})$ |

`hash.rs` provides `fnv1a_32`, `fnv1_32`, `fnv1_64`, and `id_hash`.

---

## 3. Biased 24-Bit Pointers (`pointer.rs`)

In the decompressed payload, all internal pointers are encoded in little-endian 32-bit words with a fixed **+32 byte bias** and bitfield packing:

```text
 31                    24 23                                          0
+------------------------+---------------------------------------------+
|    Count / Metadata    |             Target Byte Offset + 32         |
|  (Struct members, etc) |                  (24 bits)                  |
+------------------------+---------------------------------------------+
```

- **Decoding**: `target = (word & 0x00FF_FFFF).saturating_sub(32)`
- **Encoding**: `word = ((count as u32) << 24) | ((target + 32) & 0x00FF_FFFF)`

All pointer targets must satisfy the 24-bit range bound (`target + 32 <= 0x00FF_FFFF`).

---

## 4. Payload AST (`ast.rs`)

Offset `0x000` of the decompressed payload points to the **Block Table**:
- `version = u32(0) >> 24`
- `block_table_offset = decode_ptr(u32(0))`

The Block Table resides at the end of the payload and contains 8-byte tuples: `(name_hash, block_start_ptr)`. Each block's first word points to the block's end offset.

`SaveTree` walks this graph into structured node and pointer reference tables:
- `Node`: byte bounds (`start`, `end`), `is_struct`, optional `parent` index, and `is_leaf` flag.
- `Ref`: pointer location (`at`), resolved target byte offset (`target`), `is_end` flag, and owning `owner` node index.

### Classification Rules

- **Struct Nodes**: Leading word has member count $1 \le cnt < 64$ (`v >> 24`). The body contains child node pointers.
- **Leaf Nodes**: Subtrees whose internal structures are domain-specific and treated as atomic units by the AST parser:
  - `Header`, `SubquestData`
  - `SaveUnit` records (`UnitPool`)
  - `Convoy` array (`Transporter`)
  - `FlagMap` buckets (`GameUserData`)
  - Embedded sub-save frames (Chapter snapshots)

Alignment check requires `at & 3 == 0` for all pointer references.

---

## 5. Splice & Relocation Engine (`splice.rs`)

When modifying variable-length structures (e.g., adding an item, equipping a skill, or promoting a narrow flag to wide), the record length changes by `delta`. `splice` performs an atomic, 4-byte-aligned resize under four mathematical invariant checks:

```mermaid
sequenceDiagram
    participant Cmd as Application command
    participant Sp as splice
    participant Tree as SaveTree
    participant C as SaveContainer
    Cmd->>Sp: splice(owner, at, length, insert)
    Sp->>Sp: Invariant 1: delta % 4 == 0
    Sp->>Sp: Invariant 2: at >= owner.start + 4 && stop <= owner.limit
    Sp->>Sp: Invariant 3: range does not bisect child nodes
    Sp->>Tree: shift downstream bytes; relocate affected pointer targets
    Sp->>Tree: propagate delta to ancestor nodes and block table
    Sp->>Tree: Invariant 4: re-parse & assert structural equivalence
    Cmd->>C: to_bytes -> heal embedded hashes, recompress, re-checksum
```

### Relocation Rules

1. Pointers located within the replaced range `[at, at + length)` are discarded.
2. Pointers located at or after `at + length` shift their location by `delta`: `pos = pos + delta`.
3. Pointer targets greater than the splice range shift by `delta`: `target = target + delta`.
4. End pointers for the modified owner node and its ancestors expand by `delta`.
5. `copy_object`: Clones an AST subtree, appends it to payload storage, and relocates all internal biased pointers relative to the new base offset.

---

## 6. Persistence & Safety (`container.rs`, `snapshot.rs`)

Persistence uses temporary files, rename, one-time backups, and snapshot APIs:

- **Atomic swap (`save_atomic`)**: Saves are written to a unique sibling temporary file
  `<path>.<pid>.<sequence>.tmp` reserved with `create_new`, flushed, then renamed over the
  target path. The helpers remove the temporary file when writing or renaming reports an
  error. They do not call `File::sync_all` or sync the containing directory, so the
  implementation does not establish power-loss durability. Rename atomicity also follows
  the target platform and filesystem.
- **Virgin backup (`.bak`)**: Before writing an existing target, `backup_once` copies it
  only when the resolved backup path does not already exist. `FEFW_BACKUP_DIR` selects an
  external directory when it can be created; otherwise the target's parent is used. The
  GUI sets this environment variable to its app backup directory at startup. Adjacent
  backups append `.bak` to the full target path; external backups use only
  `<slot_file_name>.bak`. Different save folders with equal slot filenames therefore
  share that external backup key, and an existing backup prevents another from being
  created for the same key.
- **Milestone snapshots (`snapshots/` or `_snapshots/`)**: The snapshot API creates
  timestamped slot copies and companion JSON metadata under an external `snapshots/`
  directory or an adjacent `_snapshots/` directory. Snapshot listing filters by slot
  filename; a shared external directory does not isolate equal filenames from different
  save folders. Unreadable or invalid metadata entries are skipped while valid snapshots
  remain available. These are file-level APIs, not a directory-wide version history UI.
- **Shared persistence helpers**: `save_atomic` and snapshot restoration share the exact same unique temporary file + rename and one-time `.bak` helpers in `snapshot.rs`.
- **Embedded sub-save healing**: Deepest-first recursive scan detects embedded chapter-start saves (magic `0xCDEFBCDD`, type marker `1`) and recalculates FNV-1 32 checksums over `payload[at + 32 .. at + 32 + size]` on every serialization.

---

## 7. Emulator Save Discovery (`sniffer.rs`)

The sniffer scans standard filesystem paths across Linux, macOS, and Windows to locate Fortune's Weave save slots (Title ID `04007EF01F8AE000`):

- **Supported Emulators**: Eden, Ryujinx, and Yuzu.
- **Discovery Flow**:
  1. `candidate_save_roots`: Resolves platform-specific emulator base directories (`~/.local/share`, `~/Library/Application Support`, `%APPDATA%`).
  2. `find_save_directories`: Scans Title ID paths and records directories containing
     files accepted by the slot-name filter.
  3. `scan_save_slots`: Examines direct child files and matches names case-insensitively:
     `Auto`, `Chapter_*`, `Route_*`, and names beginning with `Save`. It excludes dotfiles
     and names ending in `.bak` or `.tmp`, so `Global` and backup files are absent from
     this list. It records modification times and adjacent-backup presence, then sorts
     Auto first and the remaining entries newest first. The scanner does not read or
     validate container headers; format errors are detected when a caller loads a file.

---

## 8. Dynamic Workspace Reader (`workspace_reader/`)

The workspace reader recursively enumerates save directories and captures file baselines:
- **Coverage & Exclusion**: Strictly excludes exact root `Global` before any content operation, logging metadata without reading file bytes. Subdirectory `subdir/Global` and similar names remain managed.
- **Stability Verification**: Executes multi-round verification (`E0` enumeration, `R1` read staging, `E1` intermediate re-enumeration, `R2` content hash re-verification, `E2` final re-enumeration) to ensure external processes are not concurrently writing to the folder.
- **Deterministic Manifest**: Generates canonical manifest hashes over all captured managed files, sorted by `PathKey`.

---

## 9. History Storage & SQLite Catalog (`history/`)

The history infrastructure provides bulk snapshot versioning, content-addressed immutable storage, and a relational catalog:
- **SQLite Catalog (`catalog.rs`)**: WAL-mode SQLite database tracking `workspace`, `version_records`, `manifests`, `manifest_entries`, `version_state`, `version_dependencies`, `version_annotations`, and `task_pins`. Version rows, manifest references, the current pointer, and a committed-operation receipt are published in one SQLite transaction. Version comparison rejects different workspaces; this is not a claim that every catalog operation already enforces all workspace and lifecycle invariants.
- **Content-addressed Object Store (`objects.rs`)**: Storage organized by `objects/sha256/xx/xxxx...`. New bytes are hashed, staged and file-synced before rename. Reads verify SHA-256. Reusing an existing object currently checks its length; object directory synchronization and existing-object hash verification on reuse remain outside this implementation.
- **Publication and collection coordination (`mod.rs`, `catalog.rs`)**: Each repository acquires the operating-system lock on `.history-write.lock` across object publication/reuse and the SQLite version commit, and across physical GC. Publishing a new manifest cancels queued collection of its objects in the same transaction. Before each physical rename/delete, GC starts an immediate SQLite write transaction and rechecks the exact queue token, every live manifest reference, and object-, manifest-, or version-level task pins. The transaction remains open across these bounded filesystem operations and completion registration, so a cooperating catalog writer cannot add a reference between the check and deletion. Pinned candidates remain queued for a later attempt; GC tokens must have the canonical generated UUID form. This lease coordinates the same history repository, not writers using different history roots for one game directory.
- **Version Lifecycle & Recycle Bin (`version.rs`, `catalog.rs`)**: Versions transition through `Active -> Trash -> Purged`. Purging is protected against dangling references: a version that serves as a `RestoreSource` for another Active or Trash version cannot be purged.
- **Annotations & CAS Revision Control (`annotation.rs`, `catalog.rs`)**: Version notes enforce a 1,000 Unicode scalar limit. The catalog obtains an immediate SQLite write transaction before reading the version, operation receipt or expected revision. Notes, annotation events, operation receipts and the catalog revision commit together; failures roll all of them back. Receipts bind workspace, version, expected revision and exact text. An identical retry returns its original result without overwriting a newer note; reusing the operation ID for a different request fails. Separate connections therefore cannot both accept the same old note revision.

---

## 10. Save Transactions, Crash Recovery & Managed Export (`transactions/`)

The transaction coordinator provides phased save/restore execution, journal-based recovery entry points, and self-contained exports:

Source files are replaced individually; the folder is not one atomic filesystem update. Some detected conflicts call reverse compensation, while other I/O failures return with a journal for later recovery. A failed call does not prove that every source file was restored or that no metadata commit occurred.
- **Immutable SavePlan (`plan.rs`)**: Computes deterministic cryptographic `plan_hash` covering transaction ID, workspace identity, expected version, coverage policy, composite freeze token, and sorted file actions (`Replace`, `Create`, `Remove`, `Preserve`, `Exclude`).
- **Transaction Journal (`journal.rs`)**: Append-only log located at `<history_dir>/journal/<tx_id>/`. Emits hash-chained phase and action events. Before a source temporary is created it records `TemporaryFileIntent`; after exclusive creation, content verification and file synchronization it records `TemporaryFileReady` with the fixed plan hash, action index, exact lossless path, parent-directory identities, file identity, change timestamps, length and SHA-256. This ownership event is synced before rename. Proofs missing the required timestamp observation fail closed. The journal reader handles a truncated tail while rejecting corrupted intermediate records.
- **Phased Execution & Protection Rules (`coordinator.rs`)**:
  - Enforces strict invariants: root `Global` is strictly `Exclude` and cannot be modified or deleted; `.bak` files and `_snapshots/` are protected against replacement or deletion.
  - Pre-image and post-image SHA-256 verification with same-directory temporary writes (`.<name>.tx-<tx_id>-<idx>.tmp`), exclusive `create_new`, file `sync_all`, rename and calls to the existing directory-sync helper. A collision fails the fixed plan and preserves the existing file.
  - Full-set verification in `FilesVerified` confirms that the re-scanned managed files match the planned active actions and payload files exactly, aborting and compensating if any file is unaccounted for or unexpectedly added. Published history versions receive the verified managed file set.
- **Reverse compensation and temporary cleanup (`compensation.rs`)**: Compensation checks known pre/post content and reverts actions in reverse order. It validates each managed parent and terminal file against symbolic links before reading, hashes an opened regular-file handle with before/after timestamp checks, and rechecks directory identities and target content before mutation. A missing Replace target or third-party content is a conflict. Restoring a missing Remove target uses exclusive staging and a non-overwriting hard-link publication. Unresolved compensation temporaries are detected by their exact plan-derived paths and retain the journal for inspection; they do not yet have an automated ownership-based recovery protocol.
- **Cleanup observations (`compensation.rs`)**: Cleanup does not enumerate or recursively search the source tree. It consumes exact plan-bound records and checks parent identity, file identity, change timestamps and content before removing a matching regular file. The lexical root `Global` subtree is rejected before resolution; static parent/terminal symbolic links are rejected. Similar user filenames are untouched. Replaced instances, changed content/metadata, changed parents and missing proof return an error and retain evidence. Unix device/inode pairs and Windows handle volume/file indices identify files; creation/modification timestamps and Unix ctime further detect identity reuse. This observation is bounded by filesystem timestamp resolution and is not permanent file identity. Repeated path checks still have a TOCTOU boundary: the full handle-relative adapter and source-directory writer lease remain unimplemented. The existing directory-sync helper also ignores some platform errors, so these changes do not establish the complete crash/power-loss protocol.
- **Dual-Authority Crash Recovery (`recovery.rs`)**: Resolves interrupted transactions by consulting SQLite `committed_operations` against journal plans:
  - If committed with matching `plan_hash`: preserves the committed version, cleans only proven temporary instances, and returns the completed version.
  - If not committed: executes reverse compensation followed by the same ownership-checked cleanup. An unproven temporary is retained with its journal rather than guessed to belong to the transaction.
  - If conflicting `plan_hash`: flags a protocol error and preserves evidence for inspection.
- **Managed Export Packaging (`export.rs`)**: Atomically exports versions into `<dest>/<display_name>-<item_id>/` with inner `files/` directory, `manifest.json`, `coverage.json` (explicitly stating "未包含根目录 Global"), and `export.json`.

`tests/history_integrity_regressions.rs` covers queued-object reuse, object/manifest/version pins, and concurrent publication/GC through separate repository handles. `tests/history_annotation_concurrency.rs` covers concurrent CAS, receipt binding and retries, NoChange, cross-workspace rejection and complete rollback on a forced transaction failure. `tests/transaction_cleanup_regressions.rs` covers excluded `Global` directories and links, similar user filenames, exact-name collisions, instance/content/timestamp changes, parent/terminal links during recovery, external deletion, and journals retained for unproven forward or compensation temporaries. These are isolated synthetic filesystem tests, not proof of the full transaction fault matrix or native behavior on all three platforms.

---

## 11. Source Files

| File (`crates/fefw-core/src/infra/`) | Responsibility |
| :--- | :--- |
| `container.rs` | `SaveContainer`, checksum verification, Zstandard codecs, `fix_embedded_hashes`, `save_atomic` |
| `ast.rs` | `SaveTree`, `Block`, `BlockTable`, `Node`, `Ref`, payload AST parser |
| `pointer.rs` | `decode_ptr` / `encode_ptr` (24-bit biased pointer arithmetic) |
| `splice.rs` | `splice` atomic resize engine, `copy_object` AST cloning |
| `hash.rs` | `fnv1_32`, `fnv1a_32`, `fnv1_64`, `id_hash` implementations |
| `endian.rs` | Little-endian read and write helpers (`read_u16_le`, `read_u32_le`, etc.) |
| `snapshot.rs` | `_snapshots/` milestone manager and shared atomic filesystem helpers |
| `sniffer.rs` | Cross-platform emulator save discovery (Eden, Ryujinx, Yuzu) |
| `workspace_reader/mod.rs` | Workspace reader entry point and re-exports |
| `workspace_reader/entry.rs` | Registered entry models and `FileCapability` classification |
| `workspace_reader/capture.rs` | `CapturedFile`, `CapturedWorkspace`, deterministic manifest hash, and `BaselineToken` |
| `workspace_reader/reader.rs` | Recursive enumeration, root `Global` exclusion, and multi-round verification |
| `history/mod.rs` | `HistoryRepository`, catalog/object-store composition, and repository writer lease |
| `history/schema.rs` | SQLite schema DDL and table definitions |
| `history/objects.rs` | Content-addressed SHA-256 immutable object store |
| `history/version.rs` | Version records, diff models, and lifecycle states |
| `history/annotation.rs` | Annotation validation (1,000 Unicode scalars) and CAS revisions |
| `history/catalog.rs` | SQLite catalog operations, publication/GC queue cancellation, transactional reference/pin rechecks, and serialized annotation CAS/receipts |
| `transactions/mod.rs` | Transactions module facade and re-exports |
| `transactions/plan.rs` | `SavePlan`, `PlanAction`, `PlanActionKind`, and deterministic `plan_hash` |
| `transactions/journal.rs` | Append-only journal, temporary ownership evidence, hash-chained events and tail recovery |
| `transactions/coordinator.rs` | Multi-phase `Save` and `Restore` coordinator |
| `transactions/compensation.rs` | Reverse compensation, exact plan-bound temporary observations, no-follow path checks, instance/timestamp/content validation and conservative cleanup |
| `transactions/recovery.rs` | Dual-authority crash recovery resolver |
| `transactions/export.rs` | Self-contained atomic export packaging |
| `mod.rs` | Infrastructure module definitions and exports |
