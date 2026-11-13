//! Binary codec for Nintendo Switch RomFS `GameData/Item.bin` tables.
//!
//! Directly decodes native engine binary tables using `ItemKind::from_raw_type`.

use std::collections::HashMap;
use std::path::Path;

use fefw_assets::ItemKind;

/// Binary table reader for `GameData/Item.bin`.
pub struct ItemTableReader;

impl ItemTableReader {
    /// Read and decode `GameData/Item.bin` from disk.
    ///
    /// Returns a map from canonical entity identifier string (e.g. `"IID_IRON_SWORD"`)
    /// to strongly-typed [`ItemKind`].
    pub fn parse_file(path: &Path) -> HashMap<String, ItemKind> {
        let Ok(raw) = std::fs::read(path) else {
            return HashMap::new();
        };
        Self::parse_bytes(&raw)
    }

    /// Decode raw bytes of `Item.bin`.
    pub fn parse_bytes(raw: &[u8]) -> HashMap<String, ItemKind> {
        let mut map = HashMap::new();
        if raw.len() < 8 {
            return map;
        }

        // Try standard table header: count (u32 LE), stride (u32 LE)
        let count = u32::from_le_bytes([raw[0], raw[1], raw[2], raw[3]]) as usize;
        let stride = u32::from_le_bytes([raw[4], raw[5], raw[6], raw[7]]) as usize;

        if stride >= 4 && count > 0 && 8 + count.saturating_mul(stride) <= raw.len() {
            // Structured table with fixed stride
            for i in 0..count {
                let entry_start = 8 + i * stride;
                let entry = &raw[entry_start..entry_start + stride];
                // Extract null-terminated IID string from entry
                if let Some(null_pos) = entry.iter().position(|&b| b == 0)
                    && null_pos >= 3
                    && let Ok(iid) = std::str::from_utf8(&entry[..null_pos])
                    && (iid.starts_with("IID_") || iid.starts_with("MIID_"))
                {
                    // Weapon type discriminant is stored right after identifier padding
                    let type_byte = entry.get(null_pos + 1).copied().unwrap_or(0xFF);
                    map.insert(iid.to_string(), ItemKind::from_raw_type(type_byte));
                }
            }
        }

        // Also scan for embedded IID records with binary attributes
        let mut cursor = 0;
        while cursor + 4 < raw.len() {
            if &raw[cursor..cursor + 4] == b"IID_" {
                let start = cursor;
                let mut end = cursor + 4;
                while end < raw.len() && raw[end] != 0 && raw[end].is_ascii_graphic() {
                    end += 1;
                }
                if let Ok(iid) = std::str::from_utf8(&raw[start..end]) {
                    // Following the null-terminator is the binary metadata struct
                    let type_byte = raw.get(end + 1).copied().unwrap_or(0xFF);
                    let kind = ItemKind::from_raw_type(type_byte);
                    map.entry(iid.to_string()).or_insert(kind);
                }
                cursor = end;
            } else {
                cursor += 1;
            }
        }

        map
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_synthetic_item_bin_table() {
        let mut buf = Vec::new();
        // Header: count = 2, stride = 32
        buf.extend_from_slice(&2u32.to_le_bytes());
        buf.extend_from_slice(&32u32.to_le_bytes());

        // Entry 1: "IID_IRON_SWORD\0", raw_type = 0 (Sword)
        let mut entry1 = [0u8; 32];
        let name1 = b"IID_IRON_SWORD";
        entry1[..name1.len()].copy_from_slice(name1);
        entry1[name1.len()] = 0;
        entry1[name1.len() + 1] = 0; // Sword
        buf.extend_from_slice(&entry1);

        // Entry 2: "IID_SILVER_LANCE\0", raw_type = 1 (Lance)
        let mut entry2 = [0u8; 32];
        let name2 = b"IID_SILVER_LANCE";
        entry2[..name2.len()].copy_from_slice(name2);
        entry2[name2.len()] = 0;
        entry2[name2.len() + 1] = 1; // Lance
        buf.extend_from_slice(&entry2);

        let map = ItemTableReader::parse_bytes(&buf);
        assert_eq!(map.get("IID_IRON_SWORD"), Some(&ItemKind::Sword));
        assert_eq!(map.get("IID_SILVER_LANCE"), Some(&ItemKind::Lance));
    }
}
