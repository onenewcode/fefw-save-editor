# Architecture — CLI Adapter

`fefw-cli` produces the `fefw-editor` single-save adapter. It owns argument parsing, reporting and
exit status, using core domain/format operations, catalog resolution and the shared bridge. It never
opens a workspace or consumes desktop application history and transaction services.

## Command effects

| Command | Behavior and effect |
| --- | --- |
| `inspect <FILE>` | Read-only slot report, up to 15 units and projected topology. Loads the English game catalog before the unit section, including empty rosters. |
| `verify <FILE>` | Read-only parse of container, block table and AST, followed by checksum verification. A load error or checksum mismatch exits 1. |
| `repair-convoy <FILE>` | Delegates scoped repair and single-file replacement to core. It does not load a catalog or construct a workspace. |
| `locales` | Read-only sorted listing of non-common language candidates by archive presence; loading validates contents. An empty result is an error. |

Inspection uses the same save-observed projection as the desktop composition root. Command bodies
do not reproduce converter mappings. Core owns exact repair candidate selection, binary rewrites,
backups and single-file persistence conditions. CLI usage and backup configuration are documented
in the crate README.

## Reporting and failure boundary

Only inspection and locale enumeration resolve the catalog root, with the assets locator's explicit
`FEFW_DATA_DIR` precedence. Startup initializes tracing and injects output streams into dispatch.
Argument/help/version exits belong to Clap; runtime errors return failure status.

Telemetry goes to standard error and reports to standard output. Checksum mismatch details precede
the integrity error. File and report I/O failures propagate to the entry point, which writes a final
error line when standard error remains writable. An inspection failure may leave a partial report.

Repair distinguishes a rejected write from a report-output failure after successful replacement.
`RepairReportAfterCommit` means the save is already changed even though reporting failed. This
boundary must remain visible to callers so they do not mistake it for an untouched-file outcome.

## Implementation entry points

`crates/fefw-cli/src/main.rs` owns startup; `commands.rs` owns command dispatch/reporting;
`lib.rs` exposes the injectable adapter and bridge composition boundary. Keep these references
current when files move or split. Dependencies are declared by the crate manifest; implementation
file and test-file inventories are not duplicated here.
