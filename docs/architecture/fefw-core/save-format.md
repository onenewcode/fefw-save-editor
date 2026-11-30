# Save File Format Specification

Binary layouts read and written by the current codecs: container fields, integrity hashing,
24-bit biased pointers, and domain records. Fields whose game meaning is not implemented
are described as raw or preserved bytes.

---

## 1. Binary Container Layout (Disk Format)

The supported save container wraps a Zstandard-compressed payload with header and payload
checksums. The writer emits one frame; the reader locates its magic at or after `0x124`.

```text
+===================================================================================+
|                              SAVE FILE CONTAINER LAYOUT                            |
+===================================================================================+
| Offset (Hex) | Offset (Dec) | Type   | Description                                |
+--------------+--------------+--------+--------------------------------------------+
| 0x000        | 0            | u32 LE | Magic Constant: 0xCDEFBCDD                 |
| 0x004        | 4            | u32 LE | Header FNV window length (default: 0xE0)   |
| 0x008        | 8            | u32 LE | Header Checksum: FNV-1a 32 over 0x1F..0x1F+len |
| 0x00C..0x01E | 12..30       | bytes  | Reserved / System metadata                 |
| 0x01F        | 31           | byte   | Start of Header Checksum Window            |
| 0x024        | 36           | u8     | Load-screen summary signature (0x0F = 15)  |
| 0x026        | 38           | u8     | Cached Difficulty (0=Normal,1=Hard,2=Mad)  |
| 0x027        | 39           | u8     | Cached Play Mode (0=Casual, 1=Classic)     |
| 0x028..0x0FF | 40..255      | bytes  | Preserved header metadata                  |
| 0x100        | 256          | u32 LE | Container Content Size: len(file) - 0x104   |
| 0x104        | 260          | u32 LE | Inner Magic Constant: 0xCDEFBCDD           |
| 0x108        | 264          | u32 LE | Compressed Zstandard Frame Length (Bytes)  |
| 0x10C        | 268          | u32 LE | Payload Integrity Hash: FNV-1 32(decomp)   |
| 0x110        | 272          | u32 LE | Compression Algorithm ID: 3 (Zstandard)    |
| 0x114..0x123 | 276..291     | bytes  | Preserved header padding (16 bytes)         |
| 0x124        | 292          | bytes  | Zstandard Frame Magic: \x28\xB5\x2F\xFD    |
|              |              |        | Raw Zstd Frame continues to EOF            |
+===================================================================================+
```

---

## 2. Integrity Hashing

The save container uses two distinct variants of Fowler–Noll–Vo hashing (FNV-1 vs FNV-1a) plus 64-bit truncated hashing for entity string keys:

| Target Field | Offset | Algorithm | Basis | Prime | Mathematical Formulation |
| :--- | :--- | :--- | :--- | :--- | :--- |
| Header Checksum | `0x008` | **FNV-1a 32** | `0x811C9DC5` | `0x01000193` | $h = ((h \oplus b) \times P) \pmod{2^{32}}$ |
| Payload Checksum | `0x10C` | **FNV-1 32** | `0x811C9DC5` | `0x01000193` | $h = ((h \times P) \pmod{2^{32}}) \oplus b$ |
| Block Table Name Hash | Table | **FNV-1 32** | `0x811C9DC5` | `0x01000193` | $h = ((h \times P) \pmod{2^{32}}) \oplus b$ |
| Embedded Save Checksum | Inner | **FNV-1 32** | `0x811C9DC5` | `0x01000193` | $h = ((h \times P) \pmod{2^{32}}) \oplus b$ |
| Entity IDs (PID/JID/IID/SID/Flag) | Entities | **FNV-1 64 (low 32)** | `0xCBF29CE484222325` | `0x100000001B3` | $h = ((h \times P) \oplus b)$; $(h \ \& \ \text{0xFFFF\_FFFF})$ |

### Hash Computation Rules

- **Header checksum window.** The 32-bit little-endian length at `0x004` gives the
  number of bytes starting at `0x01F`. A zero length value selects the default `0xE0`
  (224 bytes), covering `0x01F..0x0FF` with `0x0FE` as the last included byte. The
  exclusive end must be at most `0x100` and within the file. An invalid window makes
  `header_ok` false and causes serialization to return an error.
