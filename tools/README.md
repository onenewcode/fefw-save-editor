# UI Verification Tools

The tools collect external desktop evidence for `fefw-ui` without instrumenting the
application. Their scope differs:

| Tool | Implemented evidence |
| --- | --- |
| `verify_ui.py` | Selected Linux/X11 scene observations with an explicit fixture, checked native commands, fresh captures, OCR assertions, and per-image heuristics |
| `run_agent.py` | Coordinate probe, mock/platform scaffolding, and screenshot heuristics; phase labels are not semantic assertions |

## Catalog data bootstrap

`crates/fefw-assets/data/` is generated catalog data and is not tracked by Git. It ships as the
`fefw-assets-data.tar.zst` GitHub Release asset, and `crates/fefw-assets/build.rs` fails every
build while it is missing. On a fresh checkout run:

```bash
tools/fetch_data.sh
```

The script sets `FEFW_DATA_BOOTSTRAP=1` for that one build so the fetch tool itself can compile,
then installs the verified catalog. Afterwards `cargo run -p fefw-extractor -- data fetch`
reinstalls it, `data pack` rebuilds the archive, and `data upload --tag <tag>` publishes it.

## Setup

Install the Python dependencies (Python 3.12 or later):

```bash
cd tools && uv sync
```

Native verification requires an X11 desktop session, `xdotool`, ImageMagick `import`,
and Tesseract with the requested OCR language. On Debian-derived systems the native
command dependencies are available as:

```bash
sudo apt-get install -y xdotool x11-utils imagemagick tesseract-ocr tesseract-ocr-eng
```

A headless session additionally needs Xvfb and an X11 window manager supporting window
activation. Xvfb alone does not provide that window-manager behavior. A display-less or
unsupported platform run remains unverified; `verify_ui.py` has no mock mode and never
substitutes a synthetic screenshot.

## Native navigation verification (`verify_ui.py`)

From the repository root, pass an explicitly prepared disposable game-directory fixture:

```bash
tools/.venv/bin/python tools/verify_ui.py \
  --fixture-dir /absolute/path/to/prepared-disposable-fixture \
  --app-bin target/debug/fefw-ui
```

There is no default save location or built-in game-save generator. Loaded-session
scenarios need a fixture the application can actually load. Arbitrary synthetic bytes
are useful for the tool's copy regressions, but are not evidence of a loaded native
workflow. The supplied fixture must stay unchanged while it is copied.

### Fixture and application isolation

Each invocation allocates a new retained `native-verify-*` directory under the output
root. The runner copies regular files and directories into its private `workspace`.
The exact root entry `Global` is skipped by name before any stat, open, or recursion,
whether it is a file, directory, link, or broken link. Nested `Global` and differently
spelled names are ordinary managed entries. Other symbolic links and special entries
fail preparation. Source and ancestor directories are opened with descriptor-relative
`O_NOFOLLOW`, as are copied entries; entry replacements with links are rejected. The
copy bounds each file read by its initially observed length, checks file identities
and directory listings, and rejects detected changes. It does not lock the source or
provide a filesystem snapshot.

The output directory cannot be inside the fixture source. The runner does not replace
or delete an existing fixture or previous run. Partial copies and artifacts are kept
after failure.

Welcome and loaded sessions each get a private `FEFW_APP_DIR`, `FEFW_BACKUP_DIR`, and
`config.json`, requesting `en-US` and Dark appearance. The loaded configuration points
to the copied workspace; welcome points to an explicitly absent path within the run.
Inherited application and backup paths are overridden. Other environment values,
including `HOME`, remain inherited. The runner terminates only its own child process;
this cleanup does not exercise the application's window-close or LeaveIntent flow.

### Native runner options

| Flag | Default | Meaning |
| --- | --- | --- |
| `--fixture-dir` | Required | Explicit disposable fixture directory; no symbolic links in its source path |
| `--app-bin` | Repository `target/debug/fefw-ui` | Existing executable to launch |
| `--output-dir` | Repository `target/test-reports` | Parent for a new retained run directory |
| `--scenario-plan` | Built-in eleven-scene plan | JSON plan selecting scenes, actions, and required OCR markers |
| `--window-title` | `FEFW Save Editor` | Window-title fragment matched together with the launched PID |
| `--timeout` | `8.0` | Window-discovery deadline in seconds, greater than 0 and at most 60 |
| `--settle` | `0.4` | Delay after each input and before capture, from 0 through 10 seconds |
| `--ocr-language` | `eng` | Installed Tesseract language identifier |
| `--language` | `en-US` | Isolated UI and catalog locale (`en-US`, `ja-JP`, `zh-CN`) |
| `--theme` | `Dark` | Isolated appearance mode (`System`, `Light`, `Dark`) |
| `--xdotool-path` | `None` | Explicit `xdotool` executable path; defaults to PATH lookup |
| `--import-path` | `None` | Explicit ImageMagick `import` executable path; defaults to PATH lookup |
| `--tesseract-path` | `None` | Explicit `tesseract` executable path; defaults to PATH lookup |
| `--tesseract-data` | `None` | Explicit `TESSDATA_PREFIX` directory |
| `--native-library-path` | `None` | Explicit native library directory, prepended to `LD_LIBRARY_PATH` |

