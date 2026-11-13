# Architecture — CLI Adapter

`crates/fefw-cli` is the headless presentation adapter for `fefw-core`. It produces the
`fefw-editor` binary and depends on `fefw-core` plus `clap`. It contains no GUI code and
owns no domain logic; `fefw-core` has no dependency back on this crate.

## Source files

| Path | Responsibility |
| :--- | :--- |
| `crates/fefw-cli/src/main.rs` | `clap` command definitions and dispatch; calls core APIs and prints reports |
| `crates/fefw-cli/Cargo.toml` | declares the `fefw-editor` binary and its `fefw-core` / `clap` dependencies |
| `crates/fefw-cli/README.md` | command usage and safety notes |

## Commands

| Command | Core APIs used | Effect |
| :--- | :--- | :--- |
| `detect` | `infra::sniffer::{candidate_save_roots, find_save_directories, scan_save_slots}` | read-only directory report |
| `inspect <FILE>` | `SaveFile::from_file`, `SaveContainer::header_ok/payload_ok`, `settings`, `economy`, `block_table`, `units` | read-only slot report |
| `verify <FILE>` | `SaveFile::from_file`, `SaveContainer::verify` | read-only; exits `1` on checksum mismatch |
| `repair-convoy <FILE>` | `SaveFile::repair_convoy`, `SaveFile::save_atomic` | splices the rebuilt convoy body, re-parses the AST, then writes the slot atomically with a one-time `.bak` guard |
| `locales` | `fefw_assets::UiI18n::list_locales` | read-only listing of runtime-discovered locale packs and their `data/<lang>` mapping |

`<FILE>` is a save slot path (for example `Auto` or `Chapter_Ism_0_2`).

## Dependency boundary

```text
fefw-editor (clap) → fefw-core (domain / application / infrastructure)
                   → fefw-assets (i18n / catalog resolution)
                   ↘ no GUI, no reverse dependency
```

The CLI is a thin adapter: it parses arguments, invokes public core APIs, and formats
output. Operational telemetry and diagnostics are emitted via `tracing`, while user-facing
inspection and verification reports are written to standard output. Binary mutation rules,
checksums, and persistence stay in `fefw-core`.

