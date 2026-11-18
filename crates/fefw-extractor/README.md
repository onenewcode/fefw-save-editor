# fefw-extractor: Nintendo Switch RomFS Game Asset Extractor and Catalog Generator

`fefw-extractor` is a high-performance CLI utility designed for *Fire Emblem: Fortune's Weave* and Nintendo Switch RomFS asset parsing and metadata extraction. It inspects dumped Switch game directories, decodes localized binary text (`MSBT` / `Zstandard`) alongside data tables, and emits decoupled, language-partitioned `catalog.rkyv` zero-copy archives consumed by `fefw-assets`.

---

## 1. Design Principles & Architecture

1. **Native Resource-Driven Extraction**:
   - Strictly extracts native language data present in the game's RomFS image. **No artificial or synthetic machine translations** (the legacy `translate.rs` module has been completely eliminated).
   - Single-language game dumps yield single-language catalogs. Multi-language international dumps (e.g., Japanese, US English, EU English, Simplified Chinese, Traditional Chinese, French, German, Italian, Spanish, Korean) are automatically discovered and exported into their respective language directories.
2. **1:1 Native Engine Alignment**:
   - Strictly follows Nintendo Switch MSBT binary specifications and the runtime entity ID hash (low 32 bits of FNV-1 64), ensuring generated keys match the IDs stored in save files.
3. **Strict Language Decoupling**:
   - Extracted datasets are organized into language-specific folders (e.g., `data/en/`, `data/ja/`, `data/zh/`).
   - `extract` writes only `data/<lang>/catalog.rkyv`; it never writes `data/common/`. The language-free support topology archive (`data/common/common.rkyv`) ships inside the same published `data/` tree. The whole `data/` tree is a GitHub Release asset instead of tracked content, and this tool only packs, verifies, fetches, and uploads it.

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

MSBT is Nintendo's standard structured localization format. `fefw-extractor` provides a pure Rust bounded parser:

```mermaid
flowchart LR
    A["*.msbt.zst"] -->|"Zstandard Decompression"| B["MSBT Binary Stream"]
    B --> C["MSBT Header Verification"]
    C --> D["LBL1 Label Hash Table"]
    C --> E["TXT2 Text String Pool"]
    D & E -->|"Map Label to Text"| F["Label -> LocalizedString Map"]
```

- **Header**:
  - Magic validation: First 8 bytes must be ASCII `MsgStdBn` or `MsgStrt2`.
  - Encoding detection: Header flags select UTF-16LE wide characters or UTF-8 variable-length encodings.
- **LBL1 Section (Label Hash Table)**:
  - Parses the bucket count and bucket entries.
  - Reads label lengths, identifiers (e.g., `MID_IRON_SWORD`, `PID_Byleth`, `JID_Swordmaster`), and corresponding TXT2 string indices.
- **TXT2 Section (String Pool)**:
  - Reads string offsets for null-terminated UTF-8 or UTF-16LE strings.
- **Control Code Sanitization (Escape Sequences)**:
  - Nintendo MSBT embeds inline escape control tags starting with `0x0E` (followed by group ID, type ID, parameter length, and payload bytes) for color formatting, runtime variable substitution, and furigana/ruby text. The parser cleanses and strips `0x0E` control sequences, producing clean, human-readable text.

### 2. Dynamic Language Discovery (`romfs.rs`)

The extractor inspects all subdirectories within `Msg/` and normalizes Nintendo regional code abbreviations into standard language tags:

| RomFS Directory | Normalized Code | Language |
| :--- | :--- | :--- |
| `JPja` / `ja` | `ja` | Japanese (日本語) |
| `USen` / `EUen` / `en` | `en` | English |
| `CNzh` / `zh-CN` / `zh` | `zh` | Simplified Chinese (简体中文) |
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
- Prefix-based entity classification inside `catalog.rkyv`:
  - `IID_*` / `MIID_*` $\to$ `items`
  - `PID_*` / `MPID_*` $\to$ `units`
  - `JID_*` / `MJID_*` $\to$ `jobs`
  - `SID_*` / `MSID_*` $\to$ `skills`
  - Others $\to$ `flags`

