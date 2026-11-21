# Architecture — CLI Adapter

`crates/fefw-cli` is the headless presentation adapter for `fefw-core`. It produces the
`fefw-editor` binary and depends on `fefw-core`, `fefw-assets`, `clap`, `tracing`, and
`tracing-subscriber`. The adapter owns argument parsing and reporting. Save handling and
domain operations live in `fefw-core`.

## Source files

| Path | Responsibility |
| :--- | :--- |
| `crates/fefw-cli/src/main.rs` | tracing initialization, argument parsing, `run`, and failure exit status |
| `crates/fefw-cli/src/lib.rs` | library target re-exporting the command API and testable `run` entry point |
| `crates/fefw-cli/src/commands.rs` | `clap` command definitions, dispatch to core and asset APIs, and report output |
| `crates/fefw-cli/tests/cli.rs` | command behavior regression tests |
| `crates/fefw-cli/Cargo.toml` | declares the `fefw-editor` binary, the `fefw_cli` library, and adapter dependencies |
| `crates/fefw-cli/README.md` | command usage and safety notes |

## Commands

| Command | APIs used | Effect |
| :--- | :--- | :--- |
| `detect` | `infra::sniffer::{candidate_save_roots, find_save_directories, scan_save_slots}` | read-only report of existing candidate roots and discovered slots. `FEFW_SAVE_DIR` and `FEFW_SAVE_ROOT` add candidate roots. `[.bak guarded]` indicates an adjacent `.bak` path exists |
| `inspect <FILE>` | `SaveFile::from_file`, `SaveContainer::header_ok/payload_ok`, `settings`, `economy`, `block_table`, `units`, `CatalogResolver::load_language/unit_name/job_name` | read-only slot report with up to 15 units. Loads the English game catalog before writing the unit section, including for an empty roster |
| `verify <FILE>` | `SaveFile::from_file`, `SaveContainer::verify` | read-only. Parses the block table and AST before checking the container header and payload checksums. A load failure or mismatch exits `1` |
| `repair-convoy <FILE>` | `SaveFile::repair_convoy`, `SaveFile::save_atomic` | splices the rebuilt 1,329-slot convoy body, re-parses the AST and block table, then replaces the slot via a unique sibling temporary file and rename |
| `history --history-dir <DIR> --workspace-id <ID>` | `infra::history::HistoryRepository::open/list_versions` | read-only JSON listing of the committed versions in a workspace's `history.redb`, each with `version_id`, `display_number`, `source_kind`, `created_at`, `tx_id` and `file_count`. Verification tooling uses it so history evidence comes from the production redb reader rather than a synthetic database |
| `locales` | `fefw_assets::AssetLocator::resolve_data_dir` and filesystem enumeration | read-only sorted listing of `data/<lang>/catalog.rkyv` game catalog candidates by file presence, excluding `common`. Archive validation occurs during loading. An empty listing returns an error |

`<FILE>` is a save slot path (for example `Auto` or `Chapter_Ism_0_2`).

`repair-convoy` searches only for a unique recognized leaf or damaged candidate inside the
`Transporter` scope; missing or ambiguous candidates return an error and are never selected from
other parsed nodes. The single-slot write uses a one-time `.bak` for recovery. By default this is
`<FILE>.bak`. An external `FEFW_BACKUP_DIR` mirrors each slot's parent directory under the
backup root (`<backup>/<hash of parent dir>/<slot_name>.bak`), so slots with the same filename
in different source folders keep distinct backups. If the backup directory cannot be created,
the backup path falls back to the slot's directory. `verify` checks the rewritten container
when run separately.

## Dependency boundary

```text
fefw-editor (clap) → fefw-core::domain (SaveFile)
                   → fefw-core::infra::sniffer (save discovery)
                   → fefw-assets (game catalog discovery and resolution)
```

`src/main.rs` initializes tracing, parses arguments, builds the production `asset_data_dir`
context, and calls the library target's testable `run` function. It maps results to status
`0` on success and `1` on runtime failure. Clap handles invalid arguments with status `2`
and help and version requests with status `0`. `run` invokes public core and asset APIs and
writes reports to injected output streams. Only `inspect` and `locales` resolve the game
catalog directory, with `FEFW_DATA_DIR` taking priority.

Operational telemetry goes to standard error via `tracing`. Reports go to standard output,
and `verify` writes checksum mismatch details to standard error before returning
`CliError::Integrity`. File and report I/O errors propagate to `main`, which writes a final
error line when standard error is writable. `inspect` can leave a partial report if catalog
loading fails. A `repair-convoy` report write failure can follow a successful file replacement.
Binary mutation, checksums, and persistence remain in `fefw-core`.

