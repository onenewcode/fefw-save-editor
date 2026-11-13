#![allow(dead_code, clippy::chunks_exact_to_as_chunks)]

//! Nintendo Switch MSBT (Message Binary Text) format parser.
//!
//! Decodes `Msg/<lang>/*.msbt.zst` and uncompressed `.msbt` files.
//! Parses `LBL1` (Label Table) and `TXT2` (Text Table) blocks to extract
//! message IDs (e.g. `MIID_IronSword`) and localized strings.

use std::collections::HashMap;
use std::io::Read;
use std::path::Path;

use fefw_core::infra::endian::{read_u16_le, read_u32_le};
use fefw_core::{Result, SaveError};

/// Parsed MSBT message collection mapping labels to text strings.
#[derive(Debug, Clone, Default)]
pub struct MsbtFile {
    pub messages: HashMap<String, String>,
}

impl MsbtFile {
    /// Read and parse an MSBT file from disk, automatically decompressing Zstandard if `.zst`.
    pub fn open(path: impl AsRef<Path>) -> Result<Self> {
        let path = path.as_ref();
        let raw = std::fs::read(path)?;
        let bytes = if path.extension().and_then(|e| e.to_str()) == Some("zst")
            || raw.starts_with(&[0x28, 0xB5, 0x2F, 0xFD])
        {
            let mut decoder = zstd::stream::Decoder::new(&raw[..])?;
            let mut decompressed = Vec::new();
            decoder.read_to_end(&mut decompressed)?;
            decompressed
        } else {
            raw
        };

        Self::parse(&bytes)
    }