---

## 4. Output Catalog Layout & Decoupled Architecture

Extracted assets are organized into a strict, decoupled directory structure:

```text
crates/fefw-assets/data/
├── en/                     # English localized catalog
│   └── catalog.rkyv        # Runtime zero-copy archive
├── ja/                     # Japanese localized catalog
│   └── catalog.rkyv
├── ...                     # One directory per discovered language
└── common/                 # Language-free support topology (not written by `extract`)
    └── common.rkyv         # Published with the rest of the fetched catalog
```

`crates/fefw-assets/data/` is a fetched artifact: it is not tracked by Git, ships as the
`fefw-assets-data.tar.zst` release asset, and `crates/fefw-assets/build.rs` fails the build when
it is missing.

### Localized Entity Schema
Each `catalog.rkyv` archive is a zero-copy `rkyv` root (`LanguageCatalogArchive`) holding sorted
`units`, `jobs`, `items`, `skills`, `flags`, and `support_chars` tables. Every entity is keyed by
its 8-character lowercase hexadecimal runtime id hash and carries the localized display name, the
game-internal identifier (`pid` / `jid` / `sid`) where the table requires one, and an optional
category tag (for example the native item kind `Sword`).

---

## 5. CLI Usage

### 1. Extract from Switch RomFS Image (`extract`)

Inspects an unpacked RomFS dump directory containing `Msg/` and `GameData/`:

```bash
# Automatically discover all languages and write catalog.rkyv archives
cargo run -p fefw-extractor -- extract --rom /path/to/extracted/romfs --out crates/fefw-assets/data
```

**Execution Pipeline**:
1. Enumerates language directories under `Msg/`.
2. Decompresses (`zstd`) and parses `*.msbt` and `*.msbt.zst` message archives.
3. Scans top-level `GameData/*.bin` files for identifiers and computes runtime entity ID hashes; `GameData/Item.bin` supplies native item kinds when present.
4. Serializes one zero-copy `catalog.rkyv` archive per discovered language into `data/<lang>/`. `data/common/` is not written by this command; the language-free topology archive is part of the published catalog release asset.

**Catalog data release**:

```bash
# Fetch and install the published catalog (release asset, checksum verified)
cargo run -p fefw-extractor -- data fetch
cargo run -p fefw-extractor -- data fetch --tag data-v1 --data /tmp/catalog

# Pack the local catalog into fefw-assets-data.tar.zst + .sha256
cargo run -p fefw-extractor -- data pack

# Verify an archive, or the installed catalog
cargo run -p fefw-extractor -- data verify --archive crates/fefw-assets/fefw-assets-data.tar.zst
cargo run -p fefw-extractor -- data verify

# Publish the archive and checksum to a GitHub release (creates the release when needed)
cargo run -p fefw-extractor -- data upload --tag data-v1
```

`data fetch` resolves an explicit `--tag`, `FEFW_DATA_RELEASE_TAG`, or the newest release that
carries the asset; it downloads through the GitHub API asset endpoint using `GITHUB_TOKEN`,
`GH_TOKEN`, or `gh auth token`, verifies the detached `.sha256`, and installs the catalog through a
sibling staging directory that is renamed into place. The archive carries `manifest.json` with the
archive layout version, generator, common catalog format version, sorted language list, and a
SHA-256 and byte length per file. HTTP uses the system `curl` binary, so the tool adds no TLS or
HTTP crate. On a fresh checkout run `tools/fetch_data.sh`, which wraps the bootstrap
(`FEFW_DATA_BOOTSTRAP=1 cargo run -p fefw-extractor -- data fetch`) because the crate build script
rejects a workspace without catalog data.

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
errors produce an `error` diagnostic before the command exits with a nonzero status.
