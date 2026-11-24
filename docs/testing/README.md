# Testing

The project uses pure Rust headless suites for domain logic, application services, and UI automation,
along with Python regression suites for CI tools and repository mirroring.

| Suite | What it checks | Environment |
| --- | --- | --- |
| Rust workspace tests | Save processing, application behavior, and headless UI workflows | Linux, macOS, and Windows CI jobs |
| UI automation & layout invariants | Exact layout tree geometry, multi-viewport bounds, virtualization node budgets | Headless Cargo runner in Linux, macOS, and Windows CI |
| Sync regressions | Main-only synchronization, retained history, and failure recovery | Temporary Git repositories and test doubles |

Rust tests own behavioral, domain, layout, and performance assertions. For UI automation details, see
[Headless UI Automation](headless-ui-automation.md).

An optional local real-save smoke test uses an explicit disposable copy and a headless UI engine;
it does not run in CI:

```bash
FEFW_REAL_SAVE_DIR=/path/to/disposable-save-copy cargo test -p fefw-ui --test headless_editor_workflows real_save_roster_flow_smoke -- --ignored --nocapture
```

For tool commands and fixture preparation, see [Tools](../../tools/README.md).

## Headless Workspace and UI Coverage

The headless workspace suite checks direct slot selection, retention of the departing slot's
draft, keyboard selection and dismissal, read-only inspection, remembered editor sections,
and cancelling or failing a confirmed directory change. The editor suite checks directory-wide
draft review and save/discard scope. Assertions wait for restored inputs, pane content, table
order and roster layout before checking the result. The layout suite checks both command bands
at 800pt, 1000pt and 1280pt window widths. The performance suite verifies virtualization node
budgets across dense data tables to prevent paint starvation.

## CNB Mirror Verification

GitHub is authoritative; the sync controller copies `main` to CNB without reverse pushes.
Both use the current stable compiler and shared catalog inputs from `.ci/config.json`.
GitHub Actions validates pull requests and runs Linux, Windows x64, and macOS ARM64 jobs.
CNB validates the mirrored `main` push, manual/API triggers, and a six-hour catch-up run.
Both run the shared fast checks first. CNB then verifies the catalog and manifest, runs
Clippy, all-target and documentation tests, and UI/CLI builds.

The sync regressions cover GitHub-to-CNB fast-forwards, CNB-ahead and divergent freezes,
rewrites, rollback/deletion protection, explicit recovery, bundle retention, failed reads or
pushes, and concurrent updates:

```bash
python3 -m unittest discover -s tools/ci/tests -p 'test_*.py'
```

These tests use disposable local repositories; they do not prove production permissions or
Runner availability. CI setup and recovery are documented by the repository's workflow and
the synchronization tool usage in [Tools](../../tools/README.md).
