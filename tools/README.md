# Tools

The catalog bootstrap script prepares game data required for local Rust builds. The Python tools
provide optional desktop UI verification and offline regression tests.

| Path | Purpose |
| --- | --- |
| `verify_ui.py` | Native navigation verification on Linux/X11 and macOS. The Windows adapter is blocked by fixture preparation on standard Windows Python. |
| `ui_verification/` | Driver, platform adapters, OCR, visual oracle, fixture isolation, reporting |
| `tests/` | Regression tests for the verification package (never launch the app) |
| `fetch_data.sh` | Bootstrap `crates/fefw-assets/data/` from a GitHub Release asset |
| `ci.py` | Validate shared CI inputs and run native CNB verification |
| `sync_main.py` | Main-only bidirectional fast-forward sync with retained Git objects and freeze-on-rewrite |

## Setup

The verifier requires Python 3.12 or later. Install its Python dependencies with `uv`.

```bash
cd tools && uv sync
```

Native verification needs Tesseract plus the client-specific tools listed in
[Cross-Platform Driver](../docs/testing/cross-platform-driver.md):

- Linux/X11: `xdotool`, ImageMagick `import`, `tesseract`, and `DISPLAY`.
- macOS: `swiftc` (Xcode Command Line Tools), `screencapture`, and `tesseract`. The Swift probe
  checks Accessibility trust before launch. Screen Recording access is separate and can affect
  window discovery or capture later in the run.
- Windows: the adapter uses `powershell` and `tesseract`. Standard Windows Python lacks the
  descriptor-relative `O_NOFOLLOW` support needed for fixture preparation. The run returns
  `not_verified` before launching the app or checking the adapter's tools.

When preflight identifies an unavailable capability, it reports the requirement and exits 2.
Failures while executing a tool or capturing the window can exit 1. The CLI uses native capture;
the Python regressions supply their own test doubles.

## Catalog data bootstrap

`crates/fefw-assets/data/` comes from a release asset. The default command selects a release
carrying the catalog. Use `--tag data-v1` to pin that tag, or set `FEFW_DATA_RELEASE_TAG` when
running without `--tag`.

```bash
tools/fetch_data.sh
```

The script invokes the Rust extractor, which uses `curl` for downloads and Rust libraries for
tar and Zstandard. It reads `GITHUB_TOKEN`, then `GH_TOKEN`, then `gh auth token`. Fetch verifies
the archive manifest and checks the detached SHA-256 when the release provides one. Rust builds
require the common archive and a language archive.

CI pins catalog inputs in `.ci/config.json`; normal verification and release jobs use
the current stable compiler. Each platform verifies cached or downloaded archives before
extraction. Release jobs retain that data and attach the original archive and checksum.

## CNB and main synchronization

See [CNB setup and recovery](../docs/development/cnb.md) for repository setup, App/token
credentials, native Windows/Mac nodes, initialization, and frozen-state recovery. The scripts
do not provision repositories or write credentials.
Use the official `cnb` CLI for remote repository administration, build triggering, and
status/log checks; the guide includes the exact commands and the OAuth scope limitation
on repository creation. Git remains responsible for transferring commits.

The new tools use Python 3.12's standard library. Synchronization regressions use temporary
local Git repositories; they never contact GitHub or CNB:

```bash
python3 -m unittest discover -s tools/tests -p 'test_ci*.py'
```

`python3 tools/ci.py config` validates shared inputs. CNB invokes `linux` for full Linux
verification plus MSRV, or `platform --expected-host <triple>` on native Windows/Mac hosts.
These commands install Rust and fetch the pinned catalog if absent. A corrupt cache fails
before extraction.
CNB uses its temporary build token to read the pinned same-repository commit attachment.
Outside CNB, private GitHub release assets use `FEFW_CATALOG_TOKEN` (or
`GH_TOKEN`/`GITHUB_TOKEN`) through the release-asset API.

## Native navigation verification

From the repository root, export a synthetic save to a fresh directory. Then pass that directory
and an existing UI binary to the verifier.

```bash
fixture_dir="$(mktemp -d)"
FEFW_EXPORT_UI_FIXTURE="$fixture_dir" \
  cargo test -p fefw-ui --test ui_fixture_export
tools/.venv/bin/python tools/verify_ui.py \
  --fixture-dir "$fixture_dir" \
  --app-bin target/debug/fefw-ui
```

An explicitly chosen real save folder can also serve as the fixture if it meets the copy
requirements below. The runner launches the app against the private copy.

### Fixture and application isolation

