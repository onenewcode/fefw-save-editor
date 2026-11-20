# Architecture — CI and Release

`ci.yml` is both the normal CI entry point and the reusable build workflow for releases.
`release.yml` enables packaging in that workflow and publishes only after all builds pass.

## Source files

| Path | Responsibility |
| --- | --- |
| `.github/workflows/ci.yml` | Fast checks, platform verification, catalog and Rust caches, and optional release packaging |
| `.github/workflows/release.yml` | Version-tag entry point, artifact collection, checksum verification, and publication |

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
platforms when one fails. Rust 1.100.0 and the catalog tag and digest are set in `ci.yml`.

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
other runs can save dependency caches after a test failure. The workflow toolchain selector
uses a project-specific variable outside the compiler-environment prefixes hashed by the cache.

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
