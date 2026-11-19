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
    assert!(out.join("en").join("catalog.rkyv").exists());
    assert!(!log.contains("missing_localized_names"));

    fs::remove_dir_all(root).expect("clean up test RomFS");
}

#[test]
fn test_native_item_table_sets_item_kind() {
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("system clock before UNIX epoch")
        .as_nanos();
    let root = std::env::temp_dir().join(format!(
        "fefw_extractor_item_table_{}_{}",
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

    let mut item_table = vec![0; 8];
    item_table.extend_from_slice(b"IID_IRON_SWORD\0");
    item_table.push(0);
    fs::write(game_data_dir.join("Item.bin"), item_table).expect("write Item.bin");
    fs::write(game_data_dir.join("tables.bin"), b"IID_IRON_SWORD\0").expect("write GameData table");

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
        .env("RUST_LOG", "fefw_extractor=info")
        .env("NO_COLOR", "1")
        .output()
        .expect("run fefw-extractor");

    let log = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(output.status.success(), "extractor failed:\n{log}");
    let bytes = fs::read(out.join("en").join("catalog.rkyv")).expect("read catalog.rkyv");
    let archived = rkyv::access::<
        fefw_assets::catalog::ArchivedLanguageCatalogArchive,
        rkyv::rancor::Error,
    >(&bytes)
    .expect("catalog.rkyv must be a valid language archive");
    let item = archived
        .items
        .iter()
        .find(|entry| entry.name.as_str() == "IID_IRON_SWORD")
        .expect("IID_IRON_SWORD must be exported as an item");
    assert_eq!(
        item.kind.as_str(),
        "Sword",
        "native item kind missing from the exported archive"
    );

    fs::remove_dir_all(root).expect("clean up test RomFS");
}

#[test]
fn test_miid_only_item_keeps_native_kind_for_derived_iid() {
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("system clock before UNIX epoch")
        .as_nanos();
    let root = std::env::temp_dir().join(format!(
        "fefw_extractor_miid_alias_{}_{}",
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

    // Item.bin records only the MIID_ key with native type 1 (Lance). Extraction derives
    // the canonical IID_ identifier from it; the alias lookup must keep the native kind.
    let mut item_table = vec![0; 8];
    item_table.extend_from_slice(b"MIID_PROBE_ITEM\0");
    item_table.push(1);
    fs::write(game_data_dir.join("Item.bin"), item_table).expect("write Item.bin");
    fs::write(game_data_dir.join("tables.bin"), b"MIID_PROBE_ITEM\0")
        .expect("write GameData table");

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
        .env("RUST_LOG", "fefw_extractor=info")
        .env("NO_COLOR", "1")
        .output()
        .expect("run fefw-extractor");

    let log = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(output.status.success(), "extractor failed:\n{log}");
    let bytes = fs::read(out.join("en").join("catalog.rkyv")).expect("read catalog.rkyv");
    let archived = rkyv::access::<
        fefw_assets::catalog::ArchivedLanguageCatalogArchive,
        rkyv::rancor::Error,
    >(&bytes)
    .expect("catalog.rkyv must be a valid language archive");

    for name in ["MIID_PROBE_ITEM", "IID_PROBE_ITEM"] {
        let item = archived
            .items
            .iter()
            .find(|entry| entry.name.as_str() == name)
            .unwrap_or_else(|| panic!("{name} must be exported as an item"));
        assert_eq!(
            item.kind.as_str(),
            "Lance",
            "{name} must keep the native MIID_ item kind"
        );
    }

    fs::remove_dir_all(root).expect("clean up test RomFS");
}

#[test]
fn test_fatal_language_filter_failure_exits_nonzero() {
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("system clock before UNIX epoch")
        .as_nanos();
    let root = std::env::temp_dir().join(format!(
        "fefw_extractor_missing_lang_{}_{}",
        std::process::id(),
        nonce
    ));
    let rom = root.join("romfs");
    let out = root.join("out");
    fs::create_dir_all(rom.join("Msg").join("en")).expect("create Msg/en");
    fs::create_dir_all(rom.join("GameData")).expect("create GameData");
    fs::create_dir_all(&out).expect("create output directory");

    let binary = std::env::var("CARGO_BIN_EXE_fefw-extractor")
        .expect("cargo should expose the fefw-extractor binary path");
    let output = Command::new(binary)
        .arg("extract")
        .arg("--rom")
        .arg(&rom)
        .arg("--out")
        .arg(&out)
        .arg("--lang")
        .arg("de")
        .env("RUST_LOG", "fefw_extractor=info")
        .env("NO_COLOR", "1")
        .output()
        .expect("run fefw-extractor");

    let log = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(!output.status.success(), "extractor unexpectedly succeeded");
    assert_eq!(output.status.code(), Some(1), "fatal exit status:\n{log}");
    assert!(
        log.contains("language_not_found"),
        "missing fatal log:\n{log}"
    );
    assert!(
        log.contains("extraction field failed"),
        "missing error-level fatal diagnostic:\n{log}"
    );
    assert!(
        !log.contains("extraction_aborted"),
        "duplicate fatal log emitted:\n{log}"
    );
    assert!(!out.join("en").exists());

    fs::remove_dir_all(root).expect("clean up test RomFS");
}

#[test]
fn test_reserved_common_language_does_not_write_common_data() {
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("system clock before UNIX epoch")
        .as_nanos();
    let root = std::env::temp_dir().join(format!(
        "fefw_extractor_common_lang_{}_{}",
        std::process::id(),
        nonce
    ));
    let rom = root.join("romfs");
    let out = root.join("out");
    fs::create_dir_all(rom.join("Msg").join("common")).expect("create Msg/common");
    fs::create_dir_all(rom.join("GameData")).expect("create GameData");
    fs::create_dir_all(out.join("common")).expect("create reserved output directory");
    fs::write(out.join("common").join("common.rkyv"), b"tracked").expect("write common.rkyv");

    let binary = std::env::var("CARGO_BIN_EXE_fefw-extractor")
        .expect("cargo should expose the fefw-extractor binary path");
    let output = Command::new(binary)
        .arg("extract")
        .arg("--rom")
        .arg(&rom)
        .arg("--out")
        .arg(&out)
        .arg("--lang")
        .arg("common")
        .env("RUST_LOG", "fefw_extractor=info")
        .env("NO_COLOR", "1")
        .output()
        .expect("run fefw-extractor");

    let log = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(!output.status.success(), "extractor unexpectedly succeeded");
    assert_eq!(output.status.code(), Some(1), "fatal exit status:\n{log}");
    assert!(
        log.contains("unsafe_language_code"),
        "missing guard:\n{log}"
    );
    assert_eq!(
        fs::read_dir(out.join("common"))
            .expect("read common directory")
            .count(),
        1
    );

    fs::remove_dir_all(root).expect("clean up test RomFS");
}
