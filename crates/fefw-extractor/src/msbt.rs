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
        if raw.len() < 32 || &raw[0..8] != b"MsgStrt2" {
            return Err(SaveError::Corrupted(
                "Not an MSBT file (expected MsgStrt2 header)".to_string(),
            ));
        }

        let is_utf16 = raw.get(0x0C..0x0E) == Some(&[0xFF, 0xFE]);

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
                let u16_slice: Vec<u16> = raw[str_start..end]
                    .chunks_exact(2)
                    .map(read_u16_le)
                    .collect();
                String::from_utf16_lossy(&u16_slice)
            } else {
                let end = raw[str_start..]
                    .iter()
                    .position(|&b| b == 0)
                    .map(|p| str_start + p)
                    .unwrap_or(raw.len());
                String::from_utf8_lossy(&raw[str_start..end]).to_string()
            };

            // Strip MSBT control escape sequences (starts with 0x0E)
            let clean_text = text.split('\x0E').next().unwrap_or("").trim().to_string();
            texts.push(clean_text);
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