- **Decompressed Payload Hash**: Computed over the entire decompressed payload byte buffer.
- **Entity ID Hashes**: Computed over canonical UTF-8 identifier strings (for example `"PID_CAI"`, `"JID_SWORDMASTER"`). The 64-bit FNV-1 hash is truncated to its lower 32 bits.

---

## 3. Zstandard Compression Specification

- **Stream offset.** The usual offset is `0x124` (byte 292). The decoder scans for frame
  magic at or after this offset.
- **Magic Number**: Starts with the standard Zstandard frame header `0xFD2FB528` (`\x28\xB5\x2F\xFD` in byte sequence).
- **Encoding**: The writer emits a standalone frame without an external dictionary. The
  decoder uses `zstd::decode_all` from the located offset; it does not check for exactly
  one frame or impose a typical payload-size range.

---

## 4. Decompressed Payload Architecture

### 4.1 Biased 24-Bit Pointers

In the decompressed payload, all internal pointers are packed into little-endian 32-bit words with a fixed **+32 byte bias**:

```text
 31                    24 23                                          0
+------------------------+---------------------------------------------+
|    Count / Metadata    |             Target Byte Offset + 32         |
|  (Struct members, etc) |                  (24 bits)                  |
+------------------------+---------------------------------------------+
```

- **Decoding**:
  $$\text{TargetOffset} = (\text{Word} \ \& \ \text{0x00FF\_FFFF}) - 32$$
- **Encoding**:
  $$\text{Word} = (\text{CountTag} \ll 24) \ | \ ((\text{TargetOffset} + 32) \ \& \ \text{0x00FF\_FFFF})$$

All targets must fit within the 24-bit biased addressable range ($\text{TargetOffset} + 32 \le \text{0x00FF\_FFFF}$).

### 4.2 Block Table Topology

Offset `0x000` of the decompressed payload contains a 32-bit biased pointer to the **Block Table**:
- Block table offset = $(\text{u32}(0x000) \ \& \ \text{0x00FF\_FFFF}) - 32$
- Version = $\text{u32}(0x000) \gg 24$

The Block Table sits at the end of the decompressed payload and contains an array of 8-byte tuples:

```text
+-----------------------------------+-----------------------------------+
|  u32 name_hash (FNV-1 32 of name) |   u32 block_start_ptr (Biased)    |
+-----------------------------------+-----------------------------------+
```

Each block starts at $\text{start} = (\text{block\_start\_ptr} \ \& \ \text{0x00FF\_FFFF}) - 32$.
For block lookup, `BlockTable::parse` uses the decoded first word at `start` as the block end.
For struct traversal, the AST uses that word to locate and count members.

#### Known Engine Blocks

| Block Name | FNV-1 32 Hash | Description |
| :--- | :--- | :--- |
| `Header` | `0x624F70B2` | Save slot metadata, playthrough counters, difficulty, play mode |
| `GameSound` | `0xA83FDECC` | Audio settings, volume sliders |
| `GameSchedule` | `0x78B1DA94` | In-game calendar and scheduled events |
| `GameUserData` | `0x887CA386` | Currencies (gold, renown, karma), route state, flags, reliquary |
| `HubData` | `0xFC7F1B42` | Base camp state, hub facilities |
| `GmapSpotMgr` | `0x73F72B18` | World map nodes and location states |
| `GmapTroopMgr` | `0x784CE518` | World map troop positions |
| `GameGmapData` | `0xFBA11788` | World map progression data |
| `GameRestartData` | `0xD723A28C` | Battle restart and fallback state |
| `SubquestData` | `0x77B3CC39` | Subquest completion and milestone tracking |
| `SideStoryData` | `0xEBD9EFBB` | Paralogues and side story states |
| `Calendar` | `0x5283171F` | Date and turn counters |
| `RecommendData` | `0xD1521821` | In-game recommended actions |
| `Random` | `0x5B6AB250` | RNG seed states |
| `UnitPool` | `0x69C819E9` | All party member, guest, and recruit unit records |
| `RidePool` | `0x92C570B9` | Mount storage (horses, pegasi, wyverns) |
| `LegionPool` | `0xEB3036B5` | Battalion storage |
| `Transporter` | `0xF07FF6D9` | Convoy inventory storage |
| `HubSeq` | `0x78AE2B2F` | Hub sequence and cutscene states |
| `Data` | `0xD755BB1D` | Miscellaneous runtime state |