The default plan attempts eleven canonical scenarios (`welcome`, `units_studio`,
`files_registry`, `pending_changes`, `history_catalog`, `recovery`, `convoy`,
`economy`, `supports`, `flags`, and `settings`). Its actions are navigation stimuli at
positions normalized from 1280 × 840 or matched via `click_text`. Layout changes can make coordinates miss their
intended controls. OCR expectations, actual capture results, and visual checks determine
success; the scene name and injection return alone do not.

A custom plan replaces the built-in scene list. For example, this checks only the
welcome markers and a subsequent Escape input on the same session:

```json
{
  "scenarios": [
    {
      "id": "welcome",
      "session": "welcome",
      "expect_text": ["No Save File Loaded", "Open Game Folder"],
      "actions": []
    },
    {
      "id": "welcome_after_escape",
      "session": "welcome",
      "expect_text": ["No Save File Loaded", "Open Game Folder"],
      "actions": [{"kind": "key", "value": "Escape"}]
    }
  ]
}
```

Scene IDs must be unique lowercase letters, digits, underscores, or hyphens. Sessions
are `welcome` or `loaded`; changing session stops the owned process and relaunches it
with that session's configuration. Subsequent scenes in the same session continue its
state. Supported actions include `click` with finite `x`/`y` ratios from 0 to 1,
`click_text` with OCR-located text targeting (`match`, `occurrence`, `offset_x`, `offset_y`),
`hover_text`, `focus_key`, `expect_text`, `forbid_text`, `wait_text`,
`key` with an xdotool key combination such as `ctrl+Return` or `Escape`,
`type` with a text `value`, `scroll`, and `write_workspace_file`.
Actions use subprocess argument lists or checked file operations, not shell commands. A scenario can change the
copied workspace if its supplied actions edit or save data.

All text fragments in `expect_text` must occur in the capture's OCR result after case
and whitespace normalization. Empty expectations cannot pass. OCR can miss text at a
particular size or font; inspect the capture and stored OCR output when diagnosing a
failed assertion. A marker match proves the observed fragment, not a domain mutation
or persistence outcome.

### Native results and artifacts

A scene passes only after checked native actions, a unique owned window, a fresh PNG
with matching dimensions, all five real per-image visual checks, all supplied OCR
markers, and a final check that the same owned window is alive at the same dimensions.
The runner stops at the first failed or unverified scene. Remaining scenes and
unselected default scenes are explicitly unverified.

| Exit | Meaning |
| --- | --- |
| `0` | Every selected scene passed and process cleanup completed without an observed error |
| `1` | Preparation or an attempted observation failed, including command errors, missing captures, wrong markers, visual failures, unexpected process exits, or forced cleanup kills |
| `2` | Required native capabilities or observable assertions were unavailable, leaving selected work unverified; argparse also uses 2 for invalid or missing CLI arguments |

An unexpected exit before cleanup fails even if the last scene's capture already
passed. Cleanup records termination requests, escalation to a forced kill, and the
observed return code separately. It never treats a previously crashed process as
successful runner termination.

The run directory contains:

- `report.json`: Overall and per-scene status, planned and attempted actions, native
  command arguments/results/output, window observations, binary SHA-256, environment
  paths, assertion results, oracle output, and explicitly unverified scope.
- `fixture.json`: Source/copy paths, copied relative filenames, lengths, SHA-256 values,
  and the root `Global` exclusion when present; written after successful preparation.
- `workspace/`: The copied fixture, retained with any changes made during the run.
- `app-welcome/` and `app-loaded/`: Session configuration, application state, and
  private `backups/` directories.
- `snapshots/<scene>.png` and `<scene>.ocr.txt`: Fresh captures and the OCR output for
  observations that reached those steps.
- `<session>-<scene>.process.log`: Child output for each launched session.

