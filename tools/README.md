# Tools

`fetch_data.sh` prepares the catalog required by local Rust builds. CI input validation and fast
checks live in `.github/ci/`. UI automation, layout invariants, and performance budgets are
executed natively via pure Rust headless test suites (`cargo test -p fefw-ui`).

| Path | Purpose |
| --- | --- |
| `fetch_data.sh` | Bootstrap `crates/fefw-assets/data/` |
| `ui-visual/` | Independent NSH 0.7 developer host and real-window interaction screenshots |

## Prerequisites

- `fetch_data.sh`: a POSIX shell, Rust/Cargo and `curl` for the extractor's release download.
- `.github/ci/ci.sh config`: Bash and `jq`.
- `.github/ci/ci.sh fast`: also Rustup/Cargo, Git and `actionlint` (unless `--skip-actionlint`).
- Native visual tooling: the matching desktop platform and NSH CLI; see its own README for
  platform setup. CI archive steps separately require tar and SHA-256 utilities.

## Catalog data

```bash
tools/fetch_data.sh          # FEFW_DATA_RELEASE_TAG selects the release
```

Fetch verifies the archive manifest and, when present, the detached SHA-256 sidecar. Rust builds
need both the common archive and a language archive; `crates/fefw-assets/build.rs` fails without
them.

CI pins catalog inputs in `.ci/config.json`; each platform verifies cached or downloaded
archives before extraction, and release jobs attach the original archive with a checksum.

To rebuild language catalogs from original resources, supply a verified, source-pinned
GameData layout profile and write to a separate directory:

```bash
cargo run -p fefw-extractor -- extract \
  --rom /path/to/romfs --profile /path/to/verified-profile.json --out /path/to/catalog-staging
```

The JSON profile defines descriptor/row/string regions, exact source SHA-256 values, native
record kinds, field-to-message bindings, and any kind/usage mapping or replacement order.
It is configuration; production catalogs remain `rkyv`. The extractor does not automatically
derive a profile from the dump. See the [extractor guide](../crates/fefw-extractor/README.md)
for inputs and the [architecture index](../docs/architecture/ARCHITECTURE.md) for the profile
contract and clearly marked synthetic example.

Extraction preserves source-backed identity and message evidence under the catalog contract.
It prepares all selected languages before per-language publication. Use independent staging;
publication and compatibility conditions are defined through the architecture index rather than
repeated in this command guide.

`extract` does not regenerate `common/common.rkyv`; copy compatible common data into the complete
staging tree and keep each current catalog's matching report before validating and packaging:

```bash
cargo run -p fefw-extractor -- data verify --data /path/to/catalog-staging
cargo run -p fefw-extractor -- data pack --data /path/to/catalog-staging --out /path/to/package
cargo run -p fefw-extractor -- data verify --archive /path/to/package/fefw-assets-data.tar.zst
```

Directory verification/packing and staged installation validate runtime catalogs and reports;
archive verification validates the bundle. The architecture index owns their precise validation
boundaries and compatibility conditions. These commands prepare local artifacts; publishing a
release and changing CI inputs are separate operations.

## CI checks

`.github/ci/ci.sh config` prints and validates the shared inputs for local inspection.
GitHub Actions runs `.github/ci/ci.sh fast --skip-actionlint`, which publishes the resolved catalog
values as job outputs before its platform jobs. CNB runs `.github/ci/ci.sh linux` and tag releases
run `.github/ci/ci.sh release --skip-actionlint`; both hosts share `fast`, `platform`, `catalog`
and `package`. `linux` and non-GitHub `release` runs additionally verify the declared MSRV.
Release packaging produces `fefw-editor-linux-x86_64.tar.gz` and
`fefw-assets-data.tar.zst`, each with a detached SHA-256 file. CNB reads its fixed catalog from the
`cnb_catalog.commit` asset; GitHub reads `catalog.repository` / `catalog.tag`.

## UI Automation and Headless Verification

UI verification runs entirely natively in Rust without external display servers, probes, or OCR
dependencies:

```bash
# Run all UI crate suites
cargo test -p fefw-ui

# Focus on layout, locale and virtual table regressions
cargo test -p fefw-ui --test headless_layout_and_locale --test headless_domain_tables

# Catalog preview, missing states and stable selection through translated sorting
cargo test -p fefw-ui --test headless_catalog_metadata --test headless_catalog_choice_identity

# Inspect the development-only shared control gallery
cargo run -p fefw-ui --example ui_gallery
cargo run -p fefw-ui --example ui_gallery -- --dark
```

The [testing guide](../docs/testing/README.md) owns the risk/evidence map and required workspace
gates. Geometry helpers and node budgets cover their stated panels and fixtures; they do not
replace native visual inspection.

## Native visual inspection during development

[`ui-visual/`](ui-visual/README.md) mounts the production Rust editor with disposable synthetic
workspaces, real version history, or an explicit copy of an existing save folder. Official
NSH 0.7 `nsh test --target macos|windows|linux` scripts operate native controls and save PNGs for
human or AI inspection. Run the target on its matching local desktop.

```bash
# NSH CLI and all nsh-* dependencies must be on 0.7.x.
nsh check tools/ui-visual
nsh test tools/ui-visual/tests/visual.test.tsx --target macos
nsh test tools/ui-visual/tests/interactive.test.tsx --target macos
nsh test tools/ui-visual/tests/preferences.test.tsx --target macos
```

Defaults are Simplified Chinese, the system appearance, and 1180×740; set
`FEFW_VISUAL_LANG`, `FEFW_VISUAL_THEME`, `FEFW_VISUAL_WIDTH`, and `FEFW_VISUAL_HEIGHT` to
inspect one other combination.

This tool has an independent Cargo workspace and lockfile. It is excluded from root Cargo
commands and CI; native screenshots are developer inspection artifacts, with no pixel baseline
or comparison gate. Its README lists setup, local platform requirements, and the optional
disposable real-save copy.
