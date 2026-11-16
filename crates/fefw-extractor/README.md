# fefw-extractor: Nintendo Switch RomFS Game Asset Extractor and YAML Generator

`fefw-extractor` is a high-performance CLI utility designed for *Fire Emblem: Fortune's Weave* and Nintendo Switch RomFS asset parsing and metadata extraction. It inspects dumped Switch game directories, decodes localized binary text (`MSBT` / `Zstandard`) alongside data tables, and emits decoupled, language-partitioned YAML data catalogs.

---

## 1. Design Principles & Architecture

1. **Native Resource-Driven Extraction**:
   - Strictly extracts native language data present in the game's RomFS image. **No artificial or synthetic machine translations** (the legacy `translate.rs` module has been completely eliminated).
   - Single-language game dumps yield single-language catalogs. Multi-language international dumps (e.g., Japanese, US English, EU English, Simplified Chinese, Traditional Chinese, French, German, Italian, Spanish, Korean) are automatically discovered and exported into their respective language directories.
2. **1:1 Native Engine Alignment**:
   - Strictly follows Nintendo Switch MSBT binary specifications and the runtime entity ID hash (low 32 bits of FNV-1 64), ensuring generated keys match the IDs stored in save files.
3. **Strict Language Decoupling**:
   - Extracted datasets are organized into language-specific folders (e.g., `data/en/`, `data/ja/`, `data/zh-CN/`).
   - Language-free relationship topology is tracked as `data/common/support_topology.yml` and compiled into `data/common/common.rkyv` by the `common` subcommand; `extract` writes only the language bundles.

---

## 2. RomFS Directory Structure & Asset Layout

A standard unpacked Nintendo Switch RomFS tree is structured as follows:

```text
<romfs_root>/
├── Msg/                                # Localized message root directory
│   ├── JPja/                           # Japanese messages (*.msbt / *.msbt.zst)
│   ├── USen/                           # US English messages
│   ├── EUen/                           # EU English messages
│   ├── CNzh/                           # Simplified Chinese messages (International/Asian release)
│   ├── TWzh/                           # Traditional Chinese messages (International/Asian release)
│   ├── FRfr/                           # French messages
│   ├── GEde/                           # German messages
│   ├── ITit/                           # Italian messages
│   ├── SPes/                           # Spanish messages
│   └── KRko/                           # Korean messages
└── GameData/                           # Core game logic and static data tables
    ├── Item.bin                        # Items, weapons, and consumable tables
    ├── Person.bin                      # Character, enemy, and NPC definitions
    ├── Job.bin                         # Class / job definitions
    ├── Skill.bin                       # Combat arts, passives, and skills
    └── Dispos/                         # Chapter placements and initial templates
```

---

## 3. Extraction Mechanics & Internals

### 1. MSBT (Message Binary Text) Parser (`msbt.rs`)

MSBT is Nintendo's standard structured localization format. `fefw-extractor` provides a pure Rust, zero-copy/streaming parser:

```mermaid
flowchart LR
    A["*.msbt.zst"] -->|"Zstandard Decompression"| B["MSBT Binary Stream"]
    B --> C["MsgStrt2 Header Verification"]
    C --> D["LBL1 Label Hash Table"]
    C --> E["TXT2 Text String Pool"]
    D & E -->|"Map Label to Text"| F["Label -> LocalizedString Map"]
```

- **Header (`MsgStrt2`)**:
  - Magic validation: First 8 bytes must be ASCII `MsgStrt2`.
  - Byte order inspection: Checks offsets `0x0C..0x0E`. `0xFF 0xFE` indicates Little-Endian (Nintendo Switch standard). Supports both UTF-16LE wide characters and UTF-8 variable-length encodings.
- **LBL1 Section (Label Hash Table)**:
  - Parses slot count and hash bucket entries.
  - Traverses collision chains to extract Label lengths, identifiers (e.g., `MID_IRON_SWORD`, `PID_Byleth`, `JID_Swordmaster`), and corresponding TXT2 string indices.
- **TXT2 Section (String Pool)**:
  - Maintains string offset arrays where each offset addresses a null-terminated string.
- **Control Code Sanitization (Escape Sequences)**:
  - Nintendo MSBT embeds inline escape control tags starting with `0x0E` (followed by group ID, type ID, parameter length, and payload bytes) for color formatting, runtime variable substitution, and furigana/ruby text. The parser cleanses and strips `0x0E` control sequences, producing clean, human-readable text.

### 2. Dynamic Language Discovery (`romfs.rs`)

The extractor inspects all subdirectories within `Msg/` and normalizes Nintendo regional code abbreviations into standard language tags:

