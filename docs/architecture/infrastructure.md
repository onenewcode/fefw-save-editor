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

- **Decompression.** `SaveContainer::from_bytes` checks the outer magic, scans for Zstandard
  frame magic (`\x28\xB5\x2F\xFD`) at or after `0x124`, and decompresses the stream from that
  offset. Callers check the header and payload checksums separately with `verify` or the
  individual checksum methods.
- **Compression.** The caller supplies the level. Workspace serialization uses level 19 for
  changed parsed saves. Numeric edit and discard candidates use level 3 for codec read-back.
- **Serialization (`to_bytes`).** The serializer prepares the payload and header in this order.
  1. Visits embedded save magic offsets in descending order and recomputes FNV-1 32 for
     candidates with type marker `1` and an in-bounds body.
  2. Compresses the resulting payload via Zstandard and appends it to the original header prefix.
  3. Updates cached difficulty and mode when the container signature and payload summary are present.
  4. Writes the container size, inner magic, compressed length, payload FNV-1 32, and algorithm ID.
  5. Recomputes the header FNV-1a 32 when the checksum window is valid. The window starts at
     `0x01F` and uses the little-endian length at `0x004`, with `0xE0` as the fallback for zero.
     The end is exclusive and must be at most `0x100` and within the file.
  6. Returns the assembled container bytes.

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

- **Decoding.** `decode_ptr` subtracts 32 from `(word & 0x00FF_FFFF)` as a signed value.
  `decode_ptr_usize` returns `None` for a negative result.
- **Encoding.** `encode_ptr` adds 32, masks the result to 24 bits, and preserves the supplied
  high byte. The caller supplies a representable target (`target + 32 <= 0x00FF_FFFF`).

---

## 4. Payload AST (`ast.rs`)

Offset `0x000` of the decompressed payload points to the **Block Table**:
- `version = u32(0) >> 24`
- `block_table_offset = decode_ptr(u32(0))`

The Block Table resides at the end of the payload and contains 8-byte tuples of
`(name_hash, block_start_ptr)`. For block lookup, `BlockTable::parse` decodes each
block's leading word as its end offset.

`SaveTree` records nodes and pointer references.

- `Node` holds byte bounds (`start`, `end`), the `is_struct` and `leaf` flags, and a signed
  `parent` index that is `-1` for the root.
- `Ref` holds the pointer location (`at`), decoded `target`, `is_end` flag, and `owner` node index.

### Classification Rules

- **Struct nodes.** The leading word's nonzero high byte gives the member count and
  its target gives the trailing member table. Heuristic discovery of structures limits
  the count to 1 through 63 and checks member-table and target alignment.
- **Leaf nodes.** The parser treats the top-level `Header` and `SubquestData`, recognized
  Convoy arrays, flag maps, and embedded sub-saves as leaves.
- **Unit records.** The parser records the pointer at `start + 72` and walks section end
  pointers inside recognized unit records.

Each node visited by the AST walker must start at a 4-byte-aligned offset.

---

## 5. Splice & Relocation Engine (`splice.rs`)

Variable-length edits use `splice_with_tree`. It checks that the length change `delta`
is a multiple of 4, bounds the edited range to the owner, and returns a new payload
and tree after relocation and read-back. The public `splice` wrapper returns the payload.
The editable range starts at `owner.start + 4`. It ends at the member-table offset for
a struct owner and at the end offset for other owners.

```mermaid
sequenceDiagram
    participant Save as SaveFile
    participant Sp as splice
    participant Tree as SaveTree
    participant C as SaveContainer
    Save->>Sp: splice_with_tree(owner, at, length, insert)
    Sp->>Sp: Check aligned delta and range bounds
    Sp->>Sp: Reject ranges that cross a node boundary with one endpoint inside
    Sp->>Sp: Shift bytes and relocate pointers
    Sp->>Tree: Parse candidate payload
    Tree-->>Sp: Parsed tree
    Sp->>Sp: Compare node intervals
    Sp-->>Save: Candidate payload and tree
    Save->>C: Encode the save when serialization is requested
```

### Relocation Rules

1. Pointers located within the replaced range `[at, at + length)` are discarded.
2. Pointers located at or after `stop = at + length` shift their location by `delta`.
3. Surviving pointers with a target strictly between `at` and `stop` cause an error.
   Targets after `stop` shift by `delta`. At `stop`, non-end targets and end targets of
   the owner or an ancestor shift. Other end targets at `stop` stay at that boundary.
4. Read-back compares the surviving nodes' expected relocated `(start, end)` intervals with
   the reparsed interval set. New intervals are allowed wholly inside the inserted byte range.
5. `copy_object` returns a copy of the selected node's bytes with internal pointers relocated
   to the requested starting offset. It rejects external references and leaves insertion
   to the caller.

---

## 6. Persistence & Safety (`container.rs`, `snapshot.rs`)

Single-file persistence uses temporary files, rename, and one-time backups.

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
- **Shared single-file helpers.** `atomic_write` and `atomic_copy` use the same temporary
  file reservation and rename pattern. Workspace transactions use their own temporary
  writes, sibling backups, and direct-copy rollback in `persist.rs`.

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
- **Coverage and exclusion.** `managed-files-v2` excludes exact root `Global` and any entry
  whose final component ends in `.bak` under ASCII case-insensitive comparison. It records
  metadata only for excluded entries and skips their subtrees. A `subdir/Global` outside an
  excluded subtree remains eligible for capture.
