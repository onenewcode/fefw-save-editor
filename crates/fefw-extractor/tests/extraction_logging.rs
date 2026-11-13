use std::fs;
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

#[test]
fn test_extraction_logs_skipped_and_failed_fields() {
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("system clock before UNIX epoch")
        .as_nanos();
    let root = std::env::temp_dir().join(format!(
        "fefw_extractor_logging_{}_{}",
        std::process::id(),
        nonce
    ));
    let rom = root.join("romfs");
    let msg_dir = rom.join("Msg").join("en");
    let game_data_dir = rom.join("GameData");
    let out = root.join("out");

    fs::create_dir_all(&msg_dir).expect("create Msg/en");
    fs::create_dir_all(&game_data_dir).expect("create GameData");
    fs::create_dir_all(&out).expect("create output directory");
    fs::write(msg_dir.join("broken.msbt"), b"not-an-msbt").expect("write broken MSBT");

    let mut game_data = Vec::new();
    game_data.extend_from_slice(b"IID_IRON_SWORD\0");
    game_data.extend_from_slice(b"UNKNOWN_FIELD\0");
    fs::write(game_data_dir.join("tables.bin"), &game_data).expect("write GameData table");

    let binary = std::env::var("CARGO_BIN_EXE_fefw-extractor")
        .expect("cargo should expose the fefw-extractor binary path");
    let output = Command::new(binary)
        .arg("extract")
        .arg("--rom")
        .arg(&rom)
        .arg("--out")
        .arg(&out)
        .arg("--lang")
        .arg("en")
        .arg("--format")
        .arg("yaml")
        .env("RUST_LOG", "fefw_extractor=info")
        .env("NO_COLOR", "1")
        .output()
        .expect("run fefw-extractor");

    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    let log = format!("{stdout}{stderr}");

    assert!(output.status.success(), "extractor failed:\n{log}");
    for expected in [
        "extraction diagnostics summary",
        "missing_ja_baseline",
        "open_failed",
        "empty_message_catalog",
        "missing_localized_name",
        "unclassified_identifier",
        "native_item_table_unavailable",
        "extraction diagnostic count",
        "extraction diagnostic example",
    ] {
        assert!(
            log.contains(expected),
            "missing {expected} in extraction logs:\n{log}"
        );
    }
    assert!(out.join("en").join("items.yml").exists());

    fs::remove_dir_all(root).expect("clean up test RomFS");
}