| RomFS Directory | Normalized Code | Language |
| :--- | :--- | :--- |
| `JPja` / `ja` | `ja` | Japanese (日本語) |
| `USen` / `EUen` / `en` | `en` | English |
| `CNzh` / `zh-CN` | `zh-CN` | Simplified Chinese (简体中文) |
| `TWzh` / `zh-TW` | `zh-TW` | Traditional Chinese (繁體中文) |
| `FRfr` / `fr` | `fr` | French (Français) |
| `GEde` / `de` | `de` | German (Deutsch) |
| `ITit` / `it` | `it` | Italian (Italiano) |
| `SPes` / `es` | `es` | Spanish (Español) |
| `KRko` / `ko` | `ko` | Korean (한국어) |

### 3. Runtime Entity ID Hash & Entity Resolution

Save files reference entities via the low 32 bits of FNV-1 64 over the UTF-8 identifier
(`fefw_core::infra::hash::id_hash`), not the FNV-1 32 payload checksum. The extractor emits
lowercase 8-character hexadecimal keys using the same function:

$$H = \text{low32}(\text{FNV-1}_{64}(\text{Identifier}))$$

- Example: `IID_鉄の剣` $\to$ `0xcac4f645`
- Prefix-based entity classification:
  - `IID_*` $\to$ `items.yml`
  - `PID_*` $\to$ `units.yml`
  - `JID_*` $\to$ `jobs.yml`
  - `SID_*` $\to$ `skills.yml`
  - Others $\to$ `flags.yml`

---

## 4. Output YAML Schema & Decoupled Architecture

Extracted assets are organized into a strict, decoupled directory structure:

```text
crates/fefw-core/data/
├── en/                     # English localized catalogs
│   ├── items.yml           # Item / weapon dictionary
│   ├── jobs.yml            # Class / job dictionary
│   ├── skills.yml          # Skill dictionary
│   ├── units.yml           # Unit / character dictionary
│   ├── flags.yml           # Global save flags dictionary
│   └── supports.yml        # Localized character names (only if present in MSBT)
├── ja/                     # Japanese localized catalogs
│   ├── items.yml
│   ├── jobs.yml
│   ├── skills.yml
│   ├── units.yml
│   └── flags.yml
└── common/                 # Tracked language-free topology (not written by `extract`)
    ├── support_topology.yml   # Tracked source of truth
    └── common.rkyv            # Compiled by `fefw-extractor common`
```

### Localized Entity Specification
Each entity uses its 8-character lowercase hexadecimal hash as key:
```yaml
# en/items.yml
cac4f645:
  name: "Iron Sword"        # Localized string from game text pool
  id_tag: "IID_IronSword"   # Optional game internal identifier
  kind: "Sword"             # Optional category tag
```

---

## 5. CLI Usage

### 1. Extract from Switch RomFS Image (`extract`)

Inspects an unpacked RomFS dump directory containing `Msg/` and `GameData/`:

```bash
# Automatically discover all languages and output YAML to data directory
cargo run -p fefw-extractor -- extract --rom /path/to/extracted/romfs --out crates/fefw-core/data
```

**Execution Pipeline**:
1. Recursively enumerates language directories under `Msg/`.
2. Decompresses (`zstd`) and parses all `*.msbt` binary message archives.
3. Extracts identifiers from `GameData/` and computes runtime entity ID hashes.
4. Serializes one YAML bundle per discovered language into `data/<lang>/`. `data/common/` is not regenerated by this command.

**Common topology**:

```bash
# Recompile data/common/common.rkyv from the tracked support topology source
cargo run -p fefw-extractor -- common
```

`common` reads `data/common/support_topology.yml` (pairs, support point hashes, and the canonical
support id to unit PID hash mapping), verifies every mapping's `pid_hash` against its recorded
`pid`, and refuses to write an archive whose topology or character mapping is empty. `--source` and
`--out` override the directories; relative defaults resolve against the current directory.

### Field diagnostics

Every ignored, failed, or fallback field is logged with a stage, stable reason, recovery action,
and contextual detail (path, language, identifier, hash, or offset). `RUST_LOG` controls verbosity;
the default `info` level includes the summary and a bounded set of examples, while `debug` and
`trace` include high-volume skipped fields.

```bash
RUST_LOG=fefw_extractor=debug cargo run -p fefw-extractor -- extract --rom /path/to/romfs
```

The final `extraction diagnostics summary` reports total `ignored`, `failed`, and `fallback`
counts. Each `extraction diagnostic count` is keyed by `stage` and `reason`; each
`extraction diagnostic example` includes the chosen `action` and a concrete `detail`. Fatal export
errors produce an `error` diagnostic before the command exits.
