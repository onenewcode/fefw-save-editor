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

`hash.rs` provides `fnv1a_32`, `fnv1_32`, `fnv1_64`, and `id_hash` for the save format, plus
`content_sha256`, the SHA-256 used by history objects and workspace capture. SHA-256 never
appears in save-format fields.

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
- **Unified versioned snapshots (`history.redb`)**: Historical milestone snapshots and
  rollback checkpoints live under the database-backed `HistoryRepository`
  (`history.redb` + `ObjectStore`). Dispersed `.snap` binaries and loose `.meta.json`
  sidecar files in the user save directory are eliminated.
- **Shared persistence helpers**: `save_atomic` and rollback restoration share the exact same unique temporary file + rename and one-time `.bak` helpers in `snapshot.rs`.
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

## 9. History Storage (`history/`)

The history layer keeps a plain version catalog and a content-addressed object store:

- **Version catalog (`mod.rs`)**: A pure-Rust `redb` database at `<history_dir>/history.redb` with two tables: `meta` (schema marker and next display number) and `versions` (version id -> `VersionRecord` JSON). Each record embeds its file entries (`path_key`, `display_path`, `content_sha256`, `byte_len`), so comparison needs no separate manifest table. Opening a database whose schema marker is missing or different deletes it and rebuilds an empty catalog; the previous engine's `catalog.redb` is never read and is removed.
- **Content-addressed object store (`objects.rs`)**: Storage organized by `objects/sha256/xx/xxxx...`. New bytes are hashed with `hash::content_sha256`, staged and file-synced before rename. Reads verify SHA-256. Reusing an object checks its length.
- **Collection (`mod.rs`)**: `delete_versions` removes records and then collects every object that no remaining version references. Deletion is permanent; there is no trash state.

---

## 10. Save Persistence, Recovery & Clean Export (`persist.rs`, `export.rs`)

Saves replace managed files individually; the folder is not one atomic filesystem update.

- **Plan and validation (`persist.rs`)**: `SavePlan` carries the workspace identity and a path-sorted list of `Replace`, `Create`, `Remove`, and `Preserve` actions. Before writing, every action verifies the current on-disk bytes against its expected hash (pre-image for replace/remove, content for preserve), and `Create` targets must not exist.
- **Marker transaction (`persist.rs`)**: Before touching the workspace, `pending.json` is written under the history directory naming each target's temporary path and pre-image copy. Files are written to same-directory temporaries, fsynced, renamed, and read back. The first rewrite of a managed file keeps one sibling `.bak` (never overwriting an existing backup). The version is published, then the marker and its pending copies are removed.
- **Crash recovery (`persist.rs`)**: Opening a workspace checks for `pending.json`; if present, the pre-image copies are restored, temporary files removed, and the marker cleared. An interrupted save therefore rolls back instead of leaving a torn folder.
- **Clean native export (`export.rs`)**: Atomically exports a version into the destination folder with clean native save files only; no metadata files are written.

---

## 11. Source Files

| File (`crates/fefw-core/src/infra/`) | Responsibility |
| :--- | :--- |
| `container.rs` | `SaveContainer`, checksum verification, Zstandard codecs, `fix_embedded_hashes`, `save_atomic` |
| `ast.rs` | `SaveTree`, `Block`, `BlockTable`, `Node`, `Ref`, payload AST parser |
| `pointer.rs` | `decode_ptr` / `encode_ptr` (24-bit biased pointer arithmetic) |
| `splice.rs` | `splice` atomic resize engine, `copy_object` AST cloning |
| `hash.rs` | `fnv1_32`, `fnv1a_32`, `fnv1_64`, `id_hash`, and `content_sha256` implementations |
| `id.rs` | Process-unique 64-bit identifier generation |
| `endian.rs` | Little-endian read and write helpers (`read_u16_le`, `read_u32_le`, etc.) |
| `snapshot.rs` | Shared atomic filesystem and safe persistence helpers |
| `sniffer.rs` | Cross-platform emulator save discovery (Eden, Ryujinx, Yuzu) |
| `workspace_reader/mod.rs` | Workspace reader entry point and re-exports |
| `workspace_reader/entry.rs` | Registered entry models and `FileCapability` classification |
| `workspace_reader/capture.rs` | `CapturedFile`, `CapturedWorkspace`, and the deterministic manifest hash |
| `workspace_reader/reader.rs` | Recursive enumeration, root `Global` exclusion, and multi-round verification |
| `history/mod.rs` | `HistoryRepository`: two-table redb catalog (`meta`, `versions`), publication, comparison, deletion, and object collection |
| `history/objects.rs` | Content-addressed SHA-256 immutable object store |
| `history/version.rs` | `VersionRecord`, embedded file entries, and diff models |
| `persist.rs` | `SavePlan`, plan validation, marker-based atomic writes, sibling backups, and crash recovery |
| `export.rs` | Clean native save export |
| `mod.rs` | Infrastructure module definitions and exports |
