# AGENTS.md

## Required

- Before editing, follow the [Git workflow](docs/development/vcs-workflow.md).
- Before reading or changing code under `crates/`, read
  [architecture](docs/architecture/ARCHITECTURE.md) and the relevant layer document.
- Describe only implemented behavior. Keep architecture, testing guides, and
  specifications in `docs/` and `tools/` in sync in the same change; fix drift immediately.
  Organize architecture by ownership, dependency boundaries, mechanisms and contracts, and
  testing by risk, observable assertions and evidence limits. Define each rule's complete
  conditions in one owning document; other guides describe their local use without copying them.
  Preserve exact formats, compatibility behavior and unknown-data retention. Keep focused source
  entry points and runnable commands accurate when files move, split or rename; update affected
  ownership and mechanism descriptions too, without maintaining exhaustive source/test inventories.
  Document new crates or meaningful subsystems under `docs/architecture/` in a directory named
  for the owning crate. Link to architecture detail documents from `ARCHITECTURE.md` only.
- Put temporary Markdown documents (plans, implementation steps, task notes) in
  `docs/plan/`, which is already Git-ignored.

## Conventions

- Keep `fefw-core` to the save format: domain aggregates, the workspace identity/coverage
  vocabulary they use, plus format-level infrastructure
  (`ast`, `container`, `endian`, `hash`, `id`, `pointer`, `splice`, `snapshot`). The workspace
  application layer and its storage services (capture, save transaction, redb history, export)
  live in `fefw-ui`; `fefw-cli` stays a thin adapter over one save file and never drives a
  workspace transaction.
- Route variable-length payload edits through `infra::splice::splice` (4-byte aligned,
  pointer-rewriting, read-back invariant).
- FNV variants: header FNV-1a 32; payload / block names / embedded saves FNV-1 32;
  entity ids low 32 bits of FNV-1 64.
- Preserve atomic write (`.tmp` + rename), one-time `.bak`, and unified `redb` history.
- `crates/fefw-assets/data/` is a fetched GitHub Release asset (`tools/fetch_data.sh`), never
  committed; the build fails without it. `data/common/` stays language-free and ships in the same
  release asset; `fefw-extractor extract` regenerates only `data/<lang>/` as zero-copy
  `catalog.rkyv` archives. The extractor has no textual (YAML) catalog format.
- Follow NSH Design Guides: semantic theme tokens (`theme().*`, `AdaptiveColor`), WCAG
  2.1 AAA contrast, stable window shells, and no paint starvation in dense tables.

## Verification

Run on every change; fetch catalog data first with `tools/fetch_data.sh` if missing:

```bash
cargo test --workspace
cargo fmt --check
cargo clippy --all-targets -- -D warnings
```

Format Rust with `cargo fmt`.

UI automation is native and runs via headless Rust suites (`cargo test -p fefw-ui`).
See [testing](docs/testing/README.md) for the testing strategy and
[headless automation](docs/testing/headless-ui-automation.md) for layout geometry,
multi-viewport invariants, and virtualization budgets. Tool commands and CI
mirroring are documented in [tools](tools/README.md).
