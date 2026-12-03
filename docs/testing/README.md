# Testing

This guide owns verification strategy and evidence limits. Production contracts belong to
[architecture](../architecture/ARCHITECTURE.md); UI measurement methods and the viewport matrix
belong to [Headless UI Automation](headless-ui-automation.md).

## Required checks

Prepare catalog data using [Tools](../../tools/README.md), then run:

```bash
cargo test --workspace
cargo fmt --check
cargo clippy --all-targets -- -D warnings
```

Workspace tests include headless UI tests. Native inspection uses the independent
[`tools/ui-visual`](../../tools/ui-visual/README.md) workspace and stays outside these checks and CI.

## Risk and evidence map

| Risk | Observable verification | Scope and limit |
| --- | --- | --- |
| Binary corruption | Checksums, malformed inputs, splice/read-back and opaque-byte preservation | Fixtures cover supported encodings, not every real save. |
| Wrong or stale edit | Bound-command rejection, batch atomicity, no-op revisions and record identity | Codec success does not establish edit admission; public-boundary checks include compile-fail examples. |
| Lost work | Scoped discard, retained drafts, file switching and stale confirmations | Observe application revisions and UI drafts; wait for restored state before asserting. |
| Disk inconsistency | Capture bytes/lengths/hashes, external changes, save/restore and history recovery | Assert disk outcomes; isolate app paths and retain storage through worker teardown. |
| Incorrect catalog | Bounded table/MSBT decoding, control preservation, identities, reports and deterministic pack/install | Synthetic layouts and fingerprints do not establish a production RomFS profile or complete identity set. |
| Broken interaction or layout | Production mounting, focus, dialogs, geometry and mounted-node budgets | Headless evidence does not establish pixels, frame time or platform accessibility. |
| Log diagnostics | Rotation, exclusive writer ownership, shutdown flushing, localized startup failures and open/reveal requests | A child process exercises writer exclusion; headless tests record requests without proving the platform opened the file. |
| Platform rendering | Optional native interaction, cold-start and language/theme/window captures | Evidence applies to the inspected desktop; no screenshot comparison gate. |

Real-resource validation needs original inputs, measured regions and independent identity/reference
comparison. Keep full game resources, complete game text and user saves out of committed fixtures.

## Optional real-save inspection

Use an explicitly disposable save copy; this smoke test stays outside CI:

```bash
FEFW_REAL_SAVE_DIR=/path/to/disposable-save-copy cargo test -p fefw-ui --test headless_editor_workflows real_save_roster_flow_smoke -- --ignored --nocapture
```

Tests live in crate-local modules and `tests/`; shared headless helpers live in
`crates/fefw-ui/tests/support/`. Keep entry points current without duplicating test inventories.

## CI and release

[GitHub CI](../../.github/workflows/ci.yml) checks workflows, configuration and formatting, then
runs Clippy and all-targets tests on Linux, macOS and Windows. It skips doctests and packaging.
Shared preparation and workflow validation commands are documented in [Tools](../../tools/README.md).

[GitHub Release](../../.github/workflows/release.yml) requires a successful `main` push CI run for
the tagged commit, then builds native UI packages for all three platforms. All six assets must pass
the checksum gate before publication. Release does not repeat CI tests.

CNB runs Linux gates and cross-compiles macOS/Windows on Linux using `.cnb/release.Dockerfile`.
Manual/API builds do not publish. Readiness requires a successful image build and all three target
builds; file review alone is insufficient.

CI evidence covers executed environments and fixtures. Builds do not prove tests or native
interaction ran; platform accessibility requires platform-specific inspection.
