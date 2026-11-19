//! Bounded identifier/kind scan for Nintendo Switch RomFS `GameData/Item.bin`.
//!
//! Reads embedded item identifiers and their native type bytes using `ItemKind::from_raw_type`.

use std::collections::HashMap;

use fefw_assets::ItemKind;

use crate::diagnostics::{ExtractionReport, preview};

const STAGE: &str = "romfs";

/// Binary table reader for `GameData/Item.bin`.
pub struct ItemTableReader;

impl ItemTableReader {
    /// Decode embedded item identifiers and native kinds from raw `Item.bin` bytes.
    pub fn parse_bytes(raw: &[u8], report: &mut ExtractionReport) -> HashMap<String, ItemKind> {
        let mut map = HashMap::new();
        let mut cursor: usize = 0;
        while let Some(window) = raw.get(cursor..cursor.saturating_add(4)) {
            if window != b"IID_" && window != b"MIID" {
                cursor += 1;
                continue;
            }
            let start = cursor;
            let mut end = cursor + 4;
            while end < raw.len() && raw[end] != 0 && raw[end].is_ascii_graphic() {
                end += 1;
            }
            let iid = String::from_utf8_lossy(&raw[start..end]);
            if end >= raw.len() {
                // The identifier runs to the end of the buffer with no terminator.
                report.failed(
                    STAGE,
                    "truncated_item_kind",
                    "skipping item identifier",
                    format!("offset={start}, id={}", preview(&iid)),
                );
                cursor = end;
                continue;
            }
            if raw[end] != 0 {
                // A non-NUL, non-graphic byte where the terminator belongs means the
                // record is malformed; never treat the following byte as a type code.
                report.failed(
                    STAGE,
                    "malformed_item_terminator",
                    "skipping item identifier",
                    format!(
                        "offset={start}, id={}, byte={:#04x}",
                        preview(&iid),
                        raw[end]
                    ),
                );
                cursor = end.saturating_add(1);
                continue;
            }
            if !iid.starts_with("IID_") && !iid.starts_with("MIID_") {
                cursor = end.saturating_add(1);
                continue;
            }
            let Some(type_byte) = raw.get(end.saturating_add(1)).copied() else {
                report.failed(
                    STAGE,
                    "truncated_item_kind",
                    "skipping item identifier",
                    format!("offset={start}, id={}", preview(&iid)),
                );
                cursor = end.saturating_add(1);
                continue;
            };
            let kind = ItemKind::from_raw_type(type_byte);
            map.entry(iid.into_owned()).or_insert(kind);
            cursor = end.saturating_add(1);
        }

        map
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_synthetic_item_bin_table() {
        let mut buf = vec![0; 8];
        buf.extend_from_slice(b"IID_IRON_SWORD\0");
        buf.push(0);
        buf.extend_from_slice(b"IID_SILVER_LANCE\0");
        buf.push(1);

        let mut report = ExtractionReport::default();
        let map = ItemTableReader::parse_bytes(&buf, &mut report);
        assert_eq!(map.get("IID_IRON_SWORD"), Some(&ItemKind::Sword));
        assert_eq!(map.get("IID_SILVER_LANCE"), Some(&ItemKind::Lance));
    }

    #[test]
    fn test_parse_truncated_item_identifier_is_diagnosed() {
        let mut report = ExtractionReport::default();
        let map = ItemTableReader::parse_bytes(b"xxxxIID_IRON", &mut report);
        assert!(map.is_empty());
        assert_eq!(report.count_for(STAGE, "truncated_item_kind"), 1);
    }

    #[test]
    fn test_parse_malformed_item_terminator_is_diagnosed() {
        // A non-NUL, non-graphic separator where the terminator belongs must not be
        // treated as the preceding name followed by a native type code.
        let mut buf = Vec::new();
        buf.extend_from_slice(b"IID_IRON_SWORD");
        buf.push(0x01);
        buf.push(3);
        let mut report = ExtractionReport::default();
        let map = ItemTableReader::parse_bytes(&buf, &mut report);
        assert!(map.is_empty());
        assert_eq!(report.count_for(STAGE, "malformed_item_terminator"), 1);
    }

    #[test]
    fn test_parse_structured_item_bin_table() {
        let mut buf = Vec::new();
        buf.extend_from_slice(&2u32.to_le_bytes());
        buf.extend_from_slice(&32u32.to_le_bytes());

        let mut sword = [0u8; 32];
        let name = b"IID_IRON_SWORD";
        sword[..name.len()].copy_from_slice(name);
        sword[name.len() + 1] = 0;
        buf.extend_from_slice(&sword);

        let mut lance = [0u8; 32];
        let name = b"IID_SILVER_LANCE";
        lance[..name.len()].copy_from_slice(name);
        lance[name.len() + 1] = 1;
        buf.extend_from_slice(&lance);

        let mut report = ExtractionReport::default();
        let map = ItemTableReader::parse_bytes(&buf, &mut report);
        assert_eq!(map.get("IID_IRON_SWORD"), Some(&ItemKind::Sword));
        assert_eq!(map.get("IID_SILVER_LANCE"), Some(&ItemKind::Lance));
    }

    #[test]
    fn test_parse_ignores_bare_miid_marker() {
        let mut report = ExtractionReport::default();
        let map = ItemTableReader::parse_bytes(b"MIID\0\x01", &mut report);
        assert!(map.is_empty());
    }
}
