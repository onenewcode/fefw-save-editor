# Tools

`fetch_data.sh` prepares the catalog required by local Rust builds. CI and repository
synchronization live in `tools/ci/`. UI automation, layout invariants, and performance budgets are
executed natively via pure Rust headless test suites (`cargo test -p fefw-ui`).

| Path | Purpose |
| --- | --- |
| `fetch_data.sh` | Bootstrap `crates/fefw-assets/data/` |
| `ci/ci.py` | Shared CI input validation, fast checks, and CNB Linux verification |
| `ci/sync_main.py` | GitHub-main-to-CNB fast-forward mirror with retained history and freeze-on-rewrite |
| `ci/tests/` | Headless regressions for GitHub/CNB main synchronization |

## Setup

Python 3.12 or later, installed with `uv`:

```bash
cd tools && uv sync
```

## Catalog data

```bash
tools/fetch_data.sh          # FEFW_DATA_RELEASE_TAG selects the release
```

Fetch verifies the archive manifest and, when present, the detached SHA-256 sidecar. Rust builds
need both the common archive and a language archive; `crates/fefw-assets/build.rs` fails without
them.

CI pins catalog inputs in `.ci/config.json`; each platform verifies cached or downloaded
archives before extraction, and release jobs attach the original archive with a checksum.

## CNB and main synchronization

GitHub is authoritative; the sync controller reads its `main` and writes only the CNB mirror.
These scripts never provision repositories or write credentials. Use the official `cnb` CLI for
repository administration, builds, and logs; Git transfers commits.

`python3 tools/ci/ci.py config` prints and validates the shared inputs for local inspection.
GitHub Actions runs `fast`, which publishes the resolved catalog values as job outputs before its
platform jobs. CNB runs `fast` followed by `linux` on mirrored `main`, so Linux tests cannot start
after a failed fast check. The shared script fetches the pinned catalog when absent and rejects a
corrupt cache before extraction. CNB reads the pinned same-repository commit attachment with its
build token; outside CNB, private release assets use `FEFW_CATALOG_TOKEN` (or
`GH_TOKEN`/`GITHUB_TOKEN`).

Sync regressions run on temporary local repositories and never contact GitHub or CNB:

```bash
python3 -m unittest discover -s tools/ci/tests -p 'test_*.py'
```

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