### 4.3 Node Graph Structure

The AST distinguishes three forms relevant to traversal.

- **Struct nodes.** The leading word points to a trailing member table. Its nonzero high
  byte gives the member count. Heuristic discovery uses counts from 1 through 63.
- **Leaf nodes.** The AST treats top-level `Header` and `SubquestData`, recognized Convoy
  arrays, flag maps, and embedded sub-saves as leaves.
- **Unit records.** The AST records the section pointer at `start + 72` and walks the
  section end pointers within each recognized record.

The AST walker requires each visited node start to be 4-byte aligned (`offset & 3 == 0`).

### 4.4 Embedded Sub-Saves

Certain slots such as `Auto` contain embedded chapter-start saves. The AST recognizes
an embedded node when its word at `node_start + 4` or `node_start + 8` equals `0xCDEFBCDD`.
For checksum repair, offsets are relative to the magic itself (`magic_at`).

| Offset | Field |
| :--- | :--- |
| `magic_at` | Magic `0xCDEFBCDD` |
| `magic_at + 4` | `u32 LE` body length (`size`) |
| `magic_at + 8` | `u32 LE` FNV-1 32 checksum of the body |
| `magic_at + 12` | `u32 LE` type marker, `1` for checksum repair |
| `magic_at + 32 .. magic_at + 32 + size` | Body, with an exclusive end |

The serializer visits candidates in descending magic-offset order and repairs the checksum
when the type marker is `1` and the body is within the payload.

---

## 5. Domain Schemas & Field Specifications

### 5.1 Unit Record Schema (`UnitPool`)

Each character record in `UnitPool` has the following binary layout:

```text
+===================================================================================+
|                              UNIT RECORD BINARY LAYOUT                            |
+===================================================================================+
| Offset (Rel) | Type    | Description                                              |
+--------------+---------+----------------------------------------------------------+
| +0x00        | u32     | End pointer to next unit record (biased pointer)         |
| +0x04        | u16     | Unit record magic signature (0x0024 = 36)                |
| +0x08        | u16     | Raw unit flags; individual bits are not interpreted     |
| +0x0A (10)   | u32 LE  | Person ID Hash: low32(FNV-1 64 of "PID_...")             |
| +0x0E (14)   | u32 LE  | Current Class ID Hash: low32(FNV-1 64 of "JID_...")      |
| +0x12..+0x19 | 8 bytes | Preserved bytes; not exposed by UnitAggregate           |
| +0x1A (26)   | 9 bytes | Raw progress bytes                                      |
| +0x23 (35)   | 2 bytes | Preserved bytes                                         |
| +0x25 (37)   | 9 x s16 | Gained Level-Up Stats (HP, Str, Mag, Dex, ...)             |
| +0x37 (55)   | 4 bytes | Preserved bytes following gained stats                  |
| +0x3B (59)   | u8      | Current Level (1..99)                                    |
| +0x3C (60)   | u16 LE  | Running Total EXP: (level - 1) * 100 + exp_in_level      |
| +0x3E (62)   | 2 bytes | Preserved bytes                                         |
| +0x40 (64)   | u8      | Current HP (`0..=255`, the writable HP field)            |
| +0x41 (65)   | u8      | Pending HP (read-only state)                             |
| +0x42 (66)   | u8      | HP stock (read-only state)                               |
| +0x43 (67)   | u8      | Max HP stock (read-only state)                           |
| +0x48 (72)   | u32 LE  | Secondary Section Biased Pointer                         |
| +0x4C (76)   | u8      | Number of Weapon Mastery entries (nm)                    |
| +0x4D..      | nm x 3B | Mastery tuples: [u8 mastery_index, u16 cumulative_exp]   |
| ...          | u8      | Number of Class History entries (nc)                     |
| ...          | nc x 6B | Class tuples: [u32 class_id, u8 value, u8 flags]         |
| ...          | Sect. 0 | Carried Items (tagged records)                           |
| ...          | Sect. 1 | Equipped Arts (tagged skill records)                     |
| ...          | Sect. 2 | Equipped Skills (tagged skill records)                   |
| ...          | Sect. 3 | Derived skill list (`list_2`), read-only in the editor  |
| ...          | Sect. 4 | Derived skill list (`list_3`), read-only in the editor  |
| ...          | Sect. 5 | Unknown skill list (`list_4`), read-only in the editor  |
| ...          | Sect. 6 | Shared learned skills (`list_5`)                        |
| ...          | Tail    | Remaining bytes without a typed UnitAggregate mapping  |
+===================================================================================+
```

