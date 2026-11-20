# AGENTS.md

## Required

- Before editing, follow [VCS workflow](docs/development/vcs-workflow.md) and read
  only the selected backend guide.
- Before reading or changing code under `crates/`, read
  [architecture](docs/architecture/ARCHITECTURE.md) and the relevant layer document.
- Describe only implemented behavior. Keep architecture, testing guides, and
  specifications in `docs/` and `tools/` in sync in the same change; fix drift immediately.
  Keep source-file tables, dependency rules, and mechanisms accurate. Document new
  modules, crates, or subsystems under `docs/architecture/` in a directory named for
  the owning crate. Link to architecture detail documents from `ARCHITECTURE.md` only.
- Put temporary Markdown documents (plans, implementation steps, task notes) in
  `docs/plan/`, which is already Git-ignored.

## Conventions

- Keep `fefw-core` free of GUI and CLI dependencies; `fefw-ui` and `fefw-cli` are
  adapters that use domain aggregates and application commands only.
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
uv run --project tools --frozen ruff format --check tools
uv run --project tools --frozen ruff check --select I tools
```

Format Rust with `cargo fmt`. For Python, use the pinned Ruff configuration in
`tools/pyproject.toml` and `tools/uv.lock` (100-character lines, sorted imports):

```bash
uv run --project tools --frozen ruff format tools
uv run --project tools --frozen ruff check --select I --fix tools
```

UI automation is optional and runs on demand for presentation, component, theme, or
layout changes. See [testing](docs/testing/README.md) for the dual-tier strategy,
[drivers](docs/testing/cross-platform-driver.md) for OS-level input, and
[visual oracle](docs/testing/visual-oracle.md) for thresholds. CLI options and
snapshot artifacts are documented in [tools](tools/README.md).
