//! Nintendo Switch MSBT (Message Binary Text) format parser.

use std::collections::HashMap;
use std::fs::File;
use std::io::Read;
use std::path::Path;

use fefw_core::infra::endian::{read_u16_le, read_u32_le};
use fefw_core::{Result, SaveError};

use crate::diagnostics::{ExtractionReport, preview};

const STAGE: &str = "msbt";
const MAX_MSBT_BYTES: u64 = 64 * 1024 * 1024;

#[derive(Debug, Default)]
pub(crate) struct MsbtReport {
    entries: Vec<(Severity, &'static str, &'static str, String)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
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
        let source = path.display().to_string();
        let file = File::open(path).map_err(|error| {
            report.failed(
                "read_failed",
                "abandoning MSBT message file",
                format!("path={}, error={error}", path.display()),
            );
            SaveError::Io(error)
        })?;
        let mut raw = Vec::new();
        file.take(MAX_MSBT_BYTES.saturating_add(1))
            .read_to_end(&mut raw)
            .map_err(|error| {
                report.failed(
                    "read_failed",
                    "abandoning MSBT message file",
                    format!("path={}, error={error}", path.display()),
                );
                SaveError::Io(error)
            })?;
        if u64::try_from(raw.len()).unwrap_or(u64::MAX) > MAX_MSBT_BYTES {
            let error = SaveError::Corrupted(format!("MSBT source exceeds {MAX_MSBT_BYTES} bytes"));
            report.failed(
                "source_size_exceeded",
                "abandoning MSBT message file",
                format!("source={source}, limit={MAX_MSBT_BYTES}, error={error}"),
            );
            return Err(error);
        }
        let bytes = if path.extension().and_then(|e| e.to_str()) == Some("zst")
            || raw.starts_with(&[0x28, 0xB5, 0x2F, 0xFD])
        {
            decompress_msbt(&raw, MAX_MSBT_BYTES, &source, report)?
        } else {
            raw
        };

        Self::parse_with_source(&bytes, &source, report)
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