#### Stats Model

- **Gained Stat Points** (`start + 37`): 9 signed 16-bit integers (`s16`):
  HP gained, Str, Mag, Dex, Spd, Lck, Def, Res, Cha, in that order.
  The editor treats these as level-up gains. It does not calculate effective combat stats
  or character/class growth rates from this record.
- **Level & Total EXP**:
  $$\text{TotalEXP} = (\text{Level} - 1) \times 100 + \text{ExpIntoLevel}$$
  The editor accepts $1 \le \text{Level} \le 99$ and $0 \le \text{ExpIntoLevel} \le 99$.
- **HP Fields**:
  - `start + 64`: `u8` Current HP; this is the only writable HP byte
    (`write_current_hp_in_place` rewrites it without touching `+65..+68`).
  - `start + 65`: `u8` Pending HP, read-only.
  - `start + 66`: `u8` HP stock, read-only.
  - `start + 67`: `u8` Maximum HP stock, read-only.

#### Weapon Mastery Disciplines & Thresholds

Stored as `[u8 discipline_index, u16 cumulative_exp]`:

| Index | Discipline | Index | Discipline | Index | Discipline |
| :--- | :--- | :--- | :--- | :--- | :--- |
| `0` | Swords | `5` | Black Magic | `10` | Heavy Armor |
| `1` | Lances | `6` | White Magic | `11` | Flying |
| `2` | Axes | `7` | Special | `12` | Tactics |
| `3` | Bows | `8` | Infantry | | |
| `4` | Fists | `9` | Riding | | |

Cumulative EXP thresholds for mastery grades:

| Grade | EXP | Grade | EXP | Grade | EXP | Grade | EXP |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| **E** | 0 | **D+** | 80 | **B+** | 910 | **S** | 1960 |
| **E+** | 20 | **C** | 220 | **A** | 1215 | **S+** | 2560 |
| **D** | 35 | **C+** | 440 | **A+** | 1510 | | |

#### Item & Skill Array Encoding

- **Carried items (section 0).** The reader scans for `[0x41, u32 LE item_id_hash]`
  (5 bytes) and `[0x61, u32 LE item_id_hash, 8 bytes forge_data]` (13 bytes). A section
  rewrite concatenates those entries and pads the body to a multiple of 4 bytes.
- **Arts and skills (sections after section 0).** A list rewrite emits a 4-byte prefix
  `[0x00, u16 LE count, 0x00]`, then 5-byte `[tag, u32 LE skill_id_hash]` entries and
  zero padding to a multiple of 4 bytes. It uses tag `0x43` by default and can retain a
  known `0x41` tag for an existing ID. The reader scans the section for `0x43` and `0x41`
  5-byte entries and `0x61` 13-byte entries, reading the ID after each tag.
  Skill list indices start at zero after the carried-items section, so `list_0` corresponds
  to record section 1. The low-level codec returns raw lists; the editor distinguishes
  equipped lists 0/1, derived lists 2/3, unknown list 4, and shared learned list 5. Only
  shared learned entries are offered for addition or removal.

---

### 5.2 Convoy Schema (`Transporter`)

The ordinary convoy reader looks inside the `Transporter` block in the AST. Repair and
replacement search only that block for a recognized convoy leaf or a single damaged candidate.
If the scoped search finds no candidate, or more than one valid/damaged candidate, the operation
returns an error; it never scans another scope or the full AST. The node begins with a biased end pointer
followed by its body.

```text
[u8 marker: 0x01] [u16 stored_slot_count]
Repeat for the stored count:
  - Empty Slot:  [u16 qty = 0] (2 bytes)
  - Normal Item: [u16 qty > 0] [u8 tag: 0x41] [u32 item_id] (7 bytes)
  - Forged Item: [u16 qty > 0] [u8 tag: 0x61] [u32 item_id] [8 bytes extra] (15 bytes)
```

