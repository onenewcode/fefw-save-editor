# Tools

`fetch_data.sh` prepares the catalog required by local Rust builds. The root tools provide
optional native UI verification; CI and repository synchronization live in `tools/ci/`.

| Path | Purpose |
| --- | --- |
| `verify_ui.py` | Native navigation verification on Linux/X11 and macOS |
| `ui_verification/` | Driver, adapters, OCR, visual oracle, fixtures, reporting |
| `tests/` | Headless regressions for the UI verifier |
| `ci/tests/` | Headless regressions for GitHub/CNB main synchronization |
| `fetch_data.sh` | Bootstrap `crates/fefw-assets/data/` |
| `ci/ci.py` | Shared CI input validation, fast checks, and CNB Linux verification |
| `ci/sync_main.py` | GitHub-main-to-CNB fast-forward mirror with retained history and freeze-on-rewrite |

## Setup

Python 3.12 or later, installed with `uv`:

```bash
cd tools && uv sync
```

Native verification also needs `tesseract` and the platform tools: `xdotool` and ImageMagick
`import` on Linux/X11, `swiftc` and `screencapture` on macOS, `powershell` on Windows. Standard
Windows Python lacks the descriptor-relative `O_NOFOLLOW` support that fixture preparation needs,
so a Windows run reports `not_verified` before launching the app.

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

CI structure and local commands are summarized in [development CI](../docs/development/ci.md).
GitHub is authoritative; the sync controller reads its `main` and writes only the CNB mirror.
Setup, credentials, and frozen-state recovery are documented in
[main synchronization](../docs/architecture/main-sync.md). These scripts never provision
repositories or write credentials. Use the official `cnb` CLI for repository administration,
builds, and logs; Git transfers commits.

`python3 tools/ci/ci.py config` validates shared inputs. GitHub Actions calls `fast` and `tools`
before its platform jobs. CNB runs `fast` followed by `linux` on mirrored `main`, so Linux tests
cannot start after a failed fast check. The shared script fetches the pinned catalog when absent
and rejects a corrupt cache before extraction. CNB reads the pinned same-repository commit
attachment with its build token; outside CNB, private release assets use `FEFW_CATALOG_TOKEN`
(or `GH_TOKEN`/`GITHUB_TOKEN`).

Sync regressions run on temporary local repositories and never contact GitHub or CNB:

```bash
python3 -m unittest discover -s tools/ci/tests -p 'test_*.py'
```

## Native verification

Export a synthetic save to a fresh directory, then point the verifier at it and at an existing
binary:

```bash
fixture_dir="$(mktemp -d)"
FEFW_EXPORT_UI_FIXTURE="$fixture_dir" \
  cargo test -p fefw-ui --test ui_fixture_export
tools/.venv/bin/python tools/verify_ui.py \
  --fixture-dir "$fixture_dir" \
  --app-bin target/debug/fefw-ui
```

Each run keeps a `native-verify-*` directory with a private workspace copy and one configuration
per session, language, and theme. The copy skips the exact root `Global` entry, rejects
descendant links and special files, bounds reads to their initial length, and fails on identity
changes; keep the source quiescent. The runner overrides inherited application paths and
terminates only its own child.

| Flag | Default | Meaning |
| --- | --- | --- |
| `--fixture-dir` | Required | Fixture directory to copy |
| `--app-bin` | `target/debug/fefw-ui` | Application binary to launch |
| `--cli-bin` | `target/debug/fefw-editor` | CLI used for `history.redb` assertions |
| `--output-dir` | `target/test-reports` | Parent for the retained run directory |
| `--scenario-plan` | Built-in ten-scene plan | Custom JSON plan |
| `--window-title` | `FEFW Save Editor` | Title fragment matched with the launched PID |
| `--timeout` | `8.0` | Window-discovery timeout, 0–60 seconds |
| `--settle` | `0.4` | Delay before the final capture, 0–10 seconds |
| `--ocr-language` | `eng` | Custom-plan OCR language expression |
| `--language` | `en-US` | Custom-plan locale (`en-US`, `ja-JP`, `zh-CN`) |
| `--theme` | `Dark` | Custom-plan appearance (`System`, `Light`, `Dark`) |
| `--xdotool-path` | PATH lookup | Explicit `xdotool` |
| `--import-path` | PATH lookup | Explicit ImageMagick `import` |
| `--screencapture-path` | PATH lookup | Explicit macOS `screencapture` |
| `--swiftc-path` | PATH lookup | Explicit Swift compiler |
| `--powershell-path` | PATH lookup | Explicit PowerShell |
| `--tesseract-path` | PATH lookup | Explicit `tesseract` |
| `--tesseract-data` | None | Explicit `TESSDATA_PREFIX` |
| `--native-library-path` | None | Prepended to `LD_LIBRARY_PATH` for helper tools only |

A custom plan needs a nonempty `scenarios` array and a `required_functions` mapping whose keys
match the union of scene `covers` IDs. A `covers` entry counts as passed only when its scenario
also passes a filesystem assertion. Scenes verify through nonempty `expect_text` markers; scenes
may also name `forbidden_functions` through `forbids` IDs.

`report.json` records the backend, artifact paths, hashes, actions, OCR and heuristic results, and
unverified scope; captures live in `snapshots/`, process output in
`<configuration-key>-<scene>.process.log`, and the copy manifest in `fixture.json`. Exit 0 means
every selected observation passed, 1 an attempted preparation, check, or cleanup failed, and 2
required evidence was unavailable or incomplete. Markers prove only that fragments appeared in a
real capture.

## Regressions

```bash
uv run --project tools --locked python -m unittest discover -s tools/tests -p 'test_*.py'
```

These tests use temporary files, synthetic images, and test doubles. They never launch `fefw-ui`,
need no display server, and also run one group at a time with `-p 'test_fixture.py'`. CI runs them
on Linux with `DISPLAY` unset.

`ui_verification/` groups planning (`scenario_*`, `models`), evidence (`observation`,
`scenario_assertions`, `visual_oracle`), drivers (`driver`, `adapter_*`, `native_*`), data safety
(`fixture`, `filesystem`), and run/report (`runner`, `runner_reporting`). `tests/` mirrors those
areas, with doubles in `harnesses.py`, `process_harnesses.py`, and `orchestration_base.py`.
Modules stay under 400 lines and the first-party import graph stays acyclic; `test_structure.py`
enforces both.

Python sources are formatted with `ruff`; CI rejects unformatted files and unsorted imports.
