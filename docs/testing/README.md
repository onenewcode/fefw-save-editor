# Testing Architecture and Current Coverage

The project separates Rust behavior tests from optional external desktop observations.
`tools/verify_ui.py` provides bounded Linux/X11 navigation checks with explicit fixtures
and observable text assertions. The older `tools/run_agent.py` probe has broader
platform scaffolding, but its phase labels do not establish verified feature coverage.

## 1. Verification tiers

| Tier | Scope | Execution | Evidence |
| --- | --- | --- | --- |
| Rust tests | Binary parsing, pointer/splice invariants, commands, mementos, and aggregates | Workspace unit and integration tests | Assertions over behaviors each test exercises |
| Native navigation verification | Selected scene markers, checked commands, window identity, fresh captures, and image heuristics | `tools/verify_ui.py` on Linux/X11 with a prepared disposable fixture | Per-scene assertions and native command results; unavailable or unattempted observations remain unverified |
| Presentation probe | Process launch, attempted window discovery/input, and screenshots | Python platform adapters or an explicit mock driver; capabilities vary | Frames and action traces requiring inspection of actual native effects |

The older probe's Linux/X11 adapter has native capture and input paths with fallback behavior. Windows currently
enumerates windows but generates a synthetic image and does not inject input. macOS
uses a fixed window ID and default geometry, attempts capture with that ID, and does not
inject input. These two adapters do not establish native UI workflow coverage.

Run the required repository checks on every change:

```bash
git diff --check
cargo test --workspace
cargo fmt --check
cargo clippy --all-targets -- -D warnings
```

### Manual fixture for screen review

The automated suites build their fixture in a temporary directory. To review the running app
screen by screen, export the same fixture and point an isolated app directory at it:

```bash
FEFW_EXPORT_UI_FIXTURE=/tmp/fefw-ui-fixture \
  cargo test -p fefw-ui --test ui_fixture_export
```

`docs/testing/ui-review.md` records the screen-by-screen review performed with that fixture,
including the environment limits (the Linux/X11 verifier cannot run on macOS) and the
findings that are still open.

### Real-save UI smoke

A host save can exercise the production UI without changing the default test fixture:

```bash
FEFW_REAL_SAVE_DIR="$HOME/Downloads/000" \
  cargo test -p fefw-ui --test headless_editor_workflows \
  real_save_roster_flow_smoke -- --ignored --nocapture
```

The test copies only the `Auto` file into an isolated temporary workspace, loads it through
the production app, reads and logs the real roster count (asserting it is non-zero), asserts row selection, exercises
Down/PageUp/PageDown over real records, opens/closes the read-only Advanced Info layer,
opens and cancels the creation dialog, then selects the first record again, sets Level to
42, saves, waits for version #2, re-reads the copied save to assert the stored level; it
then multi-selects the next two records, batch-sets Level 43, saves version #3, re-reads
42/43/43, and compares the source bytes before/after. The source save is never written. It is `#[ignore]`d by default; when the directory or `Auto` file is
absent it prints a skip and returns. This is a Rust/headless workflow check, not a native
screenshot, appearance, input-method (IME), or screen-reader check.

UI probe runs are optional and independent of these checks. Native screenshots validate
appearance only for their actual binary, content, theme, and window size. Rust headless
tests assert layout geometry directly where a test measures it (for example the
multi-select chrome text bounds), but they do not verify the production renderer's appearance;
mock screenshots do not verify the production renderer either.

## 2. Existing presentation probe model

- The production application has no probe-specific hooks or IPC server. Platform
  adapters operate outside the process, with the capability limits above.
- Current scripted coverage uses pointer coordinates and text injection. This is a
  limitation of the probe, not a requirement that the app reject keyboard interaction.
  Complete keyboard and screen-reader workflows require separate verification.
- Coordinates are normalized from a 1280 × 840 layout assumption. Different languages,
  slot counts, window sizes, modal state, or layout changes can redirect a click to the
  wrong control.
- An input method reporting success may reflect an injection attempt, a fallback, or a
  placeholder response; it does not establish that the intended control acted.
- The visual oracle applies image heuristics. It is not a WCAG AAA, semantic layout, or
  frame-scheduling conformance test.

## 3. What the ten-phase script actually attempts

`tools/run_agent.py::run_full_feature_audit` records each sequence and captures a frame.
`execute_phase` assigns `status: PASSED` without asserting the intended semantic result.
The following lists current stimuli, not verified feature coverage.

