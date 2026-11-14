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
- Describe only implemented behavior. GUI view panes currently render placeholder data.

## Conventions

- Keep `fefw-core` free of GUI and CLI dependencies; `fefw-ui` and `fefw-cli` are
  adapters that use domain aggregates and application commands only.
- Route variable-length payload edits through `infra::splice::splice` (4-byte aligned,
  pointer-rewriting, read-back invariant).
- FNV variants: header FNV-1a 32; payload / block names / embedded saves FNV-1 32;
  entity ids low 32 bits of FNV-1 64.
- Preserve atomic write (`.tmp` + rename), one-time `.bak`, and `_snapshots/`.
- `data/common/` stays language-free and is maintained as tracked catalog data;
  `fefw-extractor extract` regenerates only `data/<lang>/`.

## Verification

```bash
git diff --check
cargo test --workspace
cargo fmt --check
cargo clippy --all-targets -- -D warnings
```

Other docs: `docs/development/git-workflow.md`, `docs/architecture/save-format.md`.
