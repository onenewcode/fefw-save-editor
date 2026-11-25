# fefw-extractor: Nintendo Switch RomFS Game Asset Extractor and Catalog Generator

`fefw-extractor` reads unpacked Nintendo Switch RomFS directories for *Fire Emblem: Fortune's
Weave*. It combines localized MSBT messages with GameData identifiers and writes one zero-copy
`catalog.rkyv` archive per selected language for `fefw-assets`.

---

## 1. Design Principles & Architecture

1. **Native messages** supply localized names. The extractor discovers language directories
   in the dump and falls back to the raw identifier when it finds no matching message.
2. **Runtime entity keys** use the same low 32 bits of FNV-1 64 as the save format.
3. **Language archives** go into directories such as `data/en/`, `data/ja/`, and `data/zh/`.
   The published catalog bundle includes the language-free support topology at
   `data/common/common.rkyv`. The `data` subcommands manage the bundle.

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

The MSBT reader accepts raw and Zstandard-compressed files. It caps the source size and the
decompressed output at 64 MiB each.

```mermaid
flowchart LR
    A["*.msbt.zst"] -->|"Zstandard Decompression"| B["MSBT Binary Stream"]
    Plain["*.msbt"] --> B
    B --> C["MSBT Header Verification"]
    C --> D["LBL1 Label Hash Table"]
    C --> E["TXT2 Text String Pool"]
    D & E -->|"Map Label to Text"| F["Label -> LocalizedString Map"]
```

- The header check accepts `MsgStdBn` or `MsgStrt2` and selects UTF-16LE or UTF-8 text using
  header bytes.
- The parser scans the section region after the 32-byte file header for `LBL1` and `TXT2`,
  and bounds each section body by the length declared in its own header. `LBL1` supplies
  label names and indices into `TXT2`.
- The decoder skips each `0x0E` control record as a whole (record type plus its declared
  argument length), so a NUL inside a control header or payload does not end the string
  early. A record that runs past the section end is reported as a truncated control header
  and the preceding text is kept.

### 2. Dynamic Language Discovery (`romfs.rs`)

The extractor normalizes the regional directory names listed below and passes other names
through unchanged before checking the path component. When several `Msg/` directories map to
the same code, it keeps the first one discovered. Within a language, it reads message files in
path order and keeps the first value for each label across files.

| RomFS Directory | Normalized Code | Language |
| :--- | :--- | :--- |
| `JPja` / `ja` | `ja` | Japanese (日本語) |
| `USen` / `EUen` / `en` | `en` | English |
| `CNzh` / `zh-CN` / `zh` | `zh` | Simplified Chinese (简体中文) |
| `TWzh` / `zh-TW` | `zh-TW` | Traditional Chinese (繁體中文) |
| `FRfr` / `EUfr` / `USfr` / `fr` | `fr` | French (Français) |
| `GEde` / `EUde` / `de` | `de` | German (Deutsch) |
| `ITit` / `EUit` / `it` | `it` | Italian (Italiano) |
| `SPes` / `EUes` / `USes` / `es` | `es` | Spanish (Español) |
| `KRko` / `ko` | `ko` | Korean (한국어) |

### 3. Runtime Entity ID Hash & Entity Resolution

Save files reference entities via the low 32 bits of FNV-1 64 over the UTF-8 identifier
(`fefw_core::infra::hash::id_hash`). The extractor represents the hash as eight lowercase
hexadecimal digits during extraction and stores it as a `u32` in the archive.

$$H = \text{low32}(\text{FNV-1}_{64}(\text{Identifier}))$$

- `IID_鉄の剣` has the hash `0xcac4f645`.
- Prefixes select the entity table in `catalog.rkyv`.
  - `IID_*` / `MIID_*` $\to$ `items`
  - `PID_*` / `MPID_*` $\to$ `units`
  - `JID_*` / `MJID_*` $\to$ `jobs`
  - `SID_*` / `MSID_*` $\to$ `skills`
  - Others $\to$ `flags`

`Item.bin` supplies item kinds through a byte scan for `IID_` and `MIID_` identifiers and
the type byte after each candidate's delimiter. Lookup uses the exact identifier. An item
without a matching entry is stored as `Item` (`ItemKind::Other`).

---

## 4. Output Catalog Layout & Decoupled Architecture

Each extracted language has its own catalog. The fetched data tree also contains `common/`.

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
Each `catalog.rkyv` archive is a zero-copy `LanguageCatalogArchive` with `units`, `jobs`, `items`,
`skills`, and `flags` tables sorted by `u32` runtime ID hash. Entries carry display text plus
identifiers and categories where the schema calls for them. The schema also includes a
`support_chars` table, which `extract` leaves empty.

---

## 5. CLI Usage

### 1. Extract from an Unpacked RomFS (`extract`)

Pass an unpacked RomFS directory containing `Msg/` and `GameData/`.

```bash
# Automatically discover all languages and write catalog.rkyv archives
cargo run -p fefw-extractor -- extract --rom /path/to/extracted/romfs --out crates/fefw-assets/data
```

Use `--lang` to select a normalized language code such as `en` or `zh-TW`. Language codes
must be single path components, and `common` is reserved. Use `--out` to choose the output
root. The command writes each language archive directly to `<out>/<lang>/catalog.rkyv`.
If a later language fails, earlier exports stay in place.

### Catalog data release

```bash
# Fetch and install the published catalog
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

`data fetch` resolves an explicit `--tag` or `FEFW_DATA_RELEASE_TAG`. Without a tag it checks
the latest release. It looks through the first 30 list results when the latest release
request succeeds and that release lacks the asset. Authenticated downloads use the GitHub API
asset endpoint with `GITHUB_TOKEN`, `GH_TOKEN`, or `gh auth token`. Anonymous downloads use the
asset's browser URL. The command checks the detached `.sha256` when present and warns on its
absence. After checking staged files against the archive manifest, it renames any existing
directory aside and renames staging into place. It attempts to restore the previous directory
if the final rename fails.

The archive includes `manifest.json` with the archive layout version, generator, common catalog
format version, sorted language list, and a SHA-256 and byte length per file. Release requests
use the system `curl` binary. On a fresh checkout, `tools/fetch_data.sh` wraps the bootstrap
command `FEFW_DATA_BOOTSTRAP=1 cargo run -p fefw-extractor -- data fetch` to compile the
extractor before the catalog is installed.

`data verify --archive` checks paths and file bytes against the manifest inside the archive.
`data verify --data` builds a manifest from the current files and checks a second read against
it. Choose one option to set an explicit target. With neither option, `data verify` checks the
default installed directory. The `data` subcommands use `FEFW_DATA_DIR` as the default data
root when set and `crates/fefw-assets/data` otherwise.

### Field diagnostics

Reported extraction events carry a stage, reason, recovery action, and contextual detail such
as a path or identifier. `RUST_LOG` controls verbosity. The default `info` level shows the
summary and sampled examples. `debug` and `trace` show additional individual events.

```bash
RUST_LOG=fefw_extractor=debug cargo run -p fefw-extractor -- extract --rom /path/to/romfs
```

The final `extraction diagnostics summary` reports recorded `ignored`, `failed`, and `fallback`
totals, counts by `(severity, stage, reason)`, and up to 12 sampled examples per key. Each
example includes the chosen `action` and a concrete `detail`. A fatal extraction error adds
an `error` diagnostic and exits with nonzero status.
