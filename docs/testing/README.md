# Testing Architecture and Current Coverage

The project separates Rust behavior tests from optional external desktop observations.
`tools/verify_ui.py` provides native navigation checks on Linux/X11 and macOS with explicit
fixtures and text assertions against real captures. A Windows adapter exists. Standard Windows
Python stops at the fixture preparation requirement before the app launches.

## 1. Verification tiers

| Tier | Scope | Execution | Evidence |
| --- | --- | --- | --- |
| Rust tests | Binary parsing, pointer/splice invariants, commands, mementos, aggregates, and headless UI workflows | Workspace unit and integration tests | Assertions over behaviors each test exercises |
| Native navigation verification | Selected scene markers, checked commands, window identity, fresh captures, and image heuristics | `tools/verify_ui.py` on Linux/X11 or macOS with a prepared disposable fixture | Per-scene assertions and native command results. Unavailable or unattempted observations remain unverified. |

Local workspace tests need no exported environment: every headless UI test starts its app on a
temporary application directory it owns, so the suite never touches the user's configuration.
`FEFW_APP_DIR` still overrides the directory for the production app. Run the required repository
checks on every change.

```bash
git diff --check
cargo test --workspace
cargo fmt --check
cargo clippy --all-targets -- -D warnings
```

The headless UI integration tests each start a full NSH engine and run in parallel. Each test
builds its app directory under `IsolatedApp::new`; `start_headless` writes it to `FEFW_APP_DIR`
under a lock, and the app resolves that variable once while its first frame mounts, keeping the
directory for its lifetime. The lock therefore covers one engine start, not one test, and no two
apps share configuration, history, or backups: `AppState` captures the directory in `new_in`, and
`OpenJob::new` receives it from the state instead of resolving it again.

Parallel execution alone is not enough to make an assertion deterministic. The harness's `press`,
`press_key`, `type_text`, `clear`, and `scroll` return once the input event is dispatched, while
the state it causes can land in a later batch: a test that reads `screen()` straight afterwards
races the engine and only passes when the runner happens to be fast enough. An assertion that
observes a reactive state therefore polls for it — `support::wait_selected`,
`support::wait_deselected`, and `Headless::wait_for_gone` — instead of reading the screen once.
The inline skill picker focuses its search field during the layout after it mounts and its key
handlers ignore keys until then, so `support::open_skill_picker` waits for the field and settles
the frame before a test types or presses arrow keys.

The reusable verification workflow first runs fast formatting, changed-line, workflow, and
offline verification-tool checks. It then prepares and shares one pinned catalog artifact.
After those jobs pass, Linux, macOS, and Windows run locked Clippy and
`cargo test --locked --workspace --all-targets` in parallel. Linux also runs
`cargo test --locked --workspace --doc`. A parallel Linux job runs locked workspace tests
with the MSRV read from `Cargo.toml`. The final `CI` job requires every job to succeed;
jobs skipped after an upstream failure cannot produce a passing result.

The version-tag release workflow calls the same verification workflow before building
binaries. Native packaging steps check archive integrity. The publisher requires all three
platform packages, the original catalog archive, and their four SHA-256 sidecars, then
checks every checksum and the pinned catalog digest before uploading assets.

### Manual fixture for screen review

The automated suites build a synthetic fixture in a temporary directory. To review the running
app screen by screen, export the same fixture to a fresh directory.

```bash
fixture_dir="$(mktemp -d)"
FEFW_EXPORT_UI_FIXTURE="$fixture_dir" \
  cargo test -p fefw-ui --test ui_fixture_export
```

Use the exported directory with an isolated app configuration or as the verifier's `--fixture-dir`.
See [Native navigation verification](../../tools/README.md#native-navigation-verification).

### Real-save verification

`verify_ui.py` copies an explicitly supplied real save folder into a private run directory and
starts the app on that copy. For example, pass a path to a disposable copy of a real save.

```bash
tools/.venv/bin/python tools/verify_ui.py \
  --fixture-dir /path/to/disposable-save-copy \
  --app-bin target/debug/fefw-ui
```

### Real-save UI smoke

A host save can also exercise the production UI through the headless harness. Set the directory
explicitly when enabling this ignored test.

```bash
FEFW_REAL_SAVE_DIR=/path/to/disposable-save-copy \
  cargo test -p fefw-ui --test headless_editor_workflows \
  real_save_roster_flow_smoke -- --ignored --nocapture
```

The test copies only `Auto` into an isolated temporary workspace and loads it through app state.
With `FEFW_REAL_SAVE_DIR` unset, it looks in `~/Downloads/000`. A missing `Auto` prints a skip
message and returns success without exercising the workflow.

## 2. Native navigation verification

`tools/verify_ui.py` requires a prepared `--fixture-dir`. Preparation copies regular files into
a fresh run directory and excludes the exact root entry `Global` before stat, open, or recursion.
Resolving the source root for copying allows aliases in ancestor paths such as macOS `/var` and
`/tmp`. A symbolic link as the final component can pass copying but fails the integrity recheck,
which uses the original path. Descendant links and special entries fail preparation. Keep the
source quiescent. The descriptor-relative copy bounds each read to the initial file length and
fails on detected identity changes.

Each session, language, and theme combination has private `FEFW_APP_DIR` and `FEFW_BACKUP_DIR`
paths inside the run. The loaded session points to the copied workspace. Welcome points to an
absent path inside the same run. The runner retains its report, captures, and process logs after
success or failure.

A scene passes only when its requested native commands complete, its capture is a new regular
image with the observed window dimensions, the per-image oracle passes all five required
checks, every supplied OCR marker is present, and the owned window is still alive with the same
identity and dimensions at the end. Window lookup must match the launched PID and title
uniquely; command errors, missing captures, marker mismatches, observed unexpected process
exits, and forced cleanup kills fail the run. Missing native prerequisites or a scene with no
observable markers remain `not_verified`.

The ten default scenes attempt welcome, units studio (`units_studio`), files registry
(`files_registry`), pending changes, history catalog (`history_catalog`), convoy, economy,
supports, flags, and settings navigation. They use `en-US`, `Dark`, and `eng`. A custom JSON plan
selects its own markers and actions and must declare a nonempty `required_functions` mapping
whose IDs match the union of scene `covers` lists. Successful markers establish that fragments
were observed in the capture. Domain edits, persistence, recovery, main-window LeaveIntent, IME,
and accessibility require their own assertions. Frame hashes are diagnostic data.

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

Documentation links flow from this overview to these leaf documents. The leaves do not link
back to the overview or require a cycle of sibling documents to explain their own contracts.

## Workspace toolbar coverage

The headless workspace suite checks direct slot selection, retention of the departing slot's
draft, keyboard selection/dismissal, read-only inspection, remembered editor sections, and
cancelling or failing a confirmed directory change. The editor
suite checks all-slot draft review and directory save/discard scope. The layout suite checks
that both command bands fit the supported 800pt, 1000pt and 1280pt windows. Native verification
uses the current pane headings; the toolbar's only filled command is Save All.
