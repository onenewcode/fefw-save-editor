# Testing

This guide owns verification strategy, risk coverage and evidence boundaries. Architecture
contracts are defined through the [architecture index](../architecture/ARCHITECTURE.md); tests
assert their observable consequences without repeating complete production admission tables.
[Headless UI Automation](headless-ui-automation.md) owns UI measurement methods and the tested matrix.

## Required checks

Prepare catalog data using [Tools](../../tools/README.md), then run:

```bash
cargo test --workspace
cargo fmt --check
cargo clippy --all-targets -- -D warnings
```

Rust workspace tests cover domain, application, storage and headless UI behavior. Native screenshot
scripts use the independent `tools/ui-visual` workspace and are outside these checks and CI.

## Risk and evidence map

| Risk | Observable verification | Scope and limit |
| --- | --- | --- |
| Binary corruption | Codec/checksum, malformed-input, structural splice and read-back regressions | Synthetic and save fixtures exercise supported encodings; exact layouts and preservation rules belong to the save-format contract. |
| Wrong or stale edit | Binding/target/capability rejection, candidate atomicity, no-op revisions and stable record identity | Application contracts include public-boundary/compile-fail checks; codec success alone does not establish application admission. |
| Lost work | Baseline/working differences, scoped discard, retained drafts and stale confirmation rejection | Both application revisions and UI-owned raw drafts are observed under their respective contracts. |
| Disk inconsistency | Capture hashes/lengths, external changes, transaction outcomes, history objects and recovery | Storage contracts distinguish per-file replacement, workspace recovery and durability guarantees. |
| Incorrect catalog | Definition-backed identities, text/control preservation, provenance, classifications and report consistency | Generated fixtures establish their own layouts and fingerprints, not a production RomFS profile. |
| Broken interaction or layout | Production mounting, input identity, focus, dialogs, geometry and mounted-node budgets | Headless tree/native style evidence does not establish pixels, frame time or platform screen-reader behavior. |
| Platform rendering | Local native interaction, cold-start and selected language/theme/window captures | Optional visual evidence for the matching desktop; no screenshot baseline/comparison gate. |

## Save and workspace coverage

Domain regressions exercise supported field writes and structural edits, including preservation
of neighboring records and opaque data. Application regressions exercise bound commands, collection
roles, expected values, batch failure and no-op publication. Scoped discard verifies reconstructed
candidates rather than command replay.

Storage tests exercise capture and re-verification over chunk boundaries, including zero configured
chunk size, and compare bytes, lengths and SHA-256. History/save/restore regressions observe disk
outcomes and version state. Isolated app-directory tests retain native paths and host resources
through worker teardown; injected path resolution avoids mutating process environment.

Headless workflows observe slot switching, departing-file drafts, read-only inspection, directory
change cancellation/failure, save/discard scope and version actions. Assertions wait for restored
inputs, pane content, table order and layout before assessing the result. Context-lifetime checks
observe disposal of replaced workspaces and retained controls during ordinary reactive updates.

## Catalog and extraction coverage

Bounded synthetic table/MSBT fixtures exercise profile validation, malformed regions, pointers,
widths, Unicode, duplicate identities and resource limits. Message regressions check supported
encodings, section/message bounds, shared offsets and lossless control/token re-encoding.

Catalog tests observe compatibility acceptance/rejection, failed-load state preservation, native
entity choices, classifications, text states and provenance. CLI extraction/pack/install regressions
compare persisted reports, actual compressed input fingerprints and cross-language definitions.
Repeated inputs and generator metadata produce deterministic archives/reports. Local validation
does not publish release assets or change CI pins.

Real-resource evidence requires the original table/message inputs, measured disk regions and
fingerprints. Native identity sets, known name/help references and category mappings need independent
resource comparison. Existing save holdings show observed identities, not a complete catalog. Keep
full game resources, complete game text and user saves out of committed fixtures.

## Local native and real-save inspection

The [native visual tool](../../tools/ui-visual/README.md) mounts production Rust UI with disposable
storage. Synthetic catalog fixtures isolate picker behavior from production catalog availability;
other fixtures use their configured external data. Native scripts inspect actual window interaction
and pixels, while platform accessibility behavior requires platform-specific evidence.

An optional real-save smoke test opens an explicitly disposable copy and stays outside CI:

```bash
FEFW_REAL_SAVE_DIR=/path/to/disposable-save-copy cargo test -p fefw-ui --test headless_editor_workflows real_save_roster_flow_smoke -- --ignored --nocapture
```

Tool setup, focused commands and screenshot parameters are maintained in Tools and the visual
tool README. Keep runnable test entry points current when suites are renamed or split; do not
maintain a second exhaustive test-file inventory.

## Implementation and CI navigation

Tests live under the owning crate's `tests/` directory and source-local test modules; headless UI
fixtures/helpers live in `crates/fefw-ui/tests/support/`. Update these entry points and described
coverage as implementation or test organization changes.

CI invokes shared recipes from `.github/ci/ci.sh` with catalog inputs in `.ci/config.json`.
[Tools](../../tools/README.md) owns the host/job recipe description. CI results apply to their
executed environments and fixtures; optional native and real-save inspection is separate evidence.
