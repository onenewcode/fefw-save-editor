# AGENTS.md

## Required

- Before editing, follow [git workflow](docs/development/git-workflow.md).
- Before reading or changing code under `crates/`, read
  `docs/architecture/ARCHITECTURE.md` and the relevant layer document it links to.
- When adding or modifying code, update `docs/architecture/` in the same change: source
  file tables, dependency rules, and mechanisms must stay accurate. When adding new
  modules, crates, or subsystems, add dedicated `.md` documents under `docs/architecture/`
  and link them from `ARCHITECTURE.md`. If documentation drift is discovered anywhere,
  correct it immediately. Architecture links are one-way (top-level → detail; no
  back-links, no external docs).
- **Documentation Maintenance**: Keep all testing guides, architecture documents,
  and specifications across `docs/` and `tools/` continuously synchronized with
  implemented behavior in the same pull request.
- Describe only implemented behavior.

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
- Python under `tools/` is formatted with Ruff; CI rejects unformatted files and unsorted
  imports. Apply the formatter rather than hand-wrapping.
- **NSH Design Guides Compliance**: Use semantic theme tokens (`theme().*`, `AdaptiveColor`),
  maintain WCAG 2.1 AAA contrast, preserve stable window layout shells, and ensure zero
  frame paint starvation on high-density data tables.

## Verification

Required checks (run on every change). The workspace needs the fetched catalog data first
(`tools/fetch_data.sh`); `crates/fefw-assets/build.rs` fails every build without it:

```bash
git diff --check
cargo test --workspace
cargo fmt --check
cargo clippy --all-targets -- -D warnings
uv run --project tools --frozen ruff format --check tools
uv run --project tools --frozen ruff check --select I tools
```

Rust and Python are both formatted. Python under `tools/` is formatted with Ruff at line length
100 with isort-compatible import order, and CI rejects unformatted files or unsorted imports. Run
the formatter instead of hand-wrapping:

```bash
uv run --project tools --frozen ruff format tools
uv run --project tools --frozen ruff check --select I --fix tools
```

Formatting settings live in `tools/pyproject.toml`; the pinned Ruff version comes from
`tools/uv.lock`.

## UI Testing (Optional)

UI test automation is not required for every change or commit. Run these tests on demand when modifying presentation views, UI components, themes, or layouts in `crates/fefw-ui/` to audit visual rationality, layout stability, and pointer-driven workflows:

- For testing architecture, dual-tier strategy, OS-level bypass drivers, and visual oracle thresholds, consult [docs/testing/](docs/testing/) ([Testing Architecture](docs/testing/README.md), [Cross-Platform Driver](docs/testing/cross-platform-driver.md), [Visual Oracle](docs/testing/visual-oracle.md)).
- For CLI usage, execution modes, options, and snapshot artifacts, consult [tools/README.md](tools/README.md).

Other docs: `docs/development/git-workflow.md`, `docs/architecture/save-format.md`, `tools/README.md`.
