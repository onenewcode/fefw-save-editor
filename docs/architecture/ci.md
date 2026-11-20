# Architecture — CI and Release

GitHub Actions uses one reusable verification workflow for branch, pull-request, manual,
and version-tag runs. Release builds consume the compiler selection and catalog artifact
that passed verification in their run.

## Source files

| Path | Responsibility |
| --- | --- |
| `.github/workflows/ci.yml` | Main-branch, pull-request, and manual entry point; cancels superseded CI runs |
| `.github/workflows/verify.yml` | Fast checks, catalog preparation, platform and MSRV validation, and the final CI result |
| `.github/workflows/release.yml` | Version-tag entry point, verified release builds, artifact collection, and publication |
| `.github/actions/setup-rust/action.yml` | Shared compiler installation, optional Linux desktop dependencies, and Rust dependency cache |
| `.github/ci.json` | Pinned verification/release compiler and catalog repository, tag, and SHA-256 |

## Verification dependencies

```mermaid
flowchart TD
    Checks[Fast checks] --> Catalog[Prepare verified catalog]
    Catalog --> Tests[Linux / macOS / Windows validation]
    Catalog --> MSRV[Declared MSRV validation]
    Checks --> Result[CI result]
    Catalog --> Result
    Tests --> Result
    MSRV --> Result
    Result -->|release entry point only| Build[Three platform release builds]
    Build --> Publish[Collect, verify, and publish]
```

Fast checks read the build configuration and MSRV, check whitespace in the changed commit
range, check Rust formatting and workflow syntax, and run offline verification-tool
regressions. They need neither desktop libraries nor catalog data. Failure stops all
downstream builds.

Platform jobs begin after catalog preparation succeeds. Each runs locked workspace Clippy
for all targets before all-target tests. Linux also runs documentation tests. The parallel
Linux MSRV job runs locked workspace tests, including documentation tests, using
`workspace.package.rust-version`. The platform matrix does not cancel other platforms when
one fails.

The `CI` result job runs even when dependencies fail or are skipped and requires `success`
from every required job. Skipped builds cannot produce a passing verification workflow.
CI runs for the same branch or pull request supersede older runs; version-tag releases
queue instead of cancelling an in-progress publication.

## Catalog and build reuse

The catalog job downloads the archive and checksum from the tag pinned in `.github/ci.json`.
It checks the sidecar and pinned digest before extracting in a temporary directory. The
extractor verifies the archive manifest, entry paths, lengths, and per-file checksums.
This job compiles the extractor once without desktop dependencies. Catalog caches are keyed
by the archive digest and undergo the same checks as fresh downloads.

The `catalog-data` artifact contains the original archive and checksum, manifest, and extracted
`data/` tree. Tests and release builds download it into `crates/fefw-assets/`; consumers do
not resolve a release or bootstrap the extractor again. The publisher attaches the same
original catalog archive and checksum to the application release.

The shared Rust action names cache groups for catalog, tests, MSRV, and each release target.
Platform, architecture, compiler, and Rust dependency fingerprints further separate caches.
Pull-request jobs restore Rust caches but do not save them; other entry points can save
dependency caches after test failures. Artifacts transfer files across jobs; `needs` only
provides ordering.

## Release boundary

Version tags matching `v*.*.*` first run complete verification, then build the UI and CLI
with its pinned compiler and `--locked`. Windows x64, macOS ARM64, and Linux x64 builds run
in parallel. Linux builds and verification use Ubuntu 24.04, whose GTK 4.14 satisfies the
locked NSH backend's enabled features. Test and release Rust caches have separate groups.

One packaging step stages two root-level binaries, `data/`, and `locales/`. It uses 7-Zip
for Windows ZIP files and tar for Unix gzip-compressed archives, then checks archive integrity.
Unix executables retain their permissions; macOS resource-fork entries are disabled. Native
SHA-256 tools produce the same `SHA256  filename` sidecar format. Builders upload only the
archive and checksum as workflow artifacts and have read-only repository access.

Only the publisher has `contents: write`. It waits for all builds, collects exactly three
platform archives and the catalog archive with four sidecars, and verifies the complete
filename set, checksums, and pinned catalog digest. It creates or resumes a draft, uploads
all eight files, checks the remote asset count, and makes the release public after every
upload succeeds. An upload failure leaves a draft for retry. Public releases are not overwritten.