The initialized layout has 1,329 slots. The reader preserves the observed count, including
zero or anomalous counts; format capability checks decide whether that layout is writable.
Serialization and repair normalize the total occupied and empty slot count to 1,329.

---

### 5.3 Support System Schema

#### Precomputed Point Matrix

- Located within `GameUserData` at a floating offset with a fixed **modulo-12 phase**.
- Format: 12-byte entries `[u32 pair_hash, u32 points, u32 extra]`.
- The scanner requires at least 32 known-hash matches in one modulo-12 phase. The supplied
  catalog hash set determines which sparse entries are returned; there is no fixed character
  count in the codec.
- Point writes are capped at 3200. Reads preserve the stored `u32` value.
- The `extra` word is retained unchanged; its game meaning is not interpreted.

#### Support Conversation Flags

- Recorded as dynamic flags in `GameUserData`: `支援会話_<CharA_JP>_<CharB_JP>_<Rank>`.
- Flag name hash: low 32 bits of FNV-1 64 of the Japanese flag name string.
- The editor treats `1` as an achieved conversation stage and `0` as not reached. Other values
  remain unknown. Conversation state comes from these flags, separately from points and `extra`.

---

### 5.4 Flag Registry Schema (`GameUserData`)

Game progress, recruitment states, facility unlocks, and system settings are stored as dynamic flags in `GameUserData` bucket maps:

```text
[u8 marker: 0x00] [u16 count]
Followed by `count` entries:
  - Narrow Flag (5 bytes): [u32 name_hash] [u8 value]        (where value != 0xFF)
  - Wide Flag   (9 bytes): [u32 name_hash] [u8 marker: 0xFF] [i32 value]
```

#### Flag Taxonomy Prefixes

| Japanese Prefix | Category | Description |
| :--- | :--- | :--- |
| `支援会話_` | Support Conversation | Unlocked support dialogues |
| `加入_` | Recruitment | Character recruitment states |
| `面識_` | Met | Character acquaintance tracking |
| `実績_` | Achievement | In-game achievement milestones |
| `機能開放_` | Feature Unlocked | Camp facility and menu unlocks |
| `兵種解放_` | Class Unlocked | Class promotion permissions |
| `禁止_` | Disabled | Restriced gameplay actions or features |
| `因果報酬_` | Boon | Narrative rewards and karma bonuses |
| `状況_` | Situation | Active story and scenario context |
| `環境設定_` | Settings | In-game configuration parameters |
| `既读_` / `既読_` | Read | Viewed dialogues and events |
| `共有_` | Shared | Cross-route shared state |
| `チュートリアル_` | Tutorial | Completed tutorials |
| `ファストトラベル_`| Fast Travel | Unlocked map travel points |
| `会話_` | Talk | One-off dialogue interactions |

---

### 5.5 Economy, Route Metadata & Game Settings

#### `GameUserData` Fixed Offsets

`base` is the `GameUserData` body start, four bytes after the start of the block.

| Offset | Type | Description |
| :--- | :--- | :--- |
| `base + 0x03` | `u8` | Route Lord Code (1=Cai, 2=Dietrich, 3=Theodora, 4=Leda, 9=Eshmel) |
| `base + 0x04` | `u8` | Story Part Number |
| `base + 0x05` | `u8` | Chapter Number |
| `base + 0x06` | `u32 LE` | Current Gold |
| `base + 0x0A` | `u32 LE` | Renown |
| `base + 0x0F` | `u32 LE` | Karma Shards |

#### `Header` Fixed Offsets

The settings reader tries the marker `0x0F` at offset `0x0C` first, then at `0x08`.
Offsets are relative to the start of the `Header` block, and each layout requires all
four bytes through the mode field. The writer uses the primary layout when its marker
and length match. Otherwise, it writes the fallback marker and fields when the block
slice has at least 12 bytes.

| Primary Offset | Fallback Offset | Type | Description |
| :--- | :--- | :--- | :--- |
| `0x0C` (12) | `0x08` (8) | `u8` | Settings marker `0x0F` |
| `0x0D` (13) | `0x09` (9) | `u8` | Playthrough count |
| `0x0E` (14) | `0x0A` (10) | `u8` | Difficulty (`0` Normal, `1` Hard, `2` Maddening) |
| `0x0F` (15) | `0x0B` (11) | `u8` | Game mode (`0` Casual, `1` Classic) |
