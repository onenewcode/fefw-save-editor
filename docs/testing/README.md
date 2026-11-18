# Testing Architecture and Current Coverage

The project separates Rust behavior tests from optional external desktop observations.
`tools/verify_ui.py` provides bounded native navigation checks on Linux/X11, macOS, and
Windows with explicit fixtures and observable text assertions. It has no mock mode and no
synthetic-capture fallback: a scene passes only when the real window was captured and its
markers were read from that capture.

## 1. Verification tiers

| Tier | Scope | Execution | Evidence |
| --- | --- | --- | --- |
| Rust tests | Binary parsing, pointer/splice invariants, commands, mementos, aggregates, and headless UI workflows | Workspace unit and integration tests | Assertions over behaviors each test exercises |
| Native navigation verification | Selected scene markers, checked commands, window identity, fresh captures, and image heuristics | `tools/verify_ui.py` on Linux/X11, macOS, or Windows with a prepared disposable fixture | Per-scene assertions and native command results; unavailable or unattempted observations remain unverified |

Run the required repository checks on every change:

```bash
git diff --check
cargo test --workspace
cargo fmt --check
cargo clippy --all-targets -- -D warnings
```

### Manual fixture for screen review

The automated suites build a synthetic fixture in a temporary directory. To review the running
app screen by screen, export the same fixture and point an isolated app directory at it:

```bash
FEFW_EXPORT_UI_FIXTURE=/tmp/fefw-ui-fixture \
  cargo test -p fefw-ui --test ui_fixture_export
```

`docs/testing/ui-review.md` records the screen-by-screen review performed with that fixture.

### Real-save verification

`verify_ui.py` copies the supplied fixture into a private run directory and never writes to the
source. A real save folder is the highest-value fixture:

```bash
tools/.venv/bin/python tools/verify_ui.py \
  --fixture-dir "$HOME/Downloads/000" \
  --app-bin target/debug/fefw-ui
```

### Real-save UI smoke

A host save can also exercise the production UI through the headless harness:

```bash
FEFW_REAL_SAVE_DIR="$HOME/Downloads/000" \
  cargo test -p fefw-ui --test headless_editor_workflows \
  real_save_roster_flow_smoke -- --ignored --nocapture
```

The test copies only the `Auto` file into an isolated temporary workspace and loads it through
the app state. It does not modify the source save.

## 2. Native navigation verification

`tools/verify_ui.py` requires `--fixture-dir`; it has no implicit save directory and does not
generate a valid game-save fixture. Preparation copies regular files into a fresh run
directory. Root `Global` is excluded by its exact name before stat, open, or recursion,
regardless of entry type. The caller-supplied root is resolved once so platform prefixes such
as macOS `/var` and `/tmp` work; every descendant is still opened with descriptor-relative
`O_NOFOLLOW`, and other symbolic links or special entries fail preparation. The source fixture
must remain quiescent; file reads are bounded by their initially observed lengths, and detected
identity changes fail preparation. This copy is not a filesystem snapshot or a write lock on
another process.

Welcome and loaded sessions use separate `FEFW_APP_DIR` and `FEFW_BACKUP_DIR` paths inside the
run. Their explicit configurations request the selected language and appearance; the loaded
session points to the copied workspace, while welcome points to an absent path inside the same
run. The runner preserves all run artifacts after success or failure.

A scene passes only when its requested native commands complete, its capture is a new regular
image with the observed window dimensions, the per-image oracle passes all five required
checks, every supplied OCR marker is present, and the owned window is still alive with the same
identity and dimensions at the end. Window lookup must match the launched PID and title
uniquely; command errors, missing captures, marker mismatches, observed unexpected process
exits, and forced cleanup kills fail the run. Missing native prerequisites or a scene with no
observable markers remain `not_verified`.

The ten default scenes attempt welcome, units studio (`units_studio`), files registry
(`files_registry`), pending changes, history catalog (`history_catalog`), convoy,
economy, supports, flags, and settings navigation. A custom JSON plan selects its own markers
and actions. Their successful markers prove only that those fragments were observed. They do
not prove domain edits, persistence, recovery outcomes, main-window LeaveIntent, IME behavior,
accessibility, or completion of the 148-case design acceptance matrix. Matching or distinct
frame hashes are diagnostic data and cannot substitute for assertions.

`report.json` records absolute artifact paths, the binary and fixture hashes, the backend,
planned and attempted actions, OCR text, heuristic results, process output, native command
results, and unverified scope. Exit 0 means all selected observations passed; exit 1 means an
attempted check or preparation failed; exit 2 means evidence is unavailable or incomplete.
Stops and unselected default scenes remain explicit in the report.

The tool's regressions use synthetic files, image fixtures, and named test doubles; they never
launch `fefw-ui` and do not count as native workflow coverage:

```bash
tools/.venv/bin/python -m unittest discover -s tools/tests -p 'test_verify_ui.py'
```

## 3. Subsystem documents

- [Runner usage](../../tools/README.md): commands, options, isolation, exit status, and output
  artifacts.
- [Cross-Platform Driver](cross-platform-driver.md): one driver, three platform adapters, and
  what each client requires.
- [Visual Oracle](visual-oracle.md): implemented calculations, pass conditions, scoring,
  duplicate-frame checks, and their limitations.
- [UI review](ui-review.md): the screen-by-screen review, its findings, and their fixes.

Documentation links flow from this overview to these leaf documents. The leaves do not link
back to the overview or require a cycle of sibling documents to explain their own contracts.
