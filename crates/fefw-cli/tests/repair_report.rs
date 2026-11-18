//! Regression: a repair that is committed before the success report fails must be
//! reported distinctly so callers do not retry the write blindly.

use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use fefw_cli::{CliError, CommandContext, Commands, run};
use fefw_core::SaveError;
use fefw_core::domain::{CONVOY_CAPACITY, CarriedItem, ConvoyAggregate, ConvoySlot, SaveFile};
use fefw_core::infra::endian::{write_u16_le, write_u32_le};
use fefw_core::infra::hash::fnv1_32;
use fefw_core::infra::pointer::encode_ptr;

struct TempDir {
    path: PathBuf,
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

struct FailingWriter;

impl Write for FailingWriter {
    fn write(&mut self, _buf: &[u8]) -> io::Result<usize> {
        Err(io::Error::new(io::ErrorKind::BrokenPipe, "closed stream"))
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn context(data_dir: PathBuf) -> CommandContext<impl Fn() -> Result<PathBuf, CliError>> {
    CommandContext {
        data_dir: move || Ok(data_dir.clone()),
    }
}

/// A valid save containing a well-formed `Transporter` block, so `repair_convoy` succeeds
/// and reaches the post-commit report write.
fn repairable_save() -> Vec<u8> {
    let unit_size = 96;
    let pool_end = 12 + 2 * unit_size;
    let convoy_start = pool_end;
    let mut convoy_slots = vec![ConvoySlot::empty(); CONVOY_CAPACITY];
    convoy_slots[0] = ConvoySlot::new(5, CarriedItem::normal(0x5001));
    convoy_slots[1] = ConvoySlot::new(10, CarriedItem::normal(0x5002));
    let mut convoy_body = ConvoyAggregate::serialize_slots(&convoy_slots);
    while !convoy_body.len().is_multiple_of(4) {
        convoy_body.push(0);
    }
    let convoy_end = convoy_start + 4 + convoy_body.len();
    let user_start = convoy_end;
    let first_map = user_start + 32;
    let second_map = first_map + 12;
    let header_start = second_map + 20;
    let table = header_start + 32;
    let mut payload = vec![0; table + 32];
    write_u32_le(&mut payload[0..4], encode_ptr(table, 4));
    write_u32_le(&mut payload[4..8], encode_ptr(pool_end, 0));
    write_u16_le(&mut payload[10..12], 2);
    for (index, &pid) in [0x1111_2222u32, 0x1111_2222].iter().enumerate() {
        let start = 12 + index * unit_size;
        let end = start + unit_size;
        write_u32_le(&mut payload[start..start + 4], encode_ptr(end, 0));
        write_u16_le(&mut payload[start + 4..start + 6], 36);
        write_u32_le(&mut payload[start + 10..start + 14], pid);
        write_u32_le(&mut payload[start + 14..start + 18], 0x3333_4444);
        payload[start + 59] = 1;
        write_u16_le(&mut payload[start + 64..start + 66], 20);
        write_u16_le(&mut payload[start + 66..start + 68], 20);
        payload[start + 76] = 2;
        payload[start + 77] = 0;
        write_u16_le(&mut payload[start + 78..start + 80], 400);
        payload[start + 80] = 1;
        write_u16_le(&mut payload[start + 81..start + 83], 800);
        let section = start + 84;
        write_u32_le(&mut payload[start + 72..start + 76], encode_ptr(section, 0));
        write_u32_le(&mut payload[section..section + 4], u32::MAX);
        write_u32_le(&mut payload[section + 8..section + 12], encode_ptr(end, 0));
    }
    write_u32_le(
        &mut payload[convoy_start..convoy_start + 4],
        encode_ptr(convoy_end, 0),
    );
    payload[convoy_start + 4..convoy_end].copy_from_slice(&convoy_body);
    write_u32_le(
        &mut payload[user_start..user_start + 4],
        encode_ptr(header_start, 0),
    );
    payload[user_start + 4] = 23;
    write_u32_le(&mut payload[user_start + 10..user_start + 14], 100);
    write_u32_le(&mut payload[user_start + 14..user_start + 18], 200);
    write_u32_le(&mut payload[user_start + 19..user_start + 23], 300);
    for (start, end, entries) in [
        (first_map, second_map, &[(0xABCD_0101_u32, 7_u8)][..]),
        (
            second_map,
            header_start,
            &[(0xAABB_CCDE_u32, 1_u8), (0xAABB_CCDE, 9)][..],
        ),
    ] {
        write_u32_le(&mut payload[start..start + 4], encode_ptr(end, 0));
        write_u16_le(&mut payload[start + 5..start + 7], entries.len() as u16);
        for (index, (hash, value)) in entries.iter().enumerate() {
            let at = start + 7 + index * 5;
            write_u32_le(&mut payload[at..at + 4], *hash);
            payload[at + 4] = *value;
        }
    }
    write_u32_le(
        &mut payload[header_start..header_start + 4],
        encode_ptr(table, 0),
    );
    payload[header_start + 12] = 15;
    payload[header_start + 13] = 1;
    for (i, (name, start)) in [
        ("UnitPool", 4),
        ("Transporter", convoy_start),
        ("GameUserData", user_start),
        ("Header", header_start),
    ]
    .into_iter()
    .enumerate()
    {
        let at = table + i * 8;
        write_u32_le(&mut payload[at..at + 4], fnv1_32(name.as_bytes()));
        write_u32_le(&mut payload[at + 4..at + 8], encode_ptr(start, 0));
    }
    SaveFile::from_payload(payload)
        .expect("synthetic payload")
        .to_bytes(3)
        .expect("synthetic container")
}

#[test]
fn repair_after_commit_report_failure_is_reported_distinctly() {
    let temp_dir = TempDir::new("repair_report_after_commit");
    let save_path = temp_dir.path.join("Auto");
    let original = repairable_save();
    fs::write(&save_path, &original).expect("write repairable save");

    let result = run(
        Commands::RepairConvoy {
            path: save_path.clone(),
        },
        &context(temp_dir.path.join("data")),
        &mut FailingWriter,
        &mut Vec::new(),
    );

    match result {
        Err(CliError::RepairReportAfterCommit { path, .. }) => {
            assert_eq!(
                path, save_path,
                "the reported path must be the committed target"
            )
        }
        other => panic!("expected RepairReportAfterCommit, got {other:?}"),
    }

    // The repair was committed: the target changed and its one-time .bak holds the original.
    let after = fs::read(&save_path).expect("read repaired save");
    assert_ne!(
        after, original,
        "repair must have been written before reporting"
    );
    let bak = fs::read(format!("{}.bak", save_path.display())).expect("read .bak");
    assert_eq!(bak, original, "the one-time backup must equal the original");
}

/// A save whose only block is `Header`, but whose bytes look like a damaged convoy. The
/// repair must not rewrite it just because a global fallback finds those bytes.
fn header_only_with_convoy_bytes() -> Vec<u8> {
    const TABLE_OFFSET: usize = 64;
    let mut payload = vec![0u8; TABLE_OFFSET + 8];
    write_u32_le(&mut payload[0..4], encode_ptr(TABLE_OFFSET, 1));
    write_u32_le(&mut payload[4..8], encode_ptr(TABLE_OFFSET, 0));
    payload[8] = 1; // convoy-like tag inside Header
    write_u16_le(&mut payload[9..11], 5);
    write_u32_le(
        &mut payload[TABLE_OFFSET..TABLE_OFFSET + 4],
        fnv1_32(b"Header"),
    );
    write_u32_le(
        &mut payload[TABLE_OFFSET + 4..TABLE_OFFSET + 8],
        encode_ptr(4, 0),
    );
    SaveFile::from_payload(payload)
        .expect("synthetic payload")
        .to_bytes(19)
        .expect("synthetic container")
}

#[test]
fn repair_does_not_rewrite_convoy_like_bytes_outside_transporter() {
    let temp_dir = TempDir::new("repair_header_only");
    let save_path = temp_dir.path.join("Auto");
    let original = header_only_with_convoy_bytes();
    fs::write(&save_path, &original).expect("write header-only save");

    let result = run(
        Commands::RepairConvoy {
            path: save_path.clone(),
        },
        &context(temp_dir.path.join("data")),
        &mut Vec::new(),
        &mut Vec::new(),
    );

    match result {
        Err(CliError::Save(SaveError::BlockNotFound(_))) => {}
        other => panic!("expected BlockNotFound, got {other:?}"),
    }
    assert_eq!(
        fs::read(&save_path).expect("read target"),
        original,
        "a Header-only save must be left byte-identical"
    );
    assert!(
        !Path::new(&format!("{}.bak", save_path.display())).exists(),
        "no backup must be created for a rejected repair"
    );
    let leftover_tmp = fs::read_dir(&temp_dir.path)
        .expect("list directory")
        .filter_map(Result::ok)
        .any(|entry| entry.file_name().to_string_lossy().ends_with(".tmp"));
    assert!(
        !leftover_tmp,
        "a rejected repair must leave no temporary file"
    );
}