| Phase | Intended region | Current coordinate actions | Not asserted by the phase |
| --- | --- | --- | --- |
| 01 | Workbench session | Click near toolbar branding | Loaded save identity or file path |
| 02 | Slot navigation | Click assumed next-slot position | Active slot changed |
| 03 | Units | Click assumed previous-slot and second-roster-row positions | Attribute editing, correct selection, or dirty state |
| 04 | Convoy | Click assumed navigation position | Search, categories, quantities, or 1,329-slot content |
| 05 | Economy | Click assumed navigation position | Currency changes or difficulty rules |
| 06 | Flags | Click assumed navigation position | Search, boolean toggles, or persistence |
| 07 | Supports | Click assumed navigation position | Relationship values, rank, or conversation unlocks |
| 08 | Existing command history | Click assumed Max All Points and Undo positions | Mutation took effect, undo symmetry, or redo; no redo is attempted |
| 09 | Settings | Click assumed settings and Light-theme positions | Theme changed or any language was switched |
| 10 | Save and close | Click assumed modal-dismiss, Save, and Close positions | Confirmation behavior, file bytes, backups, or atomic persistence |

The full audit exits 0 after completing and writing its report even if the captured UI
does not match the intended actions. `visual-audit` separately exits 0 only when its
aggregate heuristic status is `RATIONAL`. Inspect reports and screenshots before
describing an interaction as passed.

## 4. Strict native navigation verification

`tools/verify_ui.py` requires `--fixture-dir`; it has no implicit save directory and
does not generate a valid game-save fixture. Preparation copies regular files into a
fresh run directory. Root `Global` is excluded by its exact name before stat, open, or
recursion, regardless of entry type. Other symbolic links and special entries fail
preparation. Descriptor-relative `O_NOFOLLOW` opens also reject links in the source
path and entry replacements with links. The source fixture must remain quiescent;
file reads are bounded by their initially observed lengths and detected identity
changes fail preparation. This copy is not a filesystem snapshot or a write lock on
another process.

Welcome and loaded sessions use separate `FEFW_APP_DIR` and `FEFW_BACKUP_DIR` paths
inside the run. Their explicit configurations request English and Dark appearance;
the loaded session points to the copied workspace, while welcome points to an absent
path inside the same run. The runner preserves all run artifacts after success or
failure.

A scene passes only when its requested native commands complete, its capture is a
new regular image with the observed window dimensions, the real per-image oracle
passes all five required checks, every supplied OCR marker is present, and the owned
window is still alive with the same identity and dimensions at the end. Window lookup
must match the launched PID and title uniquely; command errors, missing captures,
marker mismatches, observed unexpected process exits, and forced cleanup kills fail
the run. Missing native prerequisites or a scene with no observable markers remain
`not_verified`. There is no mock mode or synthetic-capture fallback in this runner.

The eleven default scenes attempt welcome, units studio (`units_studio`),
files registry (`files_registry`), pending changes, history catalog (`history_catalog`),
recovery, convoy, economy, supports, flags, and settings navigation. A custom JSON
plan selects its own markers and coordinate/key/text actions. Their successful markers
prove only that those fragments were observed. They do not prove domain edits,
persistence, recovery outcomes, main-window LeaveIntent, IME behavior, accessibility,
or completion of the 148-case design acceptance matrix. Matching or distinct frame
hashes are diagnostic data and cannot substitute for assertions.

`report.json` records absolute artifact paths, the binary and fixture hashes, planned
and attempted actions, OCR text, heuristic results, process output, native command
results, and unverified scope. Exit 0 means all selected observations passed; exit 1
means an attempted check or preparation failed; exit 2 means evidence is unavailable
or incomplete. Stops and unselected default scenes remain explicit in the report.

The tool's regressions use synthetic files, image fixtures, and named test doubles;
they never launch `fefw-ui` and do not count as native workflow coverage:

```bash
tools/.venv/bin/python -m unittest discover -s tools/tests -p 'test_verify_ui.py'
```

## 5. Safe and meaningful evidence for the older probe

The script includes clicks intended to mutate and save data. Run it against disposable
copies and an isolated `FEFW_APP_DIR` and `FEFW_BACKUP_DIR`, with an explicit temporary
`last_game_folder` configuration. The older runner does not isolate these paths or
copy save files itself; an inherited configuration can select a previous workspace.

Record binary revision, OS/backend, fixture identity, locale, appearance, and dimensions.
Verify every screenshot shows the state named by its file; an unchanged modal cannot
count as multiple page or theme captures. A screen-reader or keyboard check that was not
performed must remain unverified.

## 6. Subsystem documents

- [Runner usage](../../tools/README.md): commands, options, isolation, exit status, and
  output artifacts.
- [Cross-Platform Driver](cross-platform-driver.md): OS window discovery, capture, input,
  and mock driver interfaces.
- [Visual Oracle](visual-oracle.md): implemented calculations, pass conditions, scoring,
  duplicate-frame checks, and their limitations.

Documentation links flow from this overview to these leaf documents. The leaves do not
link back to the overview or require a cycle of sibling documents to explain their own
contracts.
