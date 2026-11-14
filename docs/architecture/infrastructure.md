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

Persistence operations adhere to strict durability contracts:

- **Atomic swap (`save_atomic`)**: Saves are written to `<path>.tmp` first, followed by a filesystem rename over the target path. An unexpected termination or power loss mid-write cannot leave a corrupt or partially-written slot.
- **Virgin backup (`.bak`)**: Before the first write to a target save file, the original untouched file is copied to `.bak` once. Backups are preserved either in a dedicated app backup directory (`FEFW_BACKUP_DIR` or `<app_dir>/backups`) or adjacent to the save file. This virgin backup is never overwritten by subsequent saves.
- **Milestone snapshots (`snapshots/` or `_snapshots/`)**: The snapshot manager creates timestamped copies of save slots in the configured backup directory (`snapshots/`) or an adjacent `_snapshots/` directory with JSON metadata, enabling multi-stage rollback.
- **Shared persistence helpers**: `save_atomic` and snapshot restoration share the exact same `.tmp` + rename and one-time `.bak` helpers in `snapshot.rs`.
- **Embedded sub-save healing**: Deepest-first recursive scan detects embedded chapter-start saves (magic `0xCDEFBCDD`, type marker `1`) and recalculates FNV-1 32 checksums over `payload[at + 32 .. at + 32 + size]` on every serialization.

---

## 7. Emulator Save Discovery (`sniffer.rs`)

The sniffer scans standard filesystem paths across Linux, macOS, and Windows to locate Fortune's Weave save slots (Title ID `04007EF01F8AE000`):

- **Supported Emulators**: Eden, Ryujinx, and Yuzu.
- **Discovery Flow**:
  1. `candidate_save_roots`: Resolves platform-specific emulator base directories (`~/.local/share`, `~/Library/Application Support`, `%APPDATA%`).
  2. `find_save_directories`: Scans for Title ID subfolders and valid save profiles.
  3. `scan_save_slots`: Discovers individual save slot files (`Auto`, `Chapter_*`, `Route_*`) and validates container headers.

---

## 8. Source Files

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
| `mod.rs` | Infrastructure module definitions and exports |