- **Stability verification.** Enumerations `E0`, `E1`, and `E2` are compared by path and byte
  length. Reads `R1` and `R2` are compared by SHA-256 and length. The reader retries detected
  differences within its retry limit. These checks detect differences between observations.
- **Deterministic manifest.** The reader hashes the captured managed files' manifest entries
  in `PathKey` order.

---

## 9. History Storage (`history/`)

The history layer keeps a plain version catalog and a content-addressed object store:

- **Version catalog (`mod.rs`).** The `redb` database at `<history_dir>/history.redb` uses
  `meta` for the schema marker and next display number, and `versions` for JSON `VersionRecord`
  values keyed by version ID. A publication commits the version record and next display number
  together. Each record contains its file entries (`path_key`, `display_path`, `content_sha256`,
  `byte_len`). A missing schema marker initializes missing metadata in place. A different stored
  marker triggers a rebuild that attempts to remove `history.redb`. Opening also attempts to
  remove the legacy `catalog.redb`.
- **Content-addressed object store (`objects.rs`)**: Storage organized by `objects/sha256/xx/xxxx...`. New bytes are hashed with `hash::content_sha256`, staged and file-synced before rename. Reads verify SHA-256. Reusing an object checks its length.
- **Collection (`mod.rs`)**: `delete_versions` removes records and then collects every object that no remaining version references. Deletion is permanent; there is no trash state.

---

## 10. Save Persistence, Recovery & Clean Export (`persist.rs`, `export.rs`)

Saves apply managed-file actions individually, with a marker for recovery.

- **Plan and validation (`persist.rs`).** `SavePlan::new` carries the workspace identity
  and sorts `Replace`, `Create`, `Remove`, and `Preserve` actions by path. Preflight compares
  on-disk hashes for `Replace`, `Remove`, and `Preserve` and checks target absence for `Create`.
  `Replace` and `Create` also compare the declared post-image hash to the matching payload entry.
- **Marker and file writes (`persist.rs`).** The executor stores history objects and writes and
  file-syncs `pending.json` before applying workspace actions. Each `Replace` or `Remove` copies
  its pre-image to `pending/<tx_id>/<index>.bak` before changing the target and creates a sibling
  `.bak` if absent, flushing each copy through a write handle: Windows rejects `FlushFileBuffers`
  on a read-only handle, unlike a POSIX `fsync`. `Replace` and `Create` file-sync a same-directory
  temporary file, rename it, and compare the disk read-back hash to the bytes passed to the
  writer. Directory sync is best-effort on Unix and a no-op on other platforms. On success the
  executor publishes the version, then removes the marker and pending copies.
- **Failure and recovery (`persist.rs`).** Apply or publication errors trigger best-effort
  rollback and cleanup, then return the original error. `recover_pending` uses the presence of
  `pending.json` to decide whether to roll back. A marker left after the version commit still
  triggers rollback. In reverse action order, rollback removes existing regular files at
  `Create` targets and restores available pre-images for `Replace` or `Remove` by removing any
  existing target and copying the pre-image directly. It attempts temporary file cleanup.
  `recover_pending` clears the marker and pending copies after successful rollback.
- **Clean export (`export.rs`).** The exporter reads and verifies the objects listed by the
  selected version, writes those files to a staging directory, and publishes it with a rename.

---

## 11. Source Files

| File (`crates/fefw-core/src/infra/`) | Responsibility |
| :--- | :--- |
| `container.rs` | `SaveContainer`, checksum verification, Zstandard codecs, `fix_embedded_hashes`, `save_atomic` |
| `ast.rs` | `SaveTree`, `Block`, `BlockTable`, `Node`, `Ref`, payload AST parser |
| `pointer.rs` | `decode_ptr`, `decode_ptr_usize`, and `encode_ptr` for 24-bit biased pointers |
| `splice.rs` | Aligned resize, pointer relocation, node interval read-back, and `copy_object` |
| `hash.rs` | `fnv1_32`, `fnv1a_32`, `fnv1_64`, `id_hash`, and `content_sha256` implementations |
| `id.rs` | Process-unique 64-bit identifier generation |
| `endian.rs` | Little-endian read and write helpers (`read_u16_le`, `read_u32_le`, etc.) |
| `snapshot.rs` | Single-file temporary writes and copies, and one-time backups |
| `sniffer.rs` | Cross-platform emulator save discovery (Eden, Ryujinx, Yuzu) |
| `workspace_reader/mod.rs` | Workspace reader entry point and re-exports |
| `workspace_reader/entry.rs` | Registered entry models and `FileCapability` classification |
| `workspace_reader/capture.rs` | `CapturedFile`, `CapturedWorkspace`, and the deterministic manifest hash |
| `workspace_reader/reader.rs` | Recursive enumeration, root `Global` and `.bak` exclusions, and multi-round verification |
| `history/mod.rs` | `HistoryRepository`: two-table redb catalog (`meta`, `versions`), publication, comparison, deletion, and object collection |
| `history/objects.rs` | Content-addressed SHA-256 immutable object store |
| `history/version.rs` | `VersionRecord`, embedded file entries, and diff models |
| `persist.rs` | `SavePlan`, preflight, per-file replacement, sibling backups, and marker rollback |
| `export.rs` | Staged export of the files recorded in a version |
| `mod.rs` | Infrastructure module definitions and exports |
