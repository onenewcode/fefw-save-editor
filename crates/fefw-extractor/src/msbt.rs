//! Nintendo Switch MSBT (Message Binary Text) format parser.

use std::collections::HashMap;
use std::io::Read;
use std::path::Path;

use fefw_core::infra::endian::{read_u16_le, read_u32_le};
use fefw_core::{Result, SaveError};

use crate::diagnostics::{ExtractionReport, preview};

const STAGE: &str = "msbt";

#[derive(Debug, Default)]
pub(crate) struct MsbtReport {
    entries: Vec<(Severity, &'static str, &'static str, String)>,
}

#[derive(Debug, Clone, Copy)]
enum Severity {
    Ignored,
    Failed,
}

impl MsbtReport {
    pub(crate) fn ignored(&mut self, reason: &'static str, action: &'static str, detail: String) {
        self.entries
            .push((Severity::Ignored, reason, action, detail));
    }

    pub(crate) fn failed(&mut self, reason: &'static str, action: &'static str, detail: String) {
        self.entries
            .push((Severity::Failed, reason, action, detail));
    }

    pub(crate) fn copy_to(self, report: &mut ExtractionReport) {
        for (severity, reason, action, detail) in self.entries {
            match severity {
                Severity::Ignored => report.ignored(STAGE, reason, action, detail),
                Severity::Failed => report.failed(STAGE, reason, action, detail),
            }
        }
    }
}

/// Parsed MSBT message collection mapping labels to text strings.
#[derive(Debug, Clone, Default)]
pub struct MsbtFile {
    pub messages: HashMap<String, String>,
}

impl MsbtFile {
    /// Read and parse an MSBT file, recording field-level recovery decisions.
    pub fn open(path: impl AsRef<Path>, report: &mut MsbtReport) -> Result<Self> {
        let path = path.as_ref();
        let raw = std::fs::read(path).map_err(|error| {
            report.failed(
                "read_failed",
                "abandoning MSBT message file",
                format!("path={}, error={error}", path.display()),
            );
            SaveError::Io(error)
        })?;
        let bytes = if path.extension().and_then(|e| e.to_str()) == Some("zst")
            || raw.starts_with(&[0x28, 0xB5, 0x2F, 0xFD])
        {
            let mut decoder = zstd::stream::Decoder::new(&raw[..]).map_err(|error| {
                report.failed(
                    "decompression_failed",
                    "abandoning MSBT message file",
                    format!("path={}, error={error}", path.display()),
                );
                SaveError::DecompressionError(error.to_string())
            })?;
            let mut decompressed = Vec::new();
            decoder.read_to_end(&mut decompressed).map_err(|error| {
                report.failed(
                    "decompression_failed",
                    "abandoning MSBT message file",
                    format!("path={}, error={error}", path.display()),
                );
                SaveError::Io(error)
            })?;
            decompressed
        } else {
            raw
        };

        Self::parse_with_source(&bytes, &path.display().to_string(), report)
    }

