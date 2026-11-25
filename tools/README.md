# Tools

`fetch_data.sh` prepares the catalog required by local Rust builds. CI fast checks and input
validation live in `tools/ci/`. UI automation, layout invariants, and performance budgets are
executed natively via pure Rust headless test suites (`cargo test -p fefw-ui`).

| Path | Purpose |
| --- | --- |
| `fetch_data.sh` | Bootstrap `crates/fefw-assets/data/` |
| `ci/ci.sh` | CI input validation and fast checks for GitHub Actions and local inspection |

## Prerequisites

Shell scripts require `bash`, `curl`, `jq`, `git`, `tar`, and either `sha256sum` or `shasum`.

## Catalog data

```bash
tools/fetch_data.sh          # FEFW_DATA_RELEASE_TAG selects the release
```

Fetch verifies the archive manifest and, when present, the detached SHA-256 sidecar. Rust builds
need both the common archive and a language archive; `crates/fefw-assets/build.rs` fails without
them.

CI pins catalog inputs in `.ci/config.json`; each platform verifies cached or downloaded
archives before extraction, and release jobs attach the original archive with a checksum.

## CI checks

`tools/ci/ci.sh config` prints and validates the shared inputs for local inspection.
GitHub Actions runs `fast`, which publishes the resolved catalog values as job outputs before its
platform jobs.

## UI Automation and Headless Verification

UI verification runs entirely natively in Rust without external display servers, probes, or OCR
dependencies:

```bash
# Run all headless UI workflows
cargo test -p fefw-ui --test headless_editor_workflows
cargo test -p fefw-ui --test headless_workspace_workflows

# Run responsive layout and multi-locale bounds contracts
cargo test -p fefw-ui --test headless_layout_and_locale

# Run virtualization node budget and paint starvation checks
cargo test -p fefw-ui --test headless_performance_and_budget
```

These suites inspect exact NSH layout tree coordinates, compute AABB bounding-box containment and
disjointness, verify responsive layouts across 800pt/1000pt/1280pt viewports, and assert that dense
tables maintain bounded active node counts.
