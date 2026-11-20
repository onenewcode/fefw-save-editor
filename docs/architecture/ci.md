# Architecture — CI and Release

`ci.yml` is both the normal CI entry point and the reusable build workflow for releases.
`release.yml` enables packaging in that workflow and publishes only after all builds pass.

## Source files

| Path | Responsibility |
| --- | --- |
| `.github/workflows/ci.yml` | Fast checks, platform verification, catalog and Rust caches, and optional release packaging |
| `.github/workflows/release.yml` | Version-tag entry point, artifact collection, checksum verification, and publication |
| `.ci/config.json` | Current-stable compiler policy and pinned catalog repository, tag, and SHA-256 |
| `.cnb.yml` | Main-push, manual/API, and six-hour native-platform validation |
| `.cnb/Dockerfile` | Ubuntu 24.04 Linux CI image with GTK, GStreamer, Python, rustup, and uv |
| `tools/ci.py` | Shared input validation/output and CNB native CI commands |

## Verification dependencies

```mermaid
flowchart TD
    Checks[Fast checks] --> Build[Linux / macOS / Windows verification]
    Build -->|release input only, same runners| Package[Build release binaries and package]
    Package --> Publish[Collect, verify, and publish]
```

Fast checks validate changed-line whitespace, Rust formatting, workflow syntax, and offline
verification-tool regressions. Failure prevents the platform matrix from starting.

Each platform prepares its environment once, checks Clippy, and runs locked workspace tests
for all targets. Linux also runs documentation tests. The matrix does not cancel other
platforms when one fails. Catalog inputs come from `.ci/config.json`; verification and
release builds use the current stable compiler. Fast checks expose validated catalog values
to downstream jobs.

CI runs for the same branch or pull request supersede older runs. The release entry point
queues repeated runs of one tag instead of cancelling an in-progress publication.

## Catalog and build reuse

Each platform caches the original catalog archive by its pinned digest and verifies SHA-256
before extracting it into `crates/fefw-assets/`. This download needs no extractor bootstrap
build. The cache uses the same relative path on every platform and enables cross-OS archive
sharing. Cached archives and fresh downloads receive the same check.

Release compilation follows verification in the same matrix job, retaining its dependency
cache, toolchain, native libraries, and verified data. Linux includes the original catalog
archive and a SHA-256 sidecar with its release artifact.

Platform, architecture, compiler, and dependency fingerprints separate Rust caches. Normal CI
and releases use the same cache group. Pull requests restore Rust caches without saving them;
other runs can save dependency caches after a test failure.

## Release boundary

Version tags matching `v*.*.*` call `ci.yml` with `release: true`. Windows x64, macOS ARM64,
and Linux x64 verify and build in parallel. Linux uses Ubuntu 24.04 for GTK 4.14 compatibility.

One packaging step stages two root-level binaries, `data/`, and `locales/`. It uses 7-Zip
for Windows ZIP files and tar for Unix gzip-compressed archives, then checks archive integrity.
Unix executables retain their permissions; macOS resource-fork entries are disabled. Native
SHA-256 tools produce the same `SHA256  filename` sidecar format. Builders upload only the
archive and checksum as workflow artifacts and have read-only repository access.

Only the publisher has `contents: write`. It waits for all builds, collects exactly three
platform archives and the catalog archive with four sidecars, and verifies the complete
filename set and checksums. It creates or resumes a draft, uploads
all eight files, checks the remote asset count, and makes the release public after every
upload succeeds. An upload failure leaves a draft for retry. Public releases are not overwritten.

## CNB verification boundary

CNB independently validates main on push, manual/API trigger, and a six-hour catch-up
schedule. Linux uses the Ubuntu container. Windows x64 and macOS ARM64 run directly on
organization-owned nodes selected by `runner.namespace: group` and administrator-defined
tags. Compiler host triples are checked instead of inferred from labels. Missing native
nodes cannot produce successful three-platform verification.
The Linux image follows the versioned uv installer's HTTPS redirect before executing it.

Linux performs formatting, workflow lint, committed/local whitespace checks, UI-tool regressions,
and CI/synchronization regressions. All platforms install the shared compiler, verify the
cached/downloaded catalog's pinned SHA-256, extract it, and run the extractor's manifest
verification before Clippy, all-target tests, and UI/CLI builds. Linux additionally runs
documentation tests and workspace tests with the MSRV from Cargo.toml. CNB does not publish
releases. A CI failure never rolls back or rewrites main.
Python regressions use unittest discovery over `test_*.py` with `DISPLAY` removed, covering
both UI-tool and synchronization cases without depending on a legacy aggregate test file.

Remote setup and diagnosis use the official CNB CLI: repository inspection, pipeline
settings, cron registration, API-triggered builds, and build status/log queries. Local
configuration overrides do not upload source code; a triggered build still uses its
selected remote commit. Repository creation requires a separately authorized account/token
and is not performed by CI.
CNB CLI OAuth permissions are operation-specific: an identity can query a repository and
submit a build while lacking permission to create repositories or edit branch protection.
Normal authorized web administration can provision the repository, followed by CLI
read-back. Local Git HTTPS authentication uses the CLI credential helper after the CNB
host has been registered as a repository remote.

CNB reads its catalog from a pinned commit attachment in the same repository, using the
build's temporary `CNB_TOKEN`. Its repository and commit are in `.ci/config.json`; the
attachment contains the identical original GitHub release archive and must match the same
pinned SHA-256. A mismatched build repository or failed CNB download stops verification.
This bootstrap copy creates no Git tags and requires no persistent GitHub download token.
Outside CNB, authenticated downloads resolve the GitHub release-asset API; anonymous public
downloads are attempted only without a token. Credentials never appear in curl arguments.