        let Some((lbl_body, lbl_end)) = section_body_start_end(raw, lbl_pos) else {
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
        };
        if lbl_body.checked_add(4).is_none_or(|end| end > lbl_end) {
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
        let max_buckets = lbl_end.saturating_sub(lbl_body + 4) / 8;
        let bucket_count = num_buckets.min(max_buckets);
        if bucket_count < num_buckets {
            report.failed(
                "label_bucket_count_out_of_bounds",
                "skipping buckets beyond the file",
                format!(
                    "source={source}, declared={num_buckets}, readable={bucket_count}, bytes={}",
                    raw.len()
                ),
            );
        }
        let mut labels = HashMap::new();
        let mut label_budget = lbl_end.saturating_sub(lbl_body + 4) / 5;

        for bucket in 0..bucket_count {
            let Some(entry_off) = lbl_body
                .checked_add(4)
                .and_then(|base| base.checked_add(8usize.checked_mul(bucket)?))
            else {
                report.failed(
                    "truncated_label_bucket",
                    "skipping remaining label buckets",
                    format!("source={source}, bucket={bucket}, bytes={}", raw.len()),
                );
                break;
            };
            if entry_off.checked_add(8).is_none_or(|end| end > lbl_end) {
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
            let readable_members = lbl_end.saturating_sub(at) / 5;
            let member_count = count.min(readable_members).min(label_budget);
            label_budget -= member_count;
            if member_count < count {
                report.failed(
                    "label_member_count_out_of_bounds",
                    "skipping labels beyond the label budget",
                    format!(
                        "source={source}, bucket={bucket}, declared={count}, readable={member_count}, bytes={}",
                        raw.len()
                    ),
                );
            }

            for member in 0..member_count {
                if at >= lbl_end {
                    report.failed(
                        "truncated_label_entry",
                        "skipping remaining labels in bucket",
                        format!("source={source}, bucket={bucket}, member={member}, offset={at}"),
                    );
                    break;
                }
                let str_len = raw[at] as usize;
                if at
                    .checked_add(1)
                    .and_then(|after_len| after_len.checked_add(str_len))
                    .and_then(|after_name| after_name.checked_add(4))
                    .is_none_or(|end| end > lbl_end)
                {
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
                at = at
                    .checked_add(1)
                    .and_then(|after_len| after_len.checked_add(str_len))
                    .and_then(|after_name| after_name.checked_add(4))
                    .unwrap_or(raw.len());
            }
        }

        let Some((txt_body, txt_end)) = section_body_start_end(raw, txt_pos) else {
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
        };
        if txt_body.checked_add(4).is_none_or(|end| end > txt_end) {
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
        let max_texts = txt_end.saturating_sub(txt_body + 4) / 4;
        let text_count = txt_count.min(max_texts);
        if text_count < txt_count {
            report.failed(
                "text_count_out_of_bounds",
                "skipping offsets beyond the file",
                format!(
                    "source={source}, declared={txt_count}, readable={text_count}, bytes={}",
                    raw.len()
                ),
            );
        }
        let mut texts = Vec::new();

        for index in 0..text_count {
            let Some(entry_off) = txt_body
                .checked_add(4)
                .and_then(|base| base.checked_add(4usize.checked_mul(index)?))
            else {
                report.failed(
                    "truncated_text_offset",
                    "substituting an empty string",
                    format!("source={source}, index={index}, bytes={}", raw.len()),
                );
                texts.push(String::new());
                continue;
            };
            if entry_off.checked_add(4).is_none_or(|end| end > txt_end) {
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
            if str_start >= txt_end {
                report.failed(
                    "text_offset_out_of_bounds",
                    "substituting an empty string",
                    format!(
                        "source={source}, index={index}, offset={str_start}, section_end={txt_end}"
                    ),
                );
                texts.push(String::new());
                continue;
            }

            let text = if is_utf16 {
                // Single forward pass: a 0x0E tag's control sequence is skipped as a whole
                // before any zero code unit inside it can be mistaken for the terminator.
                let mut chars = Vec::new();
                let mut p = str_start;
                while p + 1 < txt_end {
                    let code = read_u16_le(&raw[p..p + 2]);
                    if code == 0x000E {
                        let payload_end = raw
                            .get(p + 6..p + 8)
                            .map(|bytes| u16::from_le_bytes([bytes[0], bytes[1]]) as usize)
                            .and_then(|arg_len| p.checked_add(8)?.checked_add(arg_len));
                        match payload_end {
                            Some(payload_end) if payload_end <= txt_end => p = payload_end,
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
                    } else if code == 0x0000 {
                        break;
                    } else {
                        chars.push(code);
                        p += 2;
                    }
                }
                String::from_utf16_lossy(&chars).trim().to_string()
            } else {
                let mut bytes = Vec::new();
                let mut p = str_start;
                while p < txt_end {
                    if raw[p] == 0x0E {
                        let payload_end = raw
                            .get(p + 5..p + 7)
                            .map(|bytes| u16::from_le_bytes([bytes[0], bytes[1]]) as usize)
                            .and_then(|arg_len| p.checked_add(7)?.checked_add(arg_len));
                        match payload_end {
                            Some(payload_end) if payload_end <= txt_end => p = payload_end,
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
                    } else if raw[p] == 0 {
                        break;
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
        let label_count = labels.len();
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
                format!(
                    "source={source}, labels={label_count}, text_count={}",
                    texts.len()
                ),
            );
        }

        Ok(Self { messages })
    }
}

/// First byte after the fixed MSBT header, where the section table begins.
const SECTION_TABLE_START: usize = 0x20;

/// Locates a section magic by scanning the section region, never the header.
///
/// Scanning from the header start would let marker-like bytes in the header padding be taken
/// for a section. Sections begin after the 32-byte file header, so the scan starts there.
fn find_section(raw: &[u8], marker: &[u8; 4], name: &str) -> Result<usize> {
    raw.get(SECTION_TABLE_START..)
        .and_then(|region| region.windows(4).position(|window| window == marker))
        .map(|index| SECTION_TABLE_START + index)
        .ok_or_else(|| SaveError::Corrupted(format!("Missing {name} block in MSBT")))
}

/// Section body bounds from the declared `u32` size at `section_offset + 4`.
///
/// A real section header stores its body length there; a zero or out-of-bounds size (as in
/// some synthetic fixtures or a truncated file) falls back to the file length so parsing can
/// still proceed. The returned end never exceeds `raw.len()`.
fn section_body_start_end(raw: &[u8], section_offset: usize) -> Option<(usize, usize)> {
    let body_start = section_offset.checked_add(16)?;
    let declared = raw
        .get(section_offset + 4..section_offset + 8)
        .and_then(|bytes| <[u8; 4]>::try_from(bytes).ok())
        .map(u32::from_le_bytes)? as usize;
    let body_end = body_start
        .checked_add(declared)
        .filter(|end| *end > body_start && *end <= raw.len())
        .unwrap_or(raw.len());
    Some((body_start, body_end))
}

fn decompress_msbt(
    raw: &[u8],
    max_bytes: u64,
    source: &str,
    report: &mut MsbtReport,
) -> Result<Vec<u8>> {
    let decoder = zstd::stream::Decoder::new(raw).map_err(|error| {
        report.failed(
            "decompression_failed",
            "abandoning MSBT message file",
            format!("source={source}, error={error}"),
        );
        SaveError::DecompressionError(error.to_string())
    })?;
    let mut decompressed = Vec::new();
    decoder
        .take(max_bytes.saturating_add(1))
        .read_to_end(&mut decompressed)
        .map_err(|error| {
            report.failed(
                "decompression_failed",
                "abandoning MSBT message file",
                format!("source={source}, error={error}"),
            );
            SaveError::Io(error)
        })?;
    if u64::try_from(decompressed.len()).unwrap_or(u64::MAX) > max_bytes {
        report.failed(
            "decompressed_size_exceeded",
            "abandoning MSBT message file",
            format!("source={source}, limit={max_bytes}"),
        );
        return Err(SaveError::Corrupted(format!(
            "MSBT decompression exceeds {max_bytes} bytes"
        )));
    }
    Ok(decompressed)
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

    #[test]
    fn test_truncated_utf8_control_header_is_diagnosed() {
        let mut raw = Vec::new();
        raw.extend_from_slice(b"MsgStdBn");
        raw.resize(32, 0);
        raw.extend_from_slice(b"LBL1");
        raw.extend_from_slice(&[0; 12]);
        raw.extend_from_slice(&1u32.to_le_bytes());
        raw.extend_from_slice(&1u32.to_le_bytes());
        raw.extend_from_slice(&12u32.to_le_bytes());
        raw.push(b"MIID_Iron".len() as u8);
        raw.extend_from_slice(b"MIID_Iron");
        raw.extend_from_slice(&0u32.to_le_bytes());
        raw.extend_from_slice(b"TXT2");
        raw.extend_from_slice(&[0; 12]);
        raw.extend_from_slice(&1u32.to_le_bytes());
        raw.extend_from_slice(&8u32.to_le_bytes());
        raw.extend_from_slice(b"Iron\x0E\x01\x02\xff\0");

        let mut report = MsbtReport::default();
        let msbt = MsbtFile::parse_with_source(&raw, "truncated-control", &mut report)
            .expect("truncated control tag should be recoverable");
        assert_eq!(
            msbt.messages.get("MIID_Iron").map(String::as_str),
            Some("Iron")
        );
        assert!(
            report
                .entries
                .iter()
                .any(|(severity, reason, _, _)| *severity == Severity::Failed
                    && *reason == "truncated_control_header")
        );
    }

    #[test]
    fn test_declared_text_count_is_bounded_by_file() {
        let mut raw = Vec::new();
        raw.extend_from_slice(b"MsgStdBn");
        raw.resize(32, 0);
        raw.extend_from_slice(b"LBL1");
        raw.extend_from_slice(&[0; 12]);
        raw.extend_from_slice(&1u32.to_le_bytes());
        raw.extend_from_slice(&1u32.to_le_bytes());
        raw.extend_from_slice(&12u32.to_le_bytes());
        raw.push(b"MIID_Iron".len() as u8);
        raw.extend_from_slice(b"MIID_Iron");
        raw.extend_from_slice(&0u32.to_le_bytes());
        raw.extend_from_slice(b"TXT2");
        raw.extend_from_slice(&[0; 12]);
        raw.extend_from_slice(&u32::MAX.to_le_bytes());
        raw.extend_from_slice(&8u32.to_le_bytes());
        raw.extend_from_slice(b"Iron\0");

        let mut report = MsbtReport::default();
        let msbt = MsbtFile::parse_with_source(&raw, "oversized-count", &mut report)
            .expect("oversized count should be recoverable");
        assert_eq!(
            msbt.messages.get("MIID_Iron").map(String::as_str),
            Some("Iron")
        );
        assert!(
            report
                .entries
                .iter()
                .any(|(_, reason, _, _)| *reason == "text_count_out_of_bounds")
        );
    }

    #[test]
    fn test_declared_label_counts_are_bounded_by_file() {
        let mut raw = Vec::new();
        raw.extend_from_slice(b"MsgStdBn");
        raw.resize(32, 0);
        raw.extend_from_slice(b"LBL1");
        raw.extend_from_slice(&[0; 12]);
        raw.extend_from_slice(&u32::MAX.to_le_bytes());
        raw.extend_from_slice(&u32::MAX.to_le_bytes());
        raw.extend_from_slice(&12u32.to_le_bytes());
        raw.push(b"MIID_Iron".len() as u8);
        raw.extend_from_slice(b"MIID_Iron");
        raw.extend_from_slice(&0u32.to_le_bytes());
        raw.extend_from_slice(b"TXT2");
        raw.extend_from_slice(&[0; 12]);
        raw.extend_from_slice(&1u32.to_le_bytes());
        raw.extend_from_slice(&8u32.to_le_bytes());
        raw.extend_from_slice(b"Iron");
        raw.push(0);

        let mut report = MsbtReport::default();
        let msbt = MsbtFile::parse_with_source(&raw, "oversized-labels", &mut report)
            .expect("oversized label counts should be recoverable");
        assert_eq!(
            msbt.messages.get("MIID_Iron").map(String::as_str),
            Some("Iron")
        );
        assert!(report.entries.iter().any(|(_, reason, _, _)| {
            matches!(
                *reason,
                "truncated_label_bucket" | "truncated_label_entry" | "truncated_label_string"
            )
        }));
    }

    #[test]
    fn test_decompressed_msbt_size_is_bounded() {
        let compressed =
            zstd::stream::encode_all(&b"MsgStdBn"[..], 1).expect("compress MSBT payload");
        let mut report = MsbtReport::default();
        let result = decompress_msbt(&compressed, 4, "bounded", &mut report);
        assert!(result.is_err());
        assert!(report.entries.iter().any(|(severity, reason, _, _)| {
            *severity == Severity::Failed && *reason == "decompressed_size_exceeded"
        }));
    }

    #[test]
    fn test_declared_label_members_are_bounded_by_file() {
        let mut raw = Vec::new();
        raw.extend_from_slice(b"MsgStdBn");
        raw.resize(32, 0);
        raw.extend_from_slice(b"LBL1");
        raw.extend_from_slice(&[0; 12]);
        raw.extend_from_slice(&1u32.to_le_bytes());
        raw.extend_from_slice(&u32::MAX.to_le_bytes());
        raw.extend_from_slice(&20u32.to_le_bytes());
        raw.extend_from_slice(&0u32.to_le_bytes());
        raw.extend_from_slice(b"TXT2");
        raw.extend_from_slice(&[0; 12]);
        raw.extend_from_slice(&1u32.to_le_bytes());
        raw.extend_from_slice(&8u32.to_le_bytes());
        raw.extend_from_slice(b"Iron\0");

        let mut report = MsbtReport::default();
        MsbtFile::parse_with_source(&raw, "oversized-members", &mut report)
            .expect("oversized member count should be recoverable");
        assert!(report.entries.len() < 64);
        assert!(
            report
                .entries
                .iter()
                .any(|(_, reason, _, _)| { *reason == "label_member_count_out_of_bounds" })
        );
    }

    #[test]
    fn test_oversized_msbt_source_is_abandoned() {
        let path = std::env::temp_dir().join(format!(
            "fefw_msbt_source_size_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("system clock before UNIX epoch")
                .as_nanos()
        ));
        std::fs::write(&path, vec![0; 8]).expect("write test MSBT");

        let mut report = MsbtReport::default();
        let result = MsbtFile::open(&path, &mut report);
        let _ = std::fs::remove_file(&path);

        assert!(result.is_err());
        assert!(!report.entries.is_empty());
    }
    fn msbt_with_text(label: &str, text: &[u8], utf16: bool) -> Vec<u8> {
        let mut raw = Vec::new();
        if utf16 {
            raw.extend_from_slice(b"MsgStrt2");
            raw.extend_from_slice(&[0xFF, 0xFE, 0, 0, 1, 0, 0, 0]);
        } else {
            raw.extend_from_slice(b"MsgStdBn");
        }
        raw.resize(32, 0);

        raw.extend_from_slice(b"LBL1");
        raw.extend_from_slice(&[0; 12]);
        raw.extend_from_slice(&1u32.to_le_bytes());
        raw.extend_from_slice(&1u32.to_le_bytes());
        raw.extend_from_slice(&12u32.to_le_bytes());
        raw.push(label.len() as u8);
        raw.extend_from_slice(label.as_bytes());
        raw.extend_from_slice(&0u32.to_le_bytes());

        raw.extend_from_slice(b"TXT2");
        raw.extend_from_slice(&[0; 12]);
        raw.extend_from_slice(&1u32.to_le_bytes());
        raw.extend_from_slice(&8u32.to_le_bytes());
        raw.extend_from_slice(text);
        raw
    }

    /// Builds an MSBT with one LBL1 bucket of `labels`, an explicit declared LBL1 body size,
    /// and any bytes placed between the declared body end and the TXT2 section.
    fn msbt_with_declared_lbl1(
        labels: &[(&str, u32)],
        declared_lbl_size: u32,
        trailing: &[u8],
        text: &[u8],
    ) -> Vec<u8> {
        let mut raw = Vec::new();
        raw.extend_from_slice(b"MsgStdBn");
        raw.resize(32, 0);

        // LBL1 header: magic + declared u32 body size + 8 reserved bytes.
        raw.extend_from_slice(b"LBL1");
        raw.extend_from_slice(&declared_lbl_size.to_le_bytes());
        raw.extend_from_slice(&[0; 8]);
        let body_start = raw.len();
        // One bucket pointing at offset 12 (after the count/bucket table).
        raw.extend_from_slice(&1u32.to_le_bytes()); // bucket count
        raw.extend_from_slice(&(labels.len() as u32).to_le_bytes()); // member count
        raw.extend_from_slice(&12u32.to_le_bytes()); // label area offset
        let mut label_bytes = Vec::new();
        for (name, index) in labels {
            label_bytes.push(name.len() as u8);
            label_bytes.extend_from_slice(name.as_bytes());
            label_bytes.extend_from_slice(&index.to_le_bytes());
        }
        raw.extend_from_slice(&label_bytes);
        let _ = body_start;
        raw.extend_from_slice(trailing);

        raw.extend_from_slice(b"TXT2");
        raw.extend_from_slice(&[0; 12]);
        raw.extend_from_slice(&1u32.to_le_bytes()); // count
        raw.extend_from_slice(&8u32.to_le_bytes()); // offset of first string
        raw.extend_from_slice(text);
        raw
    }

    #[test]
    fn header_padding_markers_are_not_mistaken_for_sections() {
        // "LBL1" and "TXT2" placed inside the 32-byte header padding must be ignored: the
        // section scan starts after the header, so the real sections are still found.
        let mut raw = msbt_with_text("MIID_PadMarker", b"Hello\0", false);
        raw[0x0E..0x12].copy_from_slice(b"LBL1");
        raw[0x12..0x16].copy_from_slice(b"TXT2");

        let mut report = MsbtReport::default();
        let msbt = MsbtFile::parse_with_source(&raw, "header-padding", &mut report)
            .expect("parse must succeed despite marker bytes in the header");
        assert_eq!(
            msbt.messages.get("MIID_PadMarker").map(String::as_str),
            Some("Hello")
        );
    }

    #[test]
    fn declared_lbl1_size_bounds_label_reads() {
        // First label is inside the declared body; the second sits past the declared end and
        // must not be read even though it is still within the file.
        let mut first = Vec::new();
        first.push("MIID_Inside".len() as u8);
        first.extend_from_slice(b"MIID_Inside");
        first.extend_from_slice(&0u32.to_le_bytes());
        let declared = (12 + first.len()) as u32;

        let mut second = Vec::new();
        second.push("MIID_Outside".len() as u8);
        second.extend_from_slice(b"MIID_Outside");
        second.extend_from_slice(&0u32.to_le_bytes());

        let raw = msbt_with_declared_lbl1(
            &[("MIID_Inside", 0), ("MIID_Outside", 0)],
            declared,
            &second,
            b"Alpha\0",
        );
        let mut report = MsbtReport::default();
        let msbt = MsbtFile::parse_with_source(&raw, "declared-size", &mut report).expect("parse");
        assert_eq!(
            msbt.messages.get("MIID_Inside").map(String::as_str),
            Some("Alpha")
        );
        assert!(
            !msbt.messages.contains_key("MIID_Outside"),
            "a label past the declared LBL1 body end must not be read"
        );
        assert!(
            report.entries.iter().any(|(_, reason, _, _)| matches!(
                *reason,
                "truncated_label_entry" | "label_member_count_out_of_bounds"
            )),
            "skipping the out-of-section label must be reported: {:?}",
            report.entries
        );
    }

    #[test]
    fn utf16_control_payload_with_zero_code_unit_keeps_the_suffix() {
        let mut text = Vec::new();
        for code in "Alpha".encode_utf16() {
            text.extend_from_slice(&code.to_le_bytes());
        }
        text.extend_from_slice(&0x000Eu16.to_le_bytes()); // control tag
        text.extend_from_slice(&1u16.to_le_bytes());
        text.extend_from_slice(&2u16.to_le_bytes());
        text.extend_from_slice(&4u16.to_le_bytes()); // 4 payload bytes
        text.extend_from_slice(&0x0000u16.to_le_bytes()); // zero code unit inside payload
        text.extend_from_slice(&0x0001u16.to_le_bytes());
        for code in "Omega".encode_utf16() {
            text.extend_from_slice(&code.to_le_bytes());
        }
        text.extend_from_slice(&0u16.to_le_bytes());

        let raw = msbt_with_text("MIID_ZeroUtf16", &text, true);
        let mut report = MsbtReport::default();
        let msbt =
            MsbtFile::parse_with_source(&raw, "utf16-zero-payload", &mut report).expect("parse");
        assert_eq!(
            msbt.messages.get("MIID_ZeroUtf16").map(String::as_str),
            Some("AlphaOmega")
        );
        assert!(report.entries.is_empty(), "{:?}", report.entries);
    }

    #[test]
    fn utf8_control_payload_with_zero_byte_keeps_the_suffix() {
        let mut text = b"Alpha".to_vec();
        // 0x0E tag, four header bytes, arg_len = 2, payload = [0x00, 0x41].
        text.extend_from_slice(&[0x0E, 0x01, 0x02, 0x00, 0x00, 0x02, 0x00, 0x00, 0x41]);
        text.extend_from_slice(b"Omega");
        text.push(0);

        let raw = msbt_with_text("MIID_ZeroUtf8", &text, false);
        let mut report = MsbtReport::default();
        let msbt =
            MsbtFile::parse_with_source(&raw, "utf8-zero-payload", &mut report).expect("parse");
        assert_eq!(
            msbt.messages.get("MIID_ZeroUtf8").map(String::as_str),
            Some("AlphaOmega")
        );
        assert!(report.entries.is_empty(), "{:?}", report.entries);
    }
}
