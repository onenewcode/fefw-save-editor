use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

use clap::Parser;
use fefw_assets::AssetLocator;
use fefw_cli::{Cli, CliError, CommandContext, Commands, run};
use fefw_core::SaveFile;
use fefw_core::infra::endian::write_u32_le;
use fefw_core::infra::hash::content_sha256;
use fefw_core::infra::hash::fnv1_32;
use fefw_core::infra::pointer::encode_ptr;
use fefw_core::infra::workspace_reader::{CapturedFile, FileCapability};

struct TempDir {
    path: PathBuf,
}

struct FailingWriter;

impl Write for FailingWriter {
    fn write(&mut self, _buf: &[u8]) -> io::Result<usize> {
        Err(io::Error::new(io::ErrorKind::BrokenPipe, "closed stream"))
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl TempDir {
    fn new(prefix: &str) -> Self {
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("system clock is after Unix epoch")
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "fefw_cli_{prefix}_{}_{}",
            std::process::id(),
            unique
        ));
        fs::create_dir(&path).expect("create temporary directory");
        Self { path }
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn context(data_dir: PathBuf) -> CommandContext<impl Fn() -> Result<PathBuf, CliError>> {
    CommandContext {
        data_dir: move || Ok(data_dir.clone()),
    }
}

fn synthetic_save() -> Vec<u8> {
    const TABLE_OFFSET: usize = 64;
    let mut payload = vec![0u8; TABLE_OFFSET + 8];
    write_u32_le(&mut payload[0..4], encode_ptr(TABLE_OFFSET, 1));
    write_u32_le(&mut payload[4..8], encode_ptr(TABLE_OFFSET, 0));
    write_u32_le(
        &mut payload[TABLE_OFFSET..TABLE_OFFSET + 4],
        fnv1_32(b"Header"),
    );
    write_u32_le(
        &mut payload[TABLE_OFFSET + 4..TABLE_OFFSET + 8],
        encode_ptr(4, 0),
    );

    SaveFile::from_payload(payload)
        .expect("synthetic payload is valid")
        .to_bytes(19)
        .expect("serialize synthetic save")
}

fn write_save(path: &Path, bytes: &[u8]) {
    fs::write(path, bytes).expect("write synthetic save");
}

fn available_english_catalog() -> Option<PathBuf> {
    let data_root = std::env::var_os("FEFW_DATA_DIR")
        .map(PathBuf::from)
        .or_else(|| AssetLocator::resolve_data_dir().ok())?;
    let catalog = data_root.join("en").join("catalog.rkyv");
    catalog.is_file().then_some(catalog)
}

#[test]
fn public_api_exposes_command_types_at_crate_root() {
    let cli = Cli::try_parse_from(["fefw-editor", "locales"]).expect("parse locales command");
    assert!(matches!(cli.command, Commands::Locales));

    let error = CliError::Integrity;
    assert_eq!(error.to_string(), "integrity check failed");

    let context = CommandContext {
        data_dir: || Ok(PathBuf::from("unused")),
    };
    let result = run(
        Commands::Detect,
        &context,
        &mut FailingWriter,
        &mut Vec::new(),
    );
    assert!(matches!(result, Err(CliError::Io(_))));
}

#[test]
fn clap_help_describes_catalog_archives_and_invalid_arguments_exit_with_status_two() {
    let output = Command::new(env!("CARGO_BIN_EXE_fefw-editor"))
        .arg("--help")
        .output()
        .expect("run fefw-editor --help");

    assert_eq!(output.status.code(), Some(0));
    let help = String::from_utf8(output.stdout).expect("help is UTF-8");
    assert!(help.contains("List discovered game catalog language archives"));
    assert!(!help.contains("i18n language bundles"));

    let output = Command::new(env!("CARGO_BIN_EXE_fefw-editor"))
        .arg("--version")
        .output()
        .expect("run fefw-editor --version");
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(
        String::from_utf8(output.stdout)
            .expect("version is UTF-8")
            .trim(),
        format!("fefw-editor {}", env!("CARGO_PKG_VERSION"))
    );

    let output = Command::new(env!("CARGO_BIN_EXE_fefw-editor"))
        .arg("unknown-command")
        .output()
        .expect("run fefw-editor with invalid argument");
    assert_eq!(output.status.code(), Some(2));
}

#[test]
fn report_write_failures_are_returned() {
    let temp_dir = TempDir::new("write_failure");
    let save_path = temp_dir.path.join("Auto");
    write_save(&save_path, &synthetic_save());

    let result = run(
        Commands::Verify { path: save_path },
        &context(temp_dir.path.join("data")),
        &mut FailingWriter,
        &mut Vec::new(),
    );
    assert!(
        matches!(result, Err(CliError::Io(error)) if error.kind() == io::ErrorKind::BrokenPipe)
    );
}

#[test]
fn data_dir_resolution_is_lazy_for_detect_and_verify() {
    let temp_dir = TempDir::new("lazy_data_dir");
    let save_path = temp_dir.path.join("Auto");
    write_save(&save_path, &synthetic_save());
    let context = CommandContext {
        data_dir: || Err(CliError::Integrity),
    };

    let mut stdout = Vec::new();
    let mut stderr = Vec::new();
    run(
        Commands::Verify { path: save_path },
        &context,
        &mut stdout,
        &mut stderr,
    )
    .expect("verify does not resolve catalog data");
    assert!(
        String::from_utf8(stdout)
            .expect("stdout is UTF-8")
            .contains("Container header and payload checksums match")
    );

    run(Commands::Detect, &context, &mut Vec::new(), &mut Vec::new())
        .expect("detect does not resolve catalog data");
}

#[test]
fn invalid_fefw_data_dir_exits_with_status_one_and_reports_override() {
    let temp_dir = TempDir::new("invalid_data_dir");
    let missing_dir = temp_dir.path.join("missing-data");

    let output = Command::new(env!("CARGO_BIN_EXE_fefw-editor"))
        .arg("locales")
        .env("FEFW_DATA_DIR", &missing_dir)
        .output()
        .expect("run fefw-editor locales");

    assert_eq!(output.status.code(), Some(1));
    let diagnostic = String::from_utf8(output.stderr).expect("stderr is UTF-8");
    assert!(diagnostic.contains("FEFW_DATA_DIR="));
    assert!(diagnostic.contains(missing_dir.to_str().expect("path is UTF-8")));
}

#[test]
fn fefw_data_dir_selects_catalog_archive_directory() {
    let temp_dir = TempDir::new("data_dir_override");
    let data_dir = temp_dir.path.join("custom-data");
    fs::create_dir_all(data_dir.join("custom-lang")).expect("create language directory");
    fs::write(data_dir.join("custom-lang/catalog.rkyv"), b"catalog")
        .expect("write catalog archive");

    let output = Command::new(env!("CARGO_BIN_EXE_fefw-editor"))
        .arg("locales")
        .env("FEFW_DATA_DIR", &data_dir)
        .output()
        .expect("run fefw-editor locales");

    assert_eq!(output.status.code(), Some(0));
    assert_eq!(
        String::from_utf8(output.stdout).expect("stdout is UTF-8"),
        "=== Available Game Catalog Languages ===\n  🌐 data/custom-lang/catalog.rkyv\n"
    );
}

#[test]
fn verify_returns_integrity_error_without_emitting_success() {
    let temp_dir = TempDir::new("verify");
    let save_path = temp_dir.path.join("Auto");
    let mut bytes = synthetic_save();
    bytes[0x10C] ^= 0xFF;
    write_save(&save_path, &bytes);

    let mut stdout = Vec::new();
    let mut stderr = Vec::new();
    let result = run(
        Commands::Verify {
            path: save_path.clone(),
        },
        &context(temp_dir.path.join("data")),
        &mut stdout,
        &mut stderr,
    );

    assert!(matches!(result, Err(CliError::Integrity)));
    assert!(stdout.is_empty(), "unexpected success output: {stdout:?}");
    let diagnostic = String::from_utf8(stderr).expect("stderr is UTF-8");
    assert!(diagnostic.contains("Integrity check issues detected"));
}

#[test]
fn verify_valid_save_succeeds() {
    let temp_dir = TempDir::new("verify_ok");
    let save_path = temp_dir.path.join("Auto");
    write_save(&save_path, &synthetic_save());

    let mut stdout = Vec::new();
    let mut stderr = Vec::new();
    run(
        Commands::Verify { path: save_path },
        &context(temp_dir.path.join("data")),
        &mut stdout,
        &mut stderr,
    )
    .expect("valid save verifies");

    assert!(
        String::from_utf8(stdout)
            .expect("stdout is UTF-8")
            .contains("Container header and payload checksums match")
    );
    assert!(stderr.is_empty());
}

#[test]
fn inspect_uses_available_catalog_for_unit_names() {
    let Some(workspace_catalog) = available_english_catalog() else {
        eprintln!(
            "SKIP inspect_uses_available_catalog_for_unit_names: no en/catalog.rkyv; \
             set FEFW_DATA_DIR or fetch the catalog data"
        );
        return;
    };
    let temp_dir = TempDir::new("inspect");
    let data_dir = temp_dir.path.join("data");
    fs::create_dir_all(data_dir.join("en")).expect("create language directory");
    if let Err(error) = fs::copy(workspace_catalog, data_dir.join("en/catalog.rkyv")) {
        eprintln!(
            "SKIP inspect_uses_available_catalog_for_unit_names: could not copy catalog: {error}"
        );
        return;
    }
    let save_path = temp_dir.path.join("Auto");
    write_save(&save_path, &synthetic_save());

    let mut stdout = Vec::new();
    run(
        Commands::Inspect { path: save_path },
        &context(data_dir),
        &mut stdout,
        &mut Vec::new(),
    )
    .expect("inspect synthetic save");

    let output = String::from_utf8(stdout).expect("stdout is UTF-8");
    assert!(output.contains("Units (0 Total)"));
    assert!(output.contains("Header FNV-1a32: OK"));
    assert!(
        output.contains("--- Catalog Bridge Topology ---"),
        "inspect must consume the shared converter rather than only report availability"
    );
    assert!(output.contains("regular slots: 999"));
    assert!(output.contains("fixed stack slots: 330"));
}

#[test]
fn inspect_reports_catalog_load_errors() {
    let temp_dir = TempDir::new("inspect_missing_catalog");
    let save_path = temp_dir.path.join("Auto");
    write_save(&save_path, &synthetic_save());

    let mut stdout = Vec::new();
    let result = run(
        Commands::Inspect { path: save_path },
        &context(temp_dir.path.join("missing-data")),
        &mut stdout,
        &mut Vec::new(),
    );

    assert!(matches!(result, Err(CliError::Asset(_))));
}

#[test]
fn locales_lists_catalog_archives_and_reports_missing_data_dir() {
    let temp_dir = TempDir::new("locales");
    let data_dir = temp_dir.path.join("data");
    fs::create_dir_all(data_dir.join("en")).expect("create language directory");
    fs::write(data_dir.join("en/catalog.rkyv"), b"catalog").expect("write catalog archive");
    fs::create_dir_all(data_dir.join("common")).expect("create common directory");

    let mut stdout = Vec::new();
    run(
        Commands::Locales,
        &context(data_dir),
        &mut stdout,
        &mut Vec::new(),
    )
    .expect("list locales");
    assert_eq!(
        String::from_utf8(stdout).expect("stdout is UTF-8"),
        "=== Available Game Catalog Languages ===\n  🌐 data/en/catalog.rkyv\n"
    );

    let missing = temp_dir.path.join("does-not-exist");
    let result = run(
        Commands::Locales,
        &context(missing),
        &mut Vec::new(),
        &mut Vec::new(),
    );
    assert!(matches!(result, Err(CliError::Io(error)) if error.kind() == io::ErrorKind::NotFound));
}

#[test]
fn verify_mismatch_exits_with_status_one() {
    let temp_dir = TempDir::new("verify_exit_code");
    let save_path = temp_dir.path.join("Auto");
    let mut bytes = synthetic_save();
    bytes[0x10C] ^= 0xFF;
    write_save(&save_path, &bytes);

    let output = Command::new(env!("CARGO_BIN_EXE_fefw-editor"))
        .arg("verify")
        .arg(save_path)
        .env("RUST_LOG", "error")
        .output()
        .expect("run fefw-editor verify");

    assert_eq!(output.status.code(), Some(1));
    assert!(
        output.stdout.is_empty(),
        "unexpected stdout diagnostics: {:?}",
        String::from_utf8_lossy(&output.stdout)
    );
    assert!(
        String::from_utf8(output.stderr)
            .expect("stderr is UTF-8")
            .contains("Integrity check issues detected")
    );
}

#[test]
fn missing_save_error_exits_with_status_one() {
    let temp_dir = TempDir::new("missing_save_exit_code");

    let output = Command::new(env!("CARGO_BIN_EXE_fefw-editor"))
        .arg("verify")
        .arg(temp_dir.path.join("missing"))
        .output()
        .expect("run fefw-editor verify");

    assert_eq!(output.status.code(), Some(1));
    assert!(
        String::from_utf8(output.stderr)
            .expect("stderr is UTF-8")
            .contains("error:")
    );
}

fn captured_history_file(name: &str, bytes: &[u8]) -> CapturedFile {
    let path_key =
        fefw_core::app::workspace::PathKey::from_relative_path(std::path::Path::new(name))
            .expect("relative path key");
    CapturedFile {
        file_id: fefw_core::app::workspace::FileId(1),
        path_key: path_key.clone(),
        display_path: path_key.display_path(),
        byte_len: bytes.len() as u64,
        content_sha256: content_sha256(bytes),
        bytes: bytes.to_vec(),
        capability: FileCapability::ReadOnlyRaw,
    }
}

#[test]
fn history_versions_reads_the_real_redb_repository() {
    use fefw_core::app::workspace::identity::WorkspaceId;
    use fefw_core::infra::history::HistoryRepository;

    let dir = TempDir::new("history_versions");
    let workspace_id = WorkspaceId(0x1234_5678);
    let history_dir = dir.path.join("history").join(workspace_id.to_string());
    {
        let mut repository =
            HistoryRepository::open(&history_dir, workspace_id).expect("history opens");
        let baseline = repository
            .publish_initial_baseline(&[captured_history_file("Auto", b"AUTO_V1")])
            .expect("publish baseline");
        let saved = repository
            .publish_version(
                fefw_core::infra::history::version::VersionSourceKind::Save,
                &[captured_history_file("Auto", b"AUTO_V2")],
                None,
                Some(42),
            )
            .expect("publish save version");
        let versions = repository.list_versions().expect("versions readable");
        assert_eq!(versions.len(), 2);
        let published = [baseline.version_id, saved.version_id];
        assert!(
            versions
                .iter()
                .all(|version| published.contains(&version.version_id)),
            "both committed versions are present"
        );
    }

    let mut stdout = Vec::new();
    run(
        Commands::History {
            history_dir: history_dir.clone(),
            workspace_id: workspace_id.0,
        },
        &CommandContext {
            data_dir: || Ok(dir.path.clone()),
        },
        &mut stdout,
        &mut Vec::new(),
    )
    .expect("history command succeeds");

    let payload: serde_json::Value = serde_json::from_slice(&stdout).expect("valid JSON");
    assert_eq!(payload["workspace_id"], workspace_id.0);
    let rows = payload["versions"]
        .as_array()
        .expect("versions array from the production redb reader");
    assert_eq!(
        rows.len(),
        2,
        "both committed versions must be listed: {payload}"
    );
    let kinds: Vec<&str> = rows
        .iter()
        .map(|row| row["source_kind"].as_str().expect("source kind"))
        .collect();
    assert!(
        kinds.contains(&"InitialBaseline") && kinds.contains(&"Save"),
        "initial baseline and save version must both be reported: {payload}"
    );
    assert!(
        rows.iter().all(|row| row["file_count"] == 1),
        "each version records its managed file: {payload}"
    );
    let save_row = rows
        .iter()
        .find(|row| row["source_kind"] == "Save")
        .expect("save row");
    assert_eq!(save_row["tx_id"], 42);
    assert_eq!(save_row["display_number"], 2);
}