    /// Parse raw MSBT binary buffer.
    pub fn parse(raw: &[u8]) -> Result<Self> {
        if raw.len() < 32 || (&raw[0..8] != b"MsgStdBn" && &raw[0..8] != b"MsgStrt2") {
            return Err(SaveError::Corrupted(
                "Not an MSBT file (expected MsgStdBn or MsgStrt2 header)".to_string(),
            ));
        }

        let is_utf16 = raw.get(0x0C) == Some(&1) || raw.get(0x0A) == Some(&1);

        // Find LBL1 and TXT2 sections
        let lbl_pos = raw
            .windows(4)
            .position(|w| w == b"LBL1")
            .ok_or_else(|| SaveError::Corrupted("Missing LBL1 block in MSBT".to_string()))?;
        let txt_pos = raw
            .windows(4)
            .position(|w| w == b"TXT2")
            .ok_or_else(|| SaveError::Corrupted("Missing TXT2 block in MSBT".to_string()))?;

        // Parse LBL1 section
        let lbl_body = lbl_pos + 16;
        if lbl_body + 4 > raw.len() {
            return Err(SaveError::Corrupted("Malformed LBL1 block".to_string()));
        }

        let num_buckets = read_u32_le(&raw[lbl_body..lbl_body + 4]) as usize;
        let mut labels = HashMap::new();

        for k in 0..num_buckets {
            let entry_off = lbl_body + 4 + 8 * k;
            if entry_off + 8 > raw.len() {
                break;
            }
            let count = read_u32_le(&raw[entry_off..entry_off + 4]) as usize;
            let offset = read_u32_le(&raw[entry_off + 4..entry_off + 8]) as usize;
            let mut at = lbl_body + offset;

            for _ in 0..count {
                if at >= raw.len() {
                    break;
                }
                let str_len = raw[at] as usize;
                if at + 1 + str_len + 4 > raw.len() {
                    break;
                }
                let name = String::from_utf8_lossy(&raw[at + 1..at + 1 + str_len]).to_string();
                let txt_index = read_u32_le(&raw[at + 1 + str_len..at + 1 + str_len + 4]);
                labels.insert(name, txt_index);
                at += 1 + str_len + 4;
            }
        }

        // Parse TXT2 section
        let txt_body = txt_pos + 16;
        if txt_body + 4 > raw.len() {
            return Err(SaveError::Corrupted("Malformed TXT2 block".to_string()));
        }
        let txt_count = read_u32_le(&raw[txt_body..txt_body + 4]) as usize;
        let mut texts = Vec::with_capacity(txt_count);

        for k in 0..txt_count {
            let entry_off = txt_body + 4 + 4 * k;
            if entry_off + 4 > raw.len() {
                break;
            }
            let str_start = txt_body + read_u32_le(&raw[entry_off..entry_off + 4]) as usize;
            if str_start >= raw.len() {
                texts.push(String::new());
                continue;
            }

            let text = if is_utf16 {
                let mut end = str_start;
                while end + 1 < raw.len() && (raw[end] != 0 || raw[end + 1] != 0) {
                    end += 2;
                }
                let mut chars = Vec::new();
                let mut p = str_start;
                while p + 1 < end {
                    let code = read_u16_le(&raw[p..p + 2]);
                    if code == 0x000E {
                        // MSBT control tag: group(u16), type(u16), arg_len_bytes(u16)
                        if p + 8 <= end {
                            let arg_len = read_u16_le(&raw[p + 6..p + 8]) as usize;
                            p += 8 + arg_len;
                        } else {
                            break;
                        }
                    } else {
                        chars.push(code);
                        p += 2;
                    }
                }
                String::from_utf16_lossy(&chars).trim().to_string()
            } else {
                let end = raw[str_start..]
                    .iter()
                    .position(|&b| b == 0)
                    .map(|p| str_start + p)
                    .unwrap_or(raw.len());
                let mut bytes = Vec::new();
                let mut p = str_start;
                while p < end {
                    if raw[p] == 0x0E {
                        if p + 7 <= end {
                            let arg_len = read_u16_le(&raw[p + 5..p + 7]) as usize;
                            p += 7 + arg_len;
                        } else {
                            break;
                        }
                    } else {
                        bytes.push(raw[p]);
                        p += 1;
                    }
                }
                String::from_utf8_lossy(&bytes).trim().to_string()
            };

            texts.push(text);
        }

        // Map labels to texts
        let mut messages = HashMap::new();
        for (name, idx) in labels {
            if let Some(txt) = texts.get(idx as usize) {
                messages.insert(name, txt.clone());
            }
        }

        Ok(Self { messages })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_msbt_utf16_and_control_tags() {
        // Construct a synthetic MSBT with MsgStrt2, UTF-16 BOM, LBL1, and TXT2
        let mut raw = Vec::new();
        raw.extend_from_slice(b"MsgStrt2"); // 0..8
        raw.extend_from_slice(&[0xFF, 0xFE]); // 8..10 BOM
        raw.extend_from_slice(&[0, 0]); // 10..12
        raw.extend_from_slice(&[1, 0, 0, 0]); // 12..16 encoding = 1
        raw.resize(32, 0); // 16..32 rest of header

        // LBL1 section
        let _lbl_start = raw.len();
        raw.extend_from_slice(b"LBL1");
        raw.extend_from_slice(&[0; 12]); // 16-byte section header
        let _lbl_body = raw.len();
        raw.extend_from_slice(&1u32.to_le_bytes()); // 1 bucket
        let entry_off = 4 + 8; // offset from lbl_body to entries
        raw.extend_from_slice(&1u32.to_le_bytes()); // count = 1
        raw.extend_from_slice(&(entry_off as u32).to_le_bytes()); // offset

        // Label entry: len(u8), name, txt_index(u32)
        let label_name = b"MIID_IronSword";
        raw.push(label_name.len() as u8);
        raw.extend_from_slice(label_name);
        raw.extend_from_slice(&0u32.to_le_bytes()); // index 0

        // Pad to 16-byte boundary
        while raw.len() % 16 != 0 {
            raw.push(0);
        }

        // TXT2 section
        let _txt_start = raw.len();
        raw.extend_from_slice(b"TXT2");
        raw.extend_from_slice(&[0; 12]); // 16-byte section header
        let _txt_body = raw.len();
        raw.extend_from_slice(&1u32.to_le_bytes()); // count = 1
        let str_rel_off = 4 + 4; // offset from txt_body
        raw.extend_from_slice(&(str_rel_off as u32).to_le_bytes());

        // UTF-16 text with control sequence: "Iron " + 0x000E tag + "Sword"
        let prefix: Vec<u16> = "Iron ".encode_utf16().collect();
        for code in prefix {
            raw.extend_from_slice(&code.to_le_bytes());
        }
        // Control sequence: 0x000E, group=1, tag=2, arg_len=4, 4 bytes arg
        raw.extend_from_slice(&0x000Eu16.to_le_bytes());
        raw.extend_from_slice(&1u16.to_le_bytes());
        raw.extend_from_slice(&2u16.to_le_bytes());
        raw.extend_from_slice(&4u16.to_le_bytes());
        raw.extend_from_slice(&[0xAA, 0xBB, 0xCC, 0xDD]);
        let suffix: Vec<u16> = "Sword".encode_utf16().collect();
        for code in suffix {
            raw.extend_from_slice(&code.to_le_bytes());
        }
        // null terminator (u16 0)
        raw.extend_from_slice(&[0, 0]);

        let msbt = MsbtFile::parse(&raw).expect("parse msbt");
        assert_eq!(
            msbt.messages.get("MIID_IronSword").map(|s| s.as_str()),
            Some("Iron Sword")
        );
    }
}
