//! Deterministic save fixtures; no developer save directory is required.

// Each integration test includes this module independently and consumes only
// the fixture surface it needs.
#![allow(dead_code)]

use fefw_core::domain::{CONVOY_CAPACITY, CarriedItem, ConvoyAggregate, ConvoySlot, SaveFile};
use fefw_core::infra::endian::{write_u16_le, write_u32_le};
use fefw_core::infra::hash::fnv1_32;
use fefw_core::infra::pointer::encode_ptr;
use fefw_ui::application::storage::workspace_reader::WorkspaceReader;
use fefw_ui::application::workspace::{
    CoveragePolicy, FolderGeneration, SessionId, WorkspaceApplication, WorkspaceId,
};

pub fn save_bytes() -> Vec<u8> {
    // Deliberately duplicate PID: record identity must not be inferred from it.
    save_bytes_with_pids([0x1111_2222, 0x1111_2222])
}

/// Build the two-unit fixture with explicit person ids (for uniqueness regressions).
pub fn save_bytes_with_pids(pids: [u32; 2]) -> Vec<u8> {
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
    for (index, &pid) in pids.iter().enumerate() {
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

pub fn workspace() -> (tempfile::TempDir, WorkspaceApplication) {
    workspace_from_bytes(&save_bytes())
}

pub fn workspace_from_bytes(bytes: &[u8]) -> (tempfile::TempDir, WorkspaceApplication) {
    let directory = tempfile::tempdir().expect("workspace directory");
    std::fs::write(directory.path().join("Auto"), bytes).expect("write fixture");
    let capture = WorkspaceReader::with_default_config()
        .capture_workspace(
            directory.path(),
            WorkspaceId::new(),
            FolderGeneration::initial(),
            &CoveragePolicy::managed_files_v2(),
        )
        .expect("capture fixture");
    let session =
        WorkspaceApplication::from_captured(capture, SessionId::new()).expect("fixture session");
    (directory, session)
}

/// Applies setup-only fixture mutations through the production candidate
/// validation boundary without exposing mutable document internals.
pub trait SessionFixtureExt {
    fn edit_working_save(
        &mut self,
        file_id: fefw_ui::application::workspace::FileId,
        edit: impl FnOnce(&mut SaveFile),
    ) -> std::result::Result<(), String>;
}

impl SessionFixtureExt for WorkspaceApplication {
    fn edit_working_save(
        &mut self,
        file_id: fefw_ui::application::workspace::FileId,
        edit: impl FnOnce(&mut SaveFile),
    ) -> std::result::Result<(), String> {
        let mut next = self
            .document(file_id)
            .and_then(|document| document.working_save())
            .cloned()
            .ok_or_else(|| format!("document {file_id} is not domain editable"))?;
        edit(&mut next);
        self.replace_working_save_for_test(file_id, next)
            .map_err(|error| error.to_string())
    }
}
