# Architecture — CLI Adapter

`crates/fefw-cli` is the headless presentation adapter for `fefw-core`. It produces the
`fefw-editor` binary and depends on `fefw-core`, `fefw-assets`, and `clap`. It contains no
GUI code and owns no domain logic; `fefw-core` has no dependency back on this crate.

## Source files

| Path | Responsibility |
| :--- | :--- |
| `crates/fefw-cli/src/main.rs` | tracing initialization, argument parsing, `run`, and failure exit status |
| `crates/fefw-cli/src/lib.rs` | library target re-exporting the command API and testable `run` entry point |
| `crates/fefw-cli/src/commands.rs` | `clap` command definitions and dispatch; calls core/assets APIs and writes reports |
| `crates/fefw-cli/tests/cli.rs` | command behavior regression tests |
| `crates/fefw-cli/Cargo.toml` | declares the `fefw-editor` binary, the `fefw_cli` library, and adapter dependencies |
| `crates/fefw-cli/README.md` | command usage and safety notes |

## Commands

| Command | APIs used | Effect |
| :--- | :--- | :--- |
| `detect` | `infra::sniffer::{candidate_save_roots, find_save_directories, scan_save_slots}` | read-only directory report; does not consult `FEFW_DATA_DIR` |
| `inspect <FILE>` | `SaveFile::from_file`, `SaveContainer::header_ok/payload_ok`, `settings`, `economy`, `block_table`, `units`, `CatalogResolver::load_language/unit_name/job_name` | read-only slot report |
| `verify <FILE>` | `SaveFile::from_file`, `SaveContainer::verify` | read-only; exits `1` on checksum mismatch |
| `repair-convoy <FILE>` | `SaveFile::repair_convoy`, `SaveFile::save_atomic` | splices the rebuilt convoy body, re-parses the AST, then writes the slot atomically with a one-time `.bak` guard |
| `locales` | `fefw_assets::AssetLocator::resolve_data_dir` and filesystem enumeration | read-only sorted listing of directories containing `catalog.rkyv`, excluding `common`; reports discovered `data/<lang>/catalog.rkyv` game catalog archives, never GUI locale packs, and errors if none are found |

`<FILE>` is a save slot path (for example `Auto` or `Chapter_Ism_0_2`).

## Dependency boundary

```text
fefw-editor (clap) → fefw-core (domain / application / infrastructure)
                   → fefw-assets (game catalog resolution)
                   ↘ no GUI, no reverse dependency
```

The CLI is a thin adapter: `src/main.rs` initializes tracing, parses arguments, builds the
production `asset_data_dir` context, calls the library target's testable `run` function,
and maps its result to `ExitCode::SUCCESS` or `ExitCode::FAILURE` (status `1`). Clap handles
invalid arguments with exit code `2`. The library target invokes public core/assets APIs and
writes reports to injected output streams.
`verify` reports integrity failures on standard error and returns a dedicated error without
calling `process::exit`. Operational telemetry is emitted via `tracing` to standard error; user-facing
inspection and successful verification reports are written to standard output, while
integrity violations are written to standard error. Binary mutation rules, checksums, and
persistence stay in `fefw-core`. Report write failures are returned as typed I/O errors;
the binary reports a final error line on standard error when that stream is writable.

