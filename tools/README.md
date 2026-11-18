# Tools

Python helpers for catalog bootstrap and native UI verification. Everything here is optional
for building the app; the required repository checks are Rust-only.

| Path | Purpose |
| --- | --- |
| `verify_ui.py` | Native navigation verification on Linux/X11, macOS, and Windows |
| `ui_verification/` | Driver, platform adapters, OCR, visual oracle, fixture isolation, reporting |
| `tests/` | Regression tests for the verification package (never launch the app) |
| `fetch_data.sh` | Bootstrap `crates/fefw-assets/data/` from the `data-v1` release asset |

## Setup

```bash
cd tools && uv sync
```

Native verification needs Tesseract plus the client-specific tools listed in
[Cross-Platform Driver](../docs/testing/cross-platform-driver.md):

- Linux/X11: `xdotool`, ImageMagick `import`, `tesseract`, and `DISPLAY`.
- macOS: `swiftc` (Xcode Command Line Tools), `screencapture`, `tesseract`, and Accessibility
  permission for the process that runs `verify_ui.py`.
- Windows: `powershell` and `tesseract`.

Missing prerequisites produce exit 2 with the concrete requirement; there is no mock mode and
no synthetic screenshot fallback.

## Catalog data bootstrap

`crates/fefw-assets/data/` is never committed. Fetch the pinned `data-v1` release asset and
verify its checksum:

```bash
tools/fetch_data.sh
```

The script needs `curl`, `tar`, `zstd`, and either `gh` authentication or `GITHUB_TOKEN`.
`cargo` builds fail with an explicit error while the data directory is missing.

## Native navigation verification

From the repository root, pass an explicit fixture and the binary to launch:

```bash
tools/.venv/bin/python tools/verify_ui.py \
  --fixture-dir "$HOME/Downloads/000" \
  --app-bin target/debug/fefw-ui
```

Any real save folder works as a fixture. The runner copies it into a private run directory and
never writes to the source. The synthetic review fixture is also accepted:

```bash
FEFW_EXPORT_UI_FIXTURE=/tmp/fefw-ui-fixture \
  cargo test -p fefw-ui --test ui_fixture_export
tools/.venv/bin/python tools/verify_ui.py --fixture-dir /tmp/fefw-ui-fixture
```

### Fixture and application isolation

Each invocation allocates a new retained `native-verify-*` directory under the output root and
copies regular files and directories into its private `workspace`. The exact root entry `Global`
is skipped by name before any stat, open, or recursion. The caller-supplied root is resolved once
so platform prefixes such as macOS `/var` and `/tmp` work; every descendant is opened with
descriptor-relative `O_NOFOLLOW`, and other symbolic links or special entries fail preparation.
Reads are bounded by the initially observed length and identity changes fail preparation. The
copy is not a filesystem snapshot or a lock on another process.

Welcome and loaded sessions each get a private `FEFW_APP_DIR`, `FEFW_BACKUP_DIR`, and
`config.json`. The loaded configuration points to the copied workspace; welcome points to an
explicitly absent path inside the run. Inherited application and backup paths are overridden.
The runner terminates only its own child process; this cleanup does not exercise the
application's window-close or LeaveIntent flow.

### Options

| Flag | Default | Meaning |
| --- | --- | --- |
| `--fixture-dir` | Required | Fixture directory to copy; the source is never modified |
| `--app-bin` | `target/debug/fefw-ui` | Existing executable to launch |
| `--output-dir` | `target/test-reports` | Parent for a new retained run directory |
| `--scenario-plan` | Built-in eleven-scene plan | JSON plan selecting scenes, actions, and OCR markers |
| `--window-title` | `FEFW Save Editor` | Title fragment matched together with the launched PID |
| `--timeout` | `8.0` | Window-discovery deadline in seconds (0–60) |
| `--settle` | `0.4` | Delay after each input and before capture (0–10) |
| `--ocr-language` | `eng` | Installed Tesseract language identifier |
| `--language` | `en-US` | Isolated UI and catalog locale (`en-US`, `ja-JP`, `zh-CN`) |
| `--theme` | `Dark` | Isolated appearance mode (`System`, `Light`, `Dark`) |
| `--xdotool-path` | PATH lookup | Explicit `xdotool` executable |
| `--import-path` | PATH lookup | Explicit ImageMagick `import` executable |
| `--screencapture-path` | PATH lookup | Explicit macOS `screencapture` executable |
| `--swiftc-path` | PATH lookup | Explicit Swift compiler for the macOS probe |
| `--powershell-path` | PATH lookup | Explicit Windows PowerShell executable |
| `--tesseract-path` | PATH lookup | Explicit Tesseract executable |
| `--tesseract-data` | None | Explicit Tesseract `TESSDATA_PREFIX` directory |
| `--native-library-path` | None | Extra native library directory for the launched app |

### Results

`report.json` records the backend, absolute artifact paths, binary and fixture hashes, planned
and attempted actions, OCR text, heuristic results, process output, native command results, and
unverified scope. Captures and OCR text are kept in `snapshots/`; process logs in `logs/`.

Exit 0 means every selected observation passed; exit 1 means an attempted check or preparation
failed; exit 2 means evidence is unavailable or incomplete. Unselected scenes and unavailable
capabilities stay explicit in the report.

Successful markers prove only that those fragments were observed in a real capture. They do not
prove domain edits, persistence, recovery outcomes, IME or screen-reader behavior, window
LeaveIntent, AAA contrast, minimum-size or large-text layouts, or the complete design acceptance
matrix.

### Tool regressions

```bash
tools/.venv/bin/python -m unittest discover -s tools/tests -p 'test_verify_ui.py'
```

The tests use temporary synthetic files, explicit test-double drivers, and synthetic images.
They never launch `fefw-ui` and are not native UI coverage.
