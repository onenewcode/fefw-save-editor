# Testing

The project has headless Rust and Python regression suites. Native desktop verification is an
optional local check; it is not run by CI.

| Suite | What it checks | Environment |
| --- | --- | --- |
| Rust workspace tests | Save processing, application behavior, and headless UI workflows | Linux, macOS, and Windows CI jobs |
| Python tool regressions | Fixture handling, scenario rules, reporting, and platform-driver test doubles | Linux fast-check job with `DISPLAY` unset; runs before platform builds |
| Sync regressions | Main-only synchronization, retained history, and failure recovery | Temporary Git repositories and test doubles; no live platforms |
| Native UI verification | Selected navigation markers against real window captures | Local Linux/X11 or macOS session with a disposable fixture |

Rust tests own behavioral and layout assertions. Python regressions verify the helper package.
Native screenshots verify only the selected visible text and explicit plan assertions; they do not
replace domain, persistence, accessibility, or design-system tests.

An optional local real-save smoke test uses an explicit disposable copy and a headless UI engine;
it does not run in CI:

```bash
FEFW_REAL_SAVE_DIR=/path/to/disposable-save-copy cargo test -p fefw-ui --test headless_editor_workflows real_save_roster_flow_smoke -- --ignored --nocapture
```

For commands and fixture preparation, see [Tools](../../tools/README.md). The native driver and
its platform limits are in [Cross-platform driver](cross-platform-driver.md); its screenshot
heuristics are in [Visual oracle](visual-oracle.md).

## Workspace toolbar coverage

The headless workspace suite checks direct slot selection, retention of the departing slot's
draft, keyboard selection and dismissal, read-only inspection, remembered editor sections,
and cancelling or failing a confirmed directory change. The editor suite checks directory-wide
draft review and save/discard scope. Assertions wait for restored inputs, pane content, table
order and roster layout before checking the result. The layout suite checks both command bands
at 800pt, 1000pt and 1280pt window widths. Native verification uses the current pane headings.

## CNB verification

GitHub and CNB use the current stable compiler and share catalog inputs from
`.ci/config.json`. CNB validates main on push, manual/API triggers, and every six hours.
Linux runs formatting, workflow lint, Python regressions, catalog/manifest verification,
Clippy, all-target/documentation tests, UI/CLI builds, and compatibility tests on the MSRV
from Cargo.toml. Native Windows x64 and macOS ARM64 nodes run platform tests and builds;
missing nodes do not count as successful checks.

The sync regressions cover fast-forwards in both directions, rewrites, rollback/deletion
freezes, explicit recovery, bundle retention, failed reads/pushes, and concurrent updates:

```bash
python3 -m unittest discover -s tools/tests -p 'test_ci*.py'
```

These tests do not prove production permissions or Runner availability. See
[CNB setup and recovery](../development/cnb.md) for deployment prerequisites.