Reports contain absolute artifact paths. Failed steps can leave only partial artifacts;
startup failure before a run can be allocated, or inability to write the report itself,
is printed to stderr and cannot promise a report file. Identical decoded-pixel SHA-256
groups are diagnostic only. Distinct screenshots also cannot establish task completion.

A passed selected plan does not verify domain edits, persistence, recovery, IME,
keyboard-only completion, screen-reader behavior, window LeaveIntent, AAA contrast,
minimum-size or large-text layouts, theme/reduced-motion matrices, Windows/macOS, or the
complete 148-case design acceptance matrix. The visual oracle uses coarse image
heuristics, including a two-pixel contrast sample with a variance fallback; its labels
are not accessibility certification.

### Tool regressions

From the repository root:

```bash
tools/.venv/bin/python -m unittest discover -s tools/tests -p 'test_verify_ui.py'
```

These tests use only temporary synthetic fixture files, explicit test-double drivers,
synthetic images, and bounded harmless subprocesses. They cover fixture exclusions and
link races, isolation, error exits, observable assertions, actual per-image oracle
rejection, late process crashes, forced cleanup, and retained artifacts. They do not
launch `fefw-ui` and do not constitute native UI coverage.

## Coordinate probe (`run_agent.py`)

The older runner records coordinate actions and frames. Inspect their results before
treating a phase as verified. Its mock output does not demonstrate native rendering or
production interaction.

From `tools/`:

```bash
uv run python run_agent.py [--mode <mode>] [options]
```

### Probe modes

| Mode | Description | Typical use |
| --- | --- | --- |
| `full-audit` *(default)* | Ten coordinate action sequences and screenshots | Collect frames for manual outcome review |
| `visual-audit` | Geometry, pixel variation, two-pixel contrast, edges, and duplicate-frame heuristics | Flag screenshots for review; does not certify WCAG compliance |
| `self-test` | Window lookup, nonempty capture, and input-method success checks | Probe plumbing check; fallback methods can still satisfy it |
| `explore` | Random clicks and text input from a fixed action list (`--max-steps`) | Collect a trace; no semantic or crash-recovery assertions |

### Probe options

| Flag | Default | Description |
| --- | --- | --- |
| `--mode` | `full-audit` | Test execution mode |
| `--app-bin` | `../target/debug/fefw-ui` | Path to `fefw-ui` executable |
| `--max-steps` | `15` | Step count for `explore` mode |
| `--force-mock` | `false` | Use in-memory mock probe |
| `--output-report` | `None` | Custom JSON audit trace path |

The binary path must exist even for `visual-audit` and mock mode. `visual-audit` uses
existing `audit_*.png` files when present; when none exist, it runs `full-audit` first.
Existing frames have no revision/freshness check, so establish that they match the build
under review.

### Probe scope and isolation

The fixed coordinates assume a 1280 × 840 layout. Longer labels, a different locale,
additional slot controls, resizing, or a modal can redirect a click. The convoy phase
only clicks navigation, the history phase attempts one bulk action and Undo but no
Redo, and the settings phase attempts Light theme but no language switch. No phase
asserts its domain result.

Run input-driving modes with disposable save copies and explicit isolated
`FEFW_APP_DIR` and `FEFW_BACKUP_DIR` values. Set the private `config.json`'s
`last_game_folder` to the copied fixture; an inherited configuration can select a
previous workspace. The older runner does not create this isolation. Intended Save
and mutation clicks can write data when they reach those controls.

Confirm the adapter found the real target window and each capture shows the requested
state. Linux capture failure can produce a synthetic fallback frame; mock mode always
renders a synthetic interface. Windows currently enumerates windows but generates a
fixed-color image and does not inject input. macOS uses a fixed window ID and default
geometry, attempts capture with that ID, and does not inject input. Those adapters and
synthetic frames do not establish native workflow coverage. Pointer probe coverage also
does not replace keyboard and screen-reader tests.

### Probe exit status and artifacts

- `full-audit` writes its trace and exits 0 if the script completes. Its per-phase
  `PASSED` values are assigned without semantic assertions; visual findings do not
  cause a nonzero exit.
- `visual-audit` exits 0 only for aggregate `RATIONAL`, otherwise 1. A heuristic pass
  is not an accessibility or interaction pass.
- `self-test` and `explore` report plumbing/action outcomes, not complete application
  correctness.

The older probe writes `full_feature_audit.json`, `ui_rationality_report.json`, and
`snapshots/*.png` under `target/test-reports/`. Inspect content, clipping, state, and
provenance before using those frames as evidence. This usage document is a leaf and
contains the tools' commands, results, and limits without back-links to the testing
overview.