    /// Parse raw MSBT binary buffer, recording field-level recovery decisions.
    pub fn parse_with_source(raw: &[u8], source: &str, report: &mut MsbtReport) -> Result<Self> {
        if raw.len() < 32 || (&raw[0..8] != b"MsgStdBn" && &raw[0..8] != b"MsgStrt2") {
            let error = SaveError::Corrupted(
                "Not an MSBT file (expected MsgStdBn or MsgStrt2 header)".to_string(),
            );
            report.failed(
                "invalid_header",
                "abandoning MSBT message file",
                format!("source={source}, bytes={}, error={error}", raw.len()),
            );
            return Err(error);
        }

        let is_utf16 = raw.get(0x0C) == Some(&1) || raw.get(0x0A) == Some(&1);
        let lbl_pos = find_section(raw, b"LBL1", "LBL1").map_err(|error| {
            report.failed(
                "missing_lbl1",
                "abandoning MSBT message file",
                format!("source={source}, error={error}"),
            );
            error
        })?;
        let txt_pos = find_section(raw, b"TXT2", "TXT2").map_err(|error| {
            report.failed(
                "missing_txt2",
                "abandoning MSBT message file",
                format!("source={source}, error={error}"),
            );
            error
        })?;

        let lbl_body = lbl_pos + 16;
        if lbl_body + 4 > raw.len() {
            let error = SaveError::Corrupted("Malformed LBL1 block".to_string());
            report.failed(
                "malformed_lbl1",
                "abandoning MSBT message file",
                format!(
                    "source={source}, section_offset={lbl_pos}, bytes={}, error={error}",
                    raw.len()
                ),
            );
            return Err(error);
        }

        let num_buckets = read_u32_le(&raw[lbl_body..lbl_body + 4]) as usize;
        let mut labels = HashMap::new();

        for bucket in 0..num_buckets {
            let entry_off = lbl_body + 4 + 8 * bucket;
            if entry_off + 8 > raw.len() {
                report.failed(
                    "truncated_label_bucket",
                    "skipping remaining label buckets",
                    format!(
                        "source={source}, bucket={bucket}, offset={entry_off}, bytes={}",
                        raw.len()
                    ),
                );
                break;
            }
            let count = read_u32_le(&raw[entry_off..entry_off + 4]) as usize;
            let offset = read_u32_le(&raw[entry_off + 4..entry_off + 8]) as usize;
            let mut at = lbl_body.saturating_add(offset);

            for member in 0..count {
                if at >= raw.len() {
                    report.failed(
                        "truncated_label_entry",
                        "skipping remaining labels in bucket",
                        format!("source={source}, bucket={bucket}, member={member}, offset={at}"),
                    );
                    break;
                }
                let str_len = raw[at] as usize;
                if at + 1 + str_len + 4 > raw.len() {
                    report.failed(
                        "truncated_label_string",
                        "skipping remaining labels in bucket",
                        format!(
                            "source={source}, bucket={bucket}, member={member}, offset={at}, length={str_len}, bytes={}",
                            raw.len()
                        ),
                    );
                    break;
                }
                let name = String::from_utf8_lossy(&raw[at + 1..at + 1 + str_len]).to_string();
                let txt_index = read_u32_le(&raw[at + 1 + str_len..at + 1 + str_len + 4]);
                if name.is_empty() {
                    report.ignored(
                        "empty_label",
                        "skipping label with no identifier",
                        format!("source={source}, bucket={bucket}, member={member}, offset={at}"),
                    );
                } else if labels.insert(name.clone(), txt_index).is_some() {
                    report.ignored(
                        "duplicate_label",
                        "keeping the last text index",
                        format!("source={source}, label={}", preview(&name)),
                    );
                }
                at += 1 + str_len + 4;
            }
        }

        let txt_body = txt_pos + 16;
        if txt_body + 4 > raw.len() {
            let error = SaveError::Corrupted("Malformed TXT2 block".to_string());
            report.failed(
                "malformed_txt2",
                "abandoning MSBT message file",
                format!(
                    "source={source}, section_offset={txt_pos}, bytes={}, error={error}",
                    raw.len()
                ),
            );
            return Err(error);
        }
        let txt_count = read_u32_le(&raw[txt_body..txt_body + 4]) as usize;
        let mut texts = Vec::with_capacity(txt_count);

        for index in 0..txt_count {
            let entry_off = txt_body + 4 + 4 * index;
            if entry_off + 4 > raw.len() {
                report.failed(
                    "truncated_text_offset",
                    "substituting an empty string",
                    format!(
                        "source={source}, index={index}, offset={entry_off}, bytes={}",
                        raw.len()
                    ),
                );
                texts.push(String::new());
                continue;
            }
            let relative_offset = read_u32_le(&raw[entry_off..entry_off + 4]) as usize;
            let Some(str_start) = txt_body.checked_add(relative_offset) else {
                report.failed(
                    "invalid_text_offset",
                    "substituting an empty string",
                    format!("source={source}, index={index}, relative_offset={relative_offset}"),
                );
                texts.push(String::new());
                continue;
            };
            if str_start >= raw.len() {
                report.failed(
                    "text_offset_out_of_bounds",
                    "substituting an empty string",
                    format!(
                        "source={source}, index={index}, offset={str_start}, bytes={}",
                        raw.len()
                    ),
                );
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
                        let header_end = p.checked_add(8);
                        let payload_end = header_end.and_then(|header_end| {
                            let arg_len = read_u16_le(&raw[p + 6..p + 8]) as usize;
                            header_end.checked_add(arg_len)
                        });
                        match (header_end, payload_end) {
                            (Some(header_end), Some(payload_end))
                                if header_end <= end && payload_end <= end =>
                            {
                                p = payload_end;
                            }
                            _ => {
                                report.failed(
                                    "truncated_control_header",
                                    "stopping text decode at the control tag",
                                    format!(
                                        "source={source}, index={index}, text_offset={}",
                                        p - str_start
                                    ),
                                );
                                break;
                            }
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
                    .position(|byte| *byte == 0)
                    .map(|offset| str_start + offset)
                    .unwrap_or(raw.len());
                let mut bytes = Vec::new();
                let mut p = str_start;
                while p < end {
                    if raw[p] == 0x0E {
                        let header_end = p.checked_add(7);
                        let payload_end = header_end.and_then(|header_end| {
                            let arg_len = read_u16_le(&raw[p + 5..p + 7]) as usize;
                            header_end.checked_add(arg_len)
                        });
                        match (header_end, payload_end) {
                            (Some(header_end), Some(payload_end))
                                if header_end <= end && payload_end <= end =>
                            {
                                p = payload_end;
                            }
                            _ => {
                                report.failed(
                                    "truncated_control_header",
                                    "stopping text decode at the control tag",
                                    format!(
                                        "source={source}, index={index}, text_offset={}",
                                        p - str_start
                                    ),
                                );
                                break;
                            }
                        }
                    } else {
                        bytes.push(raw[p]);
                        p += 1;
                    }
                }
                String::from_utf8_lossy(&bytes).trim().to_string()
            };

            if text.is_empty() {
                report.ignored(
                    "empty_text",
                    "inserting an empty localized value",
                    format!("source={source}, index={index}, offset={str_start}"),
                );
            }
            texts.push(text);
        }

        let mut messages = HashMap::new();
        for (name, index) in labels {
            match texts.get(index as usize) {
                Some(text) => {
                    messages.insert(name, text.clone());
                }
                None => {
                    report.failed(
                        "missing_text_index",
                        "skipping label without localized text",
                        format!(
                            "source={source}, label={}, text_index={index}, text_count={}",
                            preview(&name),
                            texts.len()
                        ),
                    );
                }
            }
        }
        if messages.is_empty() {
            report.failed(
                "no_messages",
                "returning an empty message map",
                format!("source={source}, labels={}, text_count={}", 0, texts.len()),
            );
        }

        Ok(Self { messages })
    }
}

fn find_section(raw: &[u8], marker: &[u8; 4], name: &str) -> Result<usize> {
    raw.windows(4)
        .position(|window| window == marker)
        .ok_or_else(|| SaveError::Corrupted(format!("Missing {name} block in MSBT")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_msbt_utf16_and_control_tags() {
        let mut raw = Vec::new();
        raw.extend_from_slice(b"MsgStrt2");
        raw.extend_from_slice(&[0xFF, 0xFE]);
        raw.extend_from_slice(&[0, 0]);
        raw.extend_from_slice(&[1, 0, 0, 0]);
        raw.resize(32, 0);

        raw.extend_from_slice(b"LBL1");
        raw.extend_from_slice(&[0; 12]);
        raw.extend_from_slice(&1u32.to_le_bytes());
        let entry_off = 4 + 8;
        raw.extend_from_slice(&1u32.to_le_bytes());
        raw.extend_from_slice(&(entry_off as u32).to_le_bytes());

        let label_name = b"MIID_IronSword";
        raw.push(label_name.len() as u8);
        raw.extend_from_slice(label_name);
        raw.extend_from_slice(&0u32.to_le_bytes());
        while raw.len() % 16 != 0 {
            raw.push(0);
        }

        raw.extend_from_slice(b"TXT2");
        raw.extend_from_slice(&[0; 12]);
        raw.extend_from_slice(&1u32.to_le_bytes());
        let str_rel_off = 4 + 4;
        raw.extend_from_slice(&(str_rel_off as u32).to_le_bytes());

        for code in "Iron ".encode_utf16() {
            raw.extend_from_slice(&code.to_le_bytes());
        }
        raw.extend_from_slice(&0x000Eu16.to_le_bytes());
        raw.extend_from_slice(&1u16.to_le_bytes());
        raw.extend_from_slice(&2u16.to_le_bytes());
        raw.extend_from_slice(&4u16.to_le_bytes());
        raw.extend_from_slice(&[0xAA, 0xBB, 0xCC, 0xDD]);
        for code in "Sword".encode_utf16() {
            raw.extend_from_slice(&code.to_le_bytes());
        }
        raw.extend_from_slice(&[0, 0]);

        let mut report = MsbtReport::default();
        let msbt = MsbtFile::parse_with_source(&raw, "synthetic", &mut report).expect("parse msbt");
        assert_eq!(
            msbt.messages.get("MIID_IronSword").map(|s| s.as_str()),
            Some("Iron Sword")
        );
        assert!(report.entries.is_empty());
    }
}