Each invocation allocates a new retained `native-verify-*` directory under the output root and
copies regular files and directories into its private `workspace`. The exact root entry `Global`
is skipped by name before any stat, open, or recursion. The copy resolves the root, so ancestor
aliases such as macOS `/var` and `/tmp` work. Pass a real directory as the final path component.
A symbolic link in that position can pass the copy and then fail the final integrity check,
which uses the original path spelling. Descendant links and special entries fail preparation.
The copy uses descriptor-relative `O_NOFOLLOW`, bounds file reads to their initial length, and
fails on detected identity changes. Keep the source quiescent during the run.

Each session, language, and theme combination gets a private `FEFW_APP_DIR`, `FEFW_BACKUP_DIR`,
and `config.json`. The loaded configuration points to the copied workspace. Welcome points to an
absent path inside the run. A `fresh_launch` restarts the app with the same configuration and
workspace for that combination. The runner overrides inherited application and backup paths and
terminates only its own child. Testing window close or LeaveIntent requires a separate workflow.

### Options

| Flag | Default | Meaning |
| --- | --- | --- |
| `--fixture-dir` | Required | Fixture directory to copy; the source is never modified |
| `--app-bin` | `target/debug/fefw-ui` | Existing executable to launch |
| `--cli-bin` | `target/debug/fefw-editor` | Production CLI used for `history.redb` assertions (`history_versions_min` / `history_version_delta_min`) |
| `--output-dir` | `target/test-reports` | Parent for a new retained run directory |
| `--scenario-plan` | Built-in ten-scene plan | JSON plan with scenes, actions, OCR markers, and a `required_functions` mapping |
| `--window-title` | `FEFW Save Editor` | Title fragment matched together with the launched PID |
| `--timeout` | `8.0` | Window-discovery timeout in seconds, greater than 0 and at most 60 |
| `--settle` | `0.4` | Delay after actions and before final capture (0–10 seconds) |
| `--ocr-language` | `eng` | Custom-plan default Tesseract language expression |
| `--language` | `en-US` | Custom-plan default UI and catalog locale (`en-US`, `ja-JP`, `zh-CN`) |
| `--theme` | `Dark` | Custom-plan default appearance (`System`, `Light`, `Dark`) |
| `--xdotool-path` | PATH lookup | Explicit `xdotool` executable |
| `--import-path` | PATH lookup | Explicit ImageMagick `import` executable |
| `--screencapture-path` | PATH lookup | Explicit macOS `screencapture` executable |
| `--swiftc-path` | PATH lookup | Explicit Swift compiler for the macOS probe |
| `--powershell-path` | PATH lookup | Explicit Windows PowerShell executable |
| `--tesseract-path` | PATH lookup | Explicit Tesseract executable |
| `--tesseract-data` | None | Explicit Tesseract `TESSDATA_PREFIX` directory |
| `--native-library-path` | None | Directory prepended to `LD_LIBRARY_PATH` for the **native helper tools** (OCR and window probes), not for the application under test |

Default app and output paths are relative to the repository root. Explicit relative paths are
interpreted from the calling directory. The built-in plan uses the requested `--language`, `--theme`,
and `--ocr-language`. A custom scenario can override them; when its locale differs from `--language`,
the default OCR expression follows that locale (`eng`, `jpn+eng`, or `chi_sim+eng`).

A custom plan requires a nonempty `scenarios` array and a nonempty `required_functions` mapping
from identifiers to descriptions. The union of scene `covers` IDs must match the mapping keys.
Navigation and visual checks verify the observed scene; a `covers` entry is reported as passed only
when its scenario also passes a filesystem assertion. To verify a scene, supply nonempty
`expect_text` markers. A plan can also declare `forbidden_functions` with localized labels and
refer to them using scene `forbids` IDs.

### Results

`report.json` records the backend, artifact paths, binary and fixture hashes, planned and attempted
actions, OCR and heuristic results, native command results, and unverified scope. Captures and OCR
text are kept in `snapshots/`. App stdout and stderr go to `<configuration-key>-<scene>.process.log`
in the run directory. `fixture.json` describes the copy and the skipped root entries.

Exit 0 means every selected observation passed. Exit 1 means an attempted preparation, check, or
cleanup failed. Exit 2 means required evidence was unavailable or incomplete. Unselected scenes
and unavailable capabilities stay explicit in the report. CLI usage errors also exit 2. Usage
errors and rejections before run allocation, such as an output path inside the fixture, have
only command-line output.

Successful markers prove only that those fragments were observed in a real capture. They do not
prove domain edits, persistence, recovery outcomes, IME or screen-reader behavior, window
LeaveIntent, AAA contrast, minimum-size or large-text layouts, or the complete design acceptance
matrix.

### Tool regressions

```bash
uv run --project tools --locked python -m unittest discover -s tools/tests -p 'test_*.py'
```

These headless tests use temporary files, synthetic images, and test doubles. They never launch
`fefw-ui` and do not need a display server. CI runs them in a dedicated Linux job with `DISPLAY`
unset.
