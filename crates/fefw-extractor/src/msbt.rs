//! Bounded MSBT v3 parsing with preserved text, control records, and message bytes.

use std::collections::{BTreeMap, HashMap};
use std::fs::File;
use std::io::Read;
use std::path::Path;

use fefw_core::{Result, SaveError};

use crate::diagnostics::ExtractionReport;

const STAGE: &str = "msbt";
const MAX_MSBT_BYTES: u64 = 64 * 1024 * 1024;
const MAX_EXPANDED_BYTES: usize = 256 * 1024 * 1024;
const HEADER_SIZE: usize = 0x20;
const SECTION_HEADER_SIZE: usize = 0x10;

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

/// Encoding and byte order of a preserved TXT2 message.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum MsbtEncoding {
    Utf8,
    Utf16Le,
    Utf16Be,
}

/// Marker distinguishing a control record with arguments from its closing record.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum MsbtControlKind {
    Start,
    End,
}

/// A validated control record without inferred game-specific semantics.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct MsbtControl {
    pub(crate) kind: MsbtControlKind,
    pub(crate) group: u16,
    pub(crate) tag: u16,
    pub(crate) payload: Vec<u8>,
}

/// Text and control records in their original message order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum MsbtToken {
    Text(String),
    Control(MsbtControl),
}

/// Whether all content is represented by the plain text projection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum MsbtCompleteness {
    Complete,
    UnresolvedControls,
}

/// One bounded TXT2 interval, including its terminator and any trailing bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct MsbtMessage {
    pub(crate) raw: Vec<u8>,
    pub(crate) encoding: MsbtEncoding,
    pub(crate) tokens: Vec<MsbtToken>,
    pub(crate) completeness: MsbtCompleteness,
}

/// Labels with compatibility text projections and lossless message records.
#[derive(Debug, Clone, Default)]
pub struct MsbtFile {
    pub messages: HashMap<String, String>,
    pub(crate) records: HashMap<String, MsbtMessage>,
    pub(crate) source_byte_len: u64,
    pub(crate) source_sha256: String,
}

impl MsbtFile {
    /// Read raw or compressed MSBT within independent 64 MiB source and output limits.
    ///
    /// # Errors
    /// Returns an error for I/O failures, oversized input, or invalid MSBT structure.
    pub fn open(path: impl AsRef<Path>, report: &mut MsbtReport) -> Result<Self> {
        let path = path.as_ref();
        let source = path.display().to_string();
        let file = File::open(path).map_err(|error| {
            report.failed(
                "read_failed",
                "abandoning MSBT message file",
                format!("source={source}, error={error}"),
            );
            SaveError::Io(error)
        })?;
        let mut raw = Vec::new();
        file.take(MAX_MSBT_BYTES + 1)
            .read_to_end(&mut raw)
            .map_err(|error| {
                report.failed(
                    "read_failed",
                    "abandoning MSBT message file",
                    format!("source={source}, error={error}"),
                );
                SaveError::Io(error)
            })?;
        if raw.len() as u64 > MAX_MSBT_BYTES {
            report.failed(
                "source_size_exceeded",
                "abandoning MSBT message file",
                format!("source={source}, limit={MAX_MSBT_BYTES}"),
            );
            return Err(SaveError::Corrupted(format!(
                "MSBT source exceeds {MAX_MSBT_BYTES} bytes"
            )));
        }
        let source_byte_len = raw.len() as u64;
        let source_sha256 = crate::data::sha256_hex(&raw);
        let bytes = if path.extension().and_then(|extension| extension.to_str()) == Some("zst")
            || raw.starts_with(&[0x28, 0xB5, 0x2F, 0xFD])
        {
            decompress_msbt(&raw, MAX_MSBT_BYTES, &source, report)?
        } else {
            raw
        };
        let mut parsed = Self::parse_with_source(&bytes, &source, report)?;
        parsed.source_byte_len = source_byte_len;
        parsed.source_sha256 = source_sha256;
        Ok(parsed)
    }

    /// Parse the standard MSBT v3 profile with declared sections and bounded messages.
    ///
    /// `MsgStrt2` has no verified profile and is rejected. Text projections preserve
    /// whitespace but omit controls; consumers needing complete text use `records`.
    ///
    /// # Errors
    /// Rejects unsupported profiles, invalid boundaries, duplicate labels, and malformed text.
    pub fn parse_with_source(raw: &[u8], source: &str, report: &mut MsbtReport) -> Result<Self> {
        let parsed = parse_msbt(raw).map_err(|error| {
            report.failed(
                error.reason,
                "abandoning MSBT message file",
                format!("source={source}, {}", error.detail),
            );
            SaveError::Corrupted(format!("MSBT {}: {}", error.reason, error.detail))
        })?;
        if parsed.messages.is_empty() {
            report.ignored(
                "no_messages",
                "retaining empty message collection",
                format!("source={source}"),
            );
        }
        Ok(parsed)
    }
}

#[derive(Debug)]
struct ParseError {
    reason: &'static str,
    detail: String,
}

impl ParseError {
    fn new(reason: &'static str, detail: impl Into<String>) -> Self {
        Self {
            reason,
            detail: detail.into(),
        }
    }
}

type ParseResult<T> = std::result::Result<T, ParseError>;

#[derive(Clone, Copy)]
enum ByteOrder {
    Little,
    Big,
}

impl ByteOrder {
    fn u16(self, raw: &[u8], offset: usize) -> ParseResult<u16> {
        let bytes = raw.get(offset..offset.saturating_add(2)).ok_or_else(|| {
            ParseError::new("truncated_integer", format!("offset={offset}, width=2"))
        })?;
        let bytes = [bytes[0], bytes[1]];
        Ok(match self {
            Self::Little => u16::from_le_bytes(bytes),
            Self::Big => u16::from_be_bytes(bytes),
        })
    }

    fn u32(self, raw: &[u8], offset: usize) -> ParseResult<usize> {
        let bytes = raw.get(offset..offset.saturating_add(4)).ok_or_else(|| {
            ParseError::new("truncated_integer", format!("offset={offset}, width=4"))
        })?;
        let bytes = [bytes[0], bytes[1], bytes[2], bytes[3]];
        Ok(match self {
            Self::Little => u32::from_le_bytes(bytes) as usize,
            Self::Big => u32::from_be_bytes(bytes) as usize,
        })
    }
}

struct Header {
    order: ByteOrder,
    encoding: MsbtEncoding,
    section_count: usize,
}

impl Header {
    fn parse(raw: &[u8]) -> ParseResult<Self> {
        if raw.len() as u64 > MAX_MSBT_BYTES {
            return Err(ParseError::new(
                "source_size_exceeded",
                "MSBT exceeds 64 MiB",
            ));
        }
        if raw.len() < HEADER_SIZE {
            return Err(ParseError::new(
                "invalid_header",
                "header is shorter than 32 bytes",
            ));
        }
        if &raw[..8] == b"MsgStrt2" {
            return Err(ParseError::new(
                "unsupported_profile",
                "MsgStrt2 layout is not verified",
            ));
        }
        if &raw[..8] != b"MsgStdBn" {
            return Err(ParseError::new("invalid_header", "expected MsgStdBn magic"));
        }
        let order = match &raw[8..10] {
            [0xff, 0xfe] => ByteOrder::Little,
            [0xfe, 0xff] => ByteOrder::Big,
            _ => {
                return Err(ParseError::new(
                    "invalid_bom",
                    "unsupported byte order marker",
                ));
            }
        };
        if raw[0x0d] != 3 {
            return Err(ParseError::new(
                "unsupported_version",
                format!("version={}", raw[0x0d]),
            ));
        }
        let encoding = match (raw[0x0c], order) {
            (0, ByteOrder::Little) => MsbtEncoding::Utf8,
            (0, ByteOrder::Big) => {
                return Err(ParseError::new(
                    "unsupported_profile",
                    "UTF-8 with big-endian controls has no verified profile",
                ));
            }
            (1, ByteOrder::Little) => MsbtEncoding::Utf16Le,
            (1, ByteOrder::Big) => MsbtEncoding::Utf16Be,
            (value, _) => {
                return Err(ParseError::new(
                    "unsupported_encoding",
                    format!("encoding={value}"),
                ));
            }
        };
        let declared_size = order.u32(raw, 0x12)?;
        if declared_size != raw.len() {
            return Err(ParseError::new(
                "file_size_mismatch",
                format!("declared={declared_size}, actual={}", raw.len()),
            ));
        }
        let section_count = usize::from(order.u16(raw, 0x0e)?);
        if section_count > (raw.len() - HEADER_SIZE) / SECTION_HEADER_SIZE {
            return Err(ParseError::new(
                "section_count_out_of_bounds",
                format!("count={section_count}"),
            ));
        }
        Ok(Self {
            order,
            encoding,
            section_count,
        })
    }
}

struct Budget {
    remaining: usize,
}

impl Budget {
    fn charge(&mut self, bytes: usize) -> ParseResult<()> {
        self.remaining = self.remaining.checked_sub(bytes).ok_or_else(|| {
            ParseError::new("expanded_size_exceeded", "expanded messages exceed 256 MiB")
        })?;
        Ok(())
    }
}

fn parse_msbt(raw: &[u8]) -> ParseResult<MsbtFile> {
    let header = Header::parse(raw)?;
    let (label_body, text_body) = sections(raw, &header)?;
    let mut budget = Budget {
        remaining: MAX_EXPANDED_BYTES,
    };
    let labels = labels(label_body, header.order, &mut budget)?;
    let (offsets, texts) = texts(text_body, &header, &mut budget)?;
    let mut messages = HashMap::new();
    let mut records = HashMap::new();
    for (label, index) in labels {
        let offset = offsets.get(index).ok_or_else(|| {
            ParseError::new(
                "missing_text_index",
                format!("label={label}, index={index}, count={}", offsets.len()),
            )
        })?;
        let (text, record) = texts.get(offset).ok_or_else(|| {
            ParseError::new(
                "invalid_text_offset",
                format!("label={label}, offset={offset}"),
            )
        })?;
        budget.charge(
            label.len()
                + text.len()
                + record.raw.len()
                + record.tokens.len() * size_of::<MsbtToken>(),
        )?;
        for token in &record.tokens {
            budget.charge(match token {
                MsbtToken::Text(value) => value.len(),
                MsbtToken::Control(control) => control.payload.len(),
            })?;
        }
        messages.insert(label.clone(), text.clone());
        records.insert(label, record.clone());
    }
    Ok(MsbtFile {
        messages,
        records,
        source_byte_len: raw.len() as u64,
        source_sha256: crate::data::sha256_hex(raw),
    })
}

fn sections<'source>(
    raw: &'source [u8],
    header: &Header,
) -> ParseResult<(&'source [u8], &'source [u8])> {
    let mut cursor = HEADER_SIZE;
    let mut labels = None;
    let mut texts = None;
    for index in 0..header.section_count {
        let body_start = cursor
            .checked_add(SECTION_HEADER_SIZE)
            .ok_or_else(|| ParseError::new("section_out_of_bounds", format!("section={index}")))?;
        let section_header = raw.get(cursor..body_start).ok_or_else(|| {
            ParseError::new(
                "truncated_section_header",
                format!("section={index}, offset={cursor}"),
            )
        })?;
        let size = header.order.u32(section_header, 4)?;
        let body_end = body_start.checked_add(size).ok_or_else(|| {
            ParseError::new(
                "section_out_of_bounds",
                format!("section={index}, size={size}"),
            )
        })?;
        let body = raw.get(body_start..body_end).ok_or_else(|| {
            ParseError::new(
                "section_out_of_bounds",
                format!("section={index}, end={body_end}, bytes={}", raw.len()),
            )
        })?;
        let destination = match &section_header[..4] {
            b"LBL1" => Some(&mut labels),
            b"TXT2" => Some(&mut texts),
            _ => None,
        };
        if let Some(destination) = destination
            && destination.replace(body).is_some()
        {
            return Err(ParseError::new(
                "duplicate_section",
                format!("section={index}"),
            ));
        }
        cursor = body_end
            .checked_add(15)
            .map(|end| end & !15)
            .ok_or_else(|| {
                ParseError::new("section_out_of_bounds", "section alignment overflow")
            })?;
        if cursor > raw.len() {
            return Err(ParseError::new(
                "truncated_section_padding",
                format!("section={index}, end={cursor}"),
            ));
        }
    }
    if cursor != raw.len() {
        return Err(ParseError::new(
            "section_count_mismatch",
            format!("parsed_end={cursor}, bytes={}", raw.len()),
        ));
    }
    Ok((
        labels.ok_or_else(|| ParseError::new("missing_lbl1", "LBL1 section is missing"))?,
        texts.ok_or_else(|| ParseError::new("missing_txt2", "TXT2 section is missing"))?,
    ))
}

fn table_end(
    count: usize,
    width: usize,
    length: usize,
    reason: &'static str,
) -> ParseResult<usize> {
    count
        .checked_mul(width)
        .and_then(|size| size.checked_add(4))
        .filter(|end| *end <= length)
        .ok_or_else(|| {
            ParseError::new(
                reason,
                format!("count={count}, width={width}, bytes={length}"),
            )
        })
}

fn labels(
    raw: &[u8],
    order: ByteOrder,
    budget: &mut Budget,
) -> ParseResult<BTreeMap<String, usize>> {
    let count = order.u32(raw, 0)?;
    let index_end = table_end(count, 8, raw.len(), "label_bucket_count_out_of_bounds")?;
    let mut result = BTreeMap::new();
    let mut intervals = Vec::new();
    for bucket in 0..count {
        let member_count = order.u32(raw, 4 + bucket * 8)?;
        let mut cursor = order.u32(raw, 8 + bucket * 8)?;
        if member_count == 0 {
            if cursor > raw.len() {
                return Err(ParseError::new(
                    "label_offset_out_of_bounds",
                    format!("bucket={bucket}, offset={cursor}"),
                ));
            }
            continue;
        }
        if cursor < index_end || cursor >= raw.len() || member_count > (raw.len() - cursor) / 6 {
            return Err(ParseError::new(
                "label_member_count_out_of_bounds",
                format!("bucket={bucket}, count={member_count}, offset={cursor}"),
            ));
        }
        let start = cursor;
        for member in 0..member_count {
            let length = usize::from(*raw.get(cursor).ok_or_else(|| {
                ParseError::new(
                    "truncated_label_entry",
                    format!("bucket={bucket}, member={member}"),
                )
            })?);
            cursor += 1;
            let bytes = raw.get(cursor..cursor + length).ok_or_else(|| {
                ParseError::new(
                    "truncated_label_string",
                    format!("bucket={bucket}, member={member}"),
                )
            })?;
            let label = std::str::from_utf8(bytes)
                .map_err(|error| ParseError::new("invalid_label_encoding", error.to_string()))?;
            if label.is_empty() || label.contains('\0') {
                return Err(ParseError::new(
                    "invalid_label",
                    format!("bucket={bucket}, member={member}"),
                ));
            }
            cursor += length;
            let text_index = order.u32(raw, cursor)?;
            cursor += 4;
            budget.charge(length + size_of::<(String, usize)>())?;
            if result.insert(label.to_owned(), text_index).is_some() {
                return Err(ParseError::new("duplicate_label", format!("label={label}")));
            }
        }
        intervals.push((start, cursor));
    }
    intervals.sort_unstable();
    if intervals.windows(2).any(|pair| pair[0].1 > pair[1].0) {
        return Err(ParseError::new(
            "overlapping_label_buckets",
            "label bucket intervals overlap",
        ));
    }
    Ok(result)
}

type ParsedTexts = (Vec<usize>, BTreeMap<usize, (String, MsbtMessage)>);

fn texts(raw: &[u8], header: &Header, budget: &mut Budget) -> ParseResult<ParsedTexts> {
    let count = header.order.u32(raw, 0)?;
    let index_end = table_end(count, 4, raw.len(), "text_count_out_of_bounds")?;
    budget.charge(count * size_of::<usize>() * 2)?;
    let mut offsets = Vec::with_capacity(count);
    for index in 0..count {
        let offset = header.order.u32(raw, 4 + index * 4)?;
        if offset < index_end || offset >= raw.len() {
            return Err(ParseError::new(
                "text_offset_out_of_bounds",
                format!(
                    "index={index}, offset={offset}, data_start={index_end}, bytes={}",
                    raw.len()
                ),
            ));
        }
        offsets.push(offset);
    }
    let mut unique_offsets = offsets.clone();
    unique_offsets.sort_unstable();
    unique_offsets.dedup();
    let mut result = BTreeMap::new();
    for (index, start) in unique_offsets.iter().copied().enumerate() {
        let end = unique_offsets.get(index + 1).copied().unwrap_or(raw.len());
        let (message, _) =
            decode_message(&raw[start..end], header, budget).map_err(|mut error| {
                error.detail = format!("offset={start}, end={end}, {}", error.detail);
                error
            })?;
        result.insert(start, message);
    }
    Ok((offsets, result))
}

fn decode_message(
    raw: &[u8],
    header: &Header,
    budget: &mut Budget,
) -> ParseResult<((String, MsbtMessage), usize)> {
    let width = match header.encoding {
        MsbtEncoding::Utf8 => 1,
        MsbtEncoding::Utf16Le | MsbtEncoding::Utf16Be => 2,
    };
    let read_unit = |cursor| {
        if width == 1 {
            raw.get(cursor).copied().map(u16::from).ok_or_else(|| {
                ParseError::new("missing_text_terminator", "message has no terminator")
            })
        } else {
            header.order.u16(raw, cursor)
        }
    };
    let mut cursor = 0;
    let mut plain = String::new();
    let mut tokens = Vec::new();
    let mut completeness = MsbtCompleteness::Complete;
    loop {
        if cursor >= raw.len() {
            return Err(ParseError::new(
                "missing_text_terminator",
                "message has no terminator before its boundary",
            ));
        }
        let unit = read_unit(cursor)?;
        if unit == 0 {
            break;
        }
        budget.charge(size_of::<MsbtToken>())?;
        if unit == 0x0e || unit == 0x0f {
            let kind = if unit == 0x0e {
                MsbtControlKind::Start
            } else {
                MsbtControlKind::End
            };
            let header_end = cursor + width + if kind == MsbtControlKind::Start { 6 } else { 4 };
            if header_end > raw.len() {
                return Err(ParseError::new(
                    "truncated_control_header",
                    format!("offset={cursor}"),
                ));
            }
            let group = header.order.u16(raw, cursor + width)?;
            let tag = header.order.u16(raw, cursor + width + 2)?;
            let payload_size = if kind == MsbtControlKind::Start {
                usize::from(header.order.u16(raw, cursor + width + 4)?)
            } else {
                0
            };
            let payload_end = header_end + payload_size;
            let payload = raw.get(header_end..payload_end).ok_or_else(|| {
                ParseError::new(
                    "truncated_control_payload",
                    format!("offset={cursor}, length={payload_size}"),
                )
            })?;
            budget.charge(payload.len())?;
            tokens.push(MsbtToken::Control(MsbtControl {
                kind,
                group,
                tag,
                payload: payload.to_vec(),
            }));
            completeness = MsbtCompleteness::UnresolvedControls;
            cursor = payload_end;
        } else {
            let start = cursor;
            while cursor < raw.len() && !matches!(read_unit(cursor)?, 0 | 0x0e | 0x0f) {
                cursor += width;
            }
            let bytes = &raw[start..cursor];
            let text = if width == 1 {
                std::str::from_utf8(bytes)
                    .map(str::to_owned)
                    .map_err(|error| ParseError::new("invalid_text_encoding", error.to_string()))?
            } else {
                let units = bytes
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .map(|chunk| match header.order {
                        ByteOrder::Little => u16::from_le_bytes([chunk[0], chunk[1]]),
                        ByteOrder::Big => u16::from_be_bytes([chunk[0], chunk[1]]),
                    })
                    .collect::<Vec<_>>();
                String::from_utf16(&units)
                    .map_err(|error| ParseError::new("invalid_text_encoding", error.to_string()))?
            };
            budget.charge(text.len() * 2)?;
            plain.push_str(&text);
            tokens.push(MsbtToken::Text(text));
        }
    }
    let consumed = cursor + width;
    budget.charge(consumed + size_of::<MsbtMessage>())?;
    Ok((
        (
            plain,
            MsbtMessage {
                // TXT2 offsets are aligned records; the interval to the next offset may
                // include zero padding after the terminator. Keep the message bytes through
                // its terminator so token re-encoding remains lossless without treating
                // alignment padding as game text.
                raw: raw[..consumed].to_vec(),
                encoding: header.encoding,
                tokens,
                completeness,
            },
        ),
        consumed,
    ))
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
    if decompressed.len() as u64 > max_bytes {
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

    fn fixture(labels: &[(&str, u32)], texts: &[&[u8]], encoding: MsbtEncoding) -> Vec<u8> {
        let encode_u32 = |value: u32| {
            if encoding == MsbtEncoding::Utf16Be {
                value.to_be_bytes()
            } else {
                value.to_le_bytes()
            }
        };
        let mut label_body = Vec::from(encode_u32(1));
        label_body.extend_from_slice(&encode_u32(labels.len() as u32));
        label_body.extend_from_slice(&encode_u32(12));
        for (label, index) in labels {
            label_body.push(label.len() as u8);
            label_body.extend_from_slice(label.as_bytes());
            label_body.extend_from_slice(&encode_u32(*index));
        }
        let mut text_body = Vec::from(encode_u32(texts.len() as u32));
        let mut offset = 4 + texts.len() * 4;
        for text in texts {
            text_body.extend_from_slice(&encode_u32(offset as u32));
            offset += text.len();
        }
        for text in texts {
            text_body.extend_from_slice(text);
        }
        let mut raw = vec![0; HEADER_SIZE];
        raw[..8].copy_from_slice(b"MsgStdBn");
        raw[8..10].copy_from_slice(if encoding == MsbtEncoding::Utf16Be {
            &[0xfe, 0xff]
        } else {
            &[0xff, 0xfe]
        });
        raw[0x0c] = u8::from(encoding != MsbtEncoding::Utf8);
        raw[0x0d] = 3;
        raw[0x0e..0x10].copy_from_slice(if encoding == MsbtEncoding::Utf16Be {
            &[0, 2]
        } else {
            &[2, 0]
        });
        for (magic, body) in [(b"LBL1", label_body), (b"TXT2", text_body)] {
            raw.extend_from_slice(magic);
            raw.extend_from_slice(&encode_u32(body.len() as u32));
            raw.extend_from_slice(&[0; 8]);
            raw.extend_from_slice(&body);
            raw.resize(raw.len().next_multiple_of(16), 0xab);
        }
        let size = raw.len() as u32;
        raw[0x12..0x16].copy_from_slice(&encode_u32(size));
        raw
    }

    fn parse(raw: &[u8]) -> MsbtFile {
        MsbtFile::parse_with_source(raw, "fixture", &mut MsbtReport::default())
            .expect("valid MSBT fixture")
    }

    fn rejection(raw: &[u8], reason: &str) {
        let mut report = MsbtReport::default();
        assert!(MsbtFile::parse_with_source(raw, "invalid-fixture", &mut report).is_err());
        assert!(
            report.entries.iter().any(|entry| entry.1 == reason),
            "expected {reason}, got {:?}",
            report.entries
        );
    }

    fn text_section(raw: &[u8]) -> usize {
        (HEADER_SIZE
            + SECTION_HEADER_SIZE
            + u32::from_le_bytes(raw[36..40].try_into().expect("size bytes")) as usize)
            .next_multiple_of(16)
    }

    fn reencode(record: &MsbtMessage) -> Vec<u8> {
        let mut bytes = Vec::new();
        let append_unit = |output: &mut Vec<u8>, unit: u16| {
            output.extend_from_slice(&match record.encoding {
                MsbtEncoding::Utf8 | MsbtEncoding::Utf16Le => unit.to_le_bytes(),
                MsbtEncoding::Utf16Be => unit.to_be_bytes(),
            });
        };
        for token in &record.tokens {
            match token {
                MsbtToken::Text(text) => match record.encoding {
                    MsbtEncoding::Utf8 => bytes.extend_from_slice(text.as_bytes()),
                    _ => {
                        for unit in text.encode_utf16() {
                            append_unit(&mut bytes, unit);
                        }
                    }
                },
                MsbtToken::Control(control) => {
                    let marker = match control.kind {
                        MsbtControlKind::Start => 0x0e,
                        MsbtControlKind::End => 0x0f,
                    };
                    if record.encoding == MsbtEncoding::Utf8 {
                        bytes.push(marker as u8);
                    } else {
                        append_unit(&mut bytes, marker);
                    }
                    append_unit(&mut bytes, control.group);
                    append_unit(&mut bytes, control.tag);
                    if control.kind == MsbtControlKind::Start {
                        append_unit(&mut bytes, control.payload.len() as u16);
                        bytes.extend_from_slice(&control.payload);
                    }
                }
            }
        }
        if record.encoding == MsbtEncoding::Utf8 {
            bytes.push(0);
        } else {
            append_unit(&mut bytes, 0);
        }
        bytes
    }

    #[test]
    fn utf8_text_preserves_whitespace_and_original_bytes() {
        let text = " 名称\n说明 \0".as_bytes();
        let parsed = parse(&fixture(&[("MIID_Name", 0)], &[text], MsbtEncoding::Utf8));
        assert_eq!(parsed.messages["MIID_Name"], " 名称\n说明 ");
        let record = &parsed.records["MIID_Name"];
        assert_eq!(record.raw, text);
        assert_eq!(record.encoding, MsbtEncoding::Utf8);
        assert_eq!(record.completeness, MsbtCompleteness::Complete);
        assert_eq!(reencode(record), text);
    }

    #[test]
    fn aligned_text_interval_padding_is_not_part_of_message_raw_bytes() {
        let parsed = parse(&fixture(
            &[("First", 0), ("Second", 1)],
            &[b"first\0\0\0", b"second\0"],
            MsbtEncoding::Utf8,
        ));
        let first = &parsed.records["First"];
        assert_eq!(first.raw, b"first\0");
        assert_eq!(reencode(first), first.raw);
        assert_eq!(parsed.records["Second"].raw, b"second\0");
    }

    #[test]
    fn utf8_controls_with_nul_payload_and_closing_tags_are_lossless() {
        let mut text = b"Alpha".to_vec();
        text.extend_from_slice(&[0x0e, 1, 0, 2, 0, 2, 0, 0, 0x41]);
        text.extend_from_slice(b"Omega");
        text.extend_from_slice(&[0x0f, 1, 0, 2, 0, 0]);
        let parsed = parse(&fixture(&[("Name", 0)], &[&text], MsbtEncoding::Utf8));
        assert_eq!(parsed.messages["Name"], "AlphaOmega");
        assert_eq!(parsed.records["Name"].raw, text);
        assert_eq!(reencode(&parsed.records["Name"]), text);
        assert_eq!(
            parsed.records["Name"].completeness,
            MsbtCompleteness::UnresolvedControls
        );
        assert_eq!(
            parsed.records["Name"].tokens,
            vec![
                MsbtToken::Text("Alpha".into()),
                MsbtToken::Control(MsbtControl {
                    kind: MsbtControlKind::Start,
                    group: 1,
                    tag: 2,
                    payload: vec![0, 0x41]
                }),
                MsbtToken::Text("Omega".into()),
                MsbtToken::Control(MsbtControl {
                    kind: MsbtControlKind::End,
                    group: 1,
                    tag: 2,
                    payload: vec![]
                }),
            ]
        );
    }

    #[test]
    fn utf16_controls_preserve_unknown_semantics_and_suffix() {
        let mut text = Vec::new();
        for unit in [0x5263u16, 0x0e, 9, 7, 4, 0, 1, 0x8aac, 0x0f, 9, 7, 0] {
            text.extend_from_slice(&unit.to_le_bytes());
        }
        let parsed = parse(&fixture(&[("Name", 0)], &[&text], MsbtEncoding::Utf16Le));
        assert_eq!(parsed.messages["Name"], "剣説");
        assert_eq!(parsed.records["Name"].raw, text);
        assert_eq!(reencode(&parsed.records["Name"]), text);
        assert_eq!(parsed.records["Name"].encoding, MsbtEncoding::Utf16Le);
        assert_eq!(
            parsed.records["Name"].completeness,
            MsbtCompleteness::UnresolvedControls
        );
    }

    #[test]
    fn big_endian_utf16_preserves_control_fields_and_surrogate_pairs() {
        let mut text = Vec::new();
        for unit in [
            0xd83du16, 0xde00, 0x0e, 0x1234, 0x5678, 2, 0, 0x0f, 0x1234, 0x5678, 0,
        ] {
            text.extend_from_slice(&unit.to_be_bytes());
        }
        let parsed = parse(&fixture(&[("Name", 0)], &[&text], MsbtEncoding::Utf16Be));
        assert_eq!(parsed.messages["Name"], "😀");
        assert_eq!(parsed.records["Name"].encoding, MsbtEncoding::Utf16Be);
        assert_eq!(reencode(&parsed.records["Name"]), text);
    }

    #[test]
    fn truncated_start_control_header_is_rejected() {
        rejection(
            &fixture(&[("Name", 0)], &[&[0x0e, 1, 2, 0]], MsbtEncoding::Utf8),
            "truncated_control_header",
        );
    }

    #[test]
    fn labels_cannot_read_outside_their_declared_section() {
        let mut raw = fixture(&[("Name", 0)], &[b"valid\0"], MsbtEncoding::Utf8);
        raw[60] = 0xff;
        rejection(&raw, "truncated_label_string");
    }

    #[test]
    fn decoded_expansion_has_an_independent_budget() {
        let header = Header {
            order: ByteOrder::Little,
            encoding: MsbtEncoding::Utf8,
            section_count: 2,
        };
        let mut budget = Budget { remaining: 1 };
        let result = decode_message(b"text\0", &header, &mut budget);
        assert_eq!(
            result
                .expect_err("budget must reject the decoded allocation")
                .reason,
            "expanded_size_exceeded"
        );
    }

    #[test]
    fn missing_terminator_cannot_consume_the_next_text() {
        rejection(
            &fixture(
                &[("First", 0), ("Second", 1)],
                &[b"first", b"second\0"],
                MsbtEncoding::Utf8,
            ),
            "missing_text_terminator",
        );
    }

    #[test]
    fn control_payload_cannot_consume_the_next_text() {
        let text = [0x0e, 1, 0, 2, 0, 16, 0, 0];
        rejection(
            &fixture(
                &[("First", 0), ("Second", 1)],
                &[&text, b"next message\0"],
                MsbtEncoding::Utf8,
            ),
            "truncated_control_payload",
        );
    }

    #[test]
    fn closing_control_header_cannot_consume_the_next_text() {
        rejection(
            &fixture(
                &[("First", 0), ("Second", 1)],
                &[&[0x0f, 1, 0], b"next\0"],
                MsbtEncoding::Utf8,
            ),
            "truncated_control_header",
        );
    }

    #[test]
    fn invalid_bom_encoding_and_version_are_rejected() {
        let raw = fixture(&[("Name", 0)], &[b"valid\0"], MsbtEncoding::Utf8);
        for (offset, value, reason) in [
            (8, 0, "invalid_bom"),
            (0x0c, 2, "unsupported_encoding"),
            (0x0d, 0, "unsupported_version"),
        ] {
            let mut invalid = raw.clone();
            invalid[offset] = value;
            rejection(&invalid, reason);
        }
        let mut alternate = raw;
        alternate[..8].copy_from_slice(b"MsgStrt2");
        rejection(&alternate, "unsupported_profile");
    }

    #[test]
    fn declared_file_size_and_section_count_are_exact() {
        let raw = fixture(&[("Name", 0)], &[b"valid\0"], MsbtEncoding::Utf8);
        let mut invalid_size = raw.clone();
        invalid_size[0x12..0x16].copy_from_slice(&0u32.to_le_bytes());
        rejection(&invalid_size, "file_size_mismatch");
        let mut invalid_count = raw;
        invalid_count[0x0e..0x10].copy_from_slice(&1u16.to_le_bytes());
        rejection(&invalid_count, "section_count_mismatch");
    }

    #[test]
    fn section_size_cannot_fall_back_to_the_entire_file() {
        let mut raw = fixture(&[("Name", 0)], &[b"valid\0"], MsbtEncoding::Utf8);
        raw[36..40].copy_from_slice(&u32::MAX.to_le_bytes());
        rejection(&raw, "section_out_of_bounds");
    }

    #[test]
    fn section_markers_in_padding_are_not_parsed() {
        let mut raw = fixture(&[("Name", 0)], &[b"valid\0"], MsbtEncoding::Utf8);
        raw[0x16..0x1e].copy_from_slice(b"LBL1TXT2");
        assert_eq!(parse(&raw).messages["Name"], "valid");
    }

    #[test]
    fn duplicate_sections_and_labels_are_rejected() {
        let mut raw = fixture(&[("Name", 0)], &[b"valid\0"], MsbtEncoding::Utf8);
        let start = text_section(&raw);
        raw[start..start + 4].copy_from_slice(b"LBL1");
        rejection(&raw, "duplicate_section");
        rejection(
            &fixture(
                &[("Name", 0), ("Name", 1)],
                &[b"first\0", b"second\0"],
                MsbtEncoding::Utf8,
            ),
            "duplicate_label",
        );
    }

    #[test]
    fn label_indices_and_counts_are_bounded() {
        rejection(
            &fixture(&[("Name", 1)], &[b"valid\0"], MsbtEncoding::Utf8),
            "missing_text_index",
        );
        let mut raw = fixture(&[("Name", 0)], &[b"valid\0"], MsbtEncoding::Utf8);
        raw[48..52].copy_from_slice(&u32::MAX.to_le_bytes());
        rejection(&raw, "label_bucket_count_out_of_bounds");
    }

    #[test]
    fn text_count_and_offsets_are_bounded() {
        let raw = fixture(&[("Name", 0)], &[b"valid\0"], MsbtEncoding::Utf8);
        let body = text_section(&raw) + SECTION_HEADER_SIZE;
        let mut invalid_count = raw.clone();
        invalid_count[body..body + 4].copy_from_slice(&u32::MAX.to_le_bytes());
        rejection(&invalid_count, "text_count_out_of_bounds");
        let mut invalid_offset = raw;
        invalid_offset[body + 4..body + 8].copy_from_slice(&4u32.to_le_bytes());
        rejection(&invalid_offset, "text_offset_out_of_bounds");
    }

    #[test]
    fn multiple_labels_and_shared_offsets_preserve_each_identity() {
        let mut raw = fixture(
            &[("First", 0), ("Second", 1)],
            &[b"shared\0", b"unused\0"],
            MsbtEncoding::Utf8,
        );
        let body = text_section(&raw) + SECTION_HEADER_SIZE;
        let first = raw[body + 4..body + 8].to_vec();
        raw[body + 8..body + 12].copy_from_slice(&first);
        let parsed = parse(&raw);
        assert_eq!(parsed.messages["First"], "shared");
        assert_eq!(parsed.records["First"], parsed.records["Second"]);
    }

    #[test]
    fn invalid_utf8_and_utf16_are_not_replaced_lossily() {
        rejection(
            &fixture(&[("Name", 0)], &[&[0xff, 0]], MsbtEncoding::Utf8),
            "invalid_text_encoding",
        );
        rejection(
            &fixture(&[("Name", 0)], &[&[0, 0xd8, 0, 0]], MsbtEncoding::Utf16Le),
            "invalid_text_encoding",
        );
    }

    #[test]
    fn decompression_size_remains_bounded() {
        let compressed = zstd::stream::encode_all(&b"MsgStdBn"[..], 1).expect("compress fixture");
        let mut report = MsbtReport::default();
        assert!(decompress_msbt(&compressed, 4, "bounded", &mut report).is_err());
        assert!(
            report
                .entries
                .iter()
                .any(|entry| entry.1 == "decompressed_size_exceeded")
        );
    }

    #[test]
    fn empty_catalog_is_structurally_valid() {
        let parsed = parse(&fixture(&[], &[], MsbtEncoding::Utf8));
        assert!(parsed.messages.is_empty());
        assert!(parsed.records.is_empty());
    }

    #[test]
    #[ignore = "requires FEFW_REAL_MSBT_PATH pointing to an original .msbt or .msbt.zst file"]
    fn real_msbt_profile_smoke() {
        let path = std::env::var_os("FEFW_REAL_MSBT_PATH")
            .filter(|value| !value.is_empty())
            .map(std::path::PathBuf::from)
            .expect("set FEFW_REAL_MSBT_PATH to one original .msbt or .msbt.zst file");
        let mut report = MsbtReport::default();
        let parsed = MsbtFile::open(&path, &mut report).unwrap_or_else(|error| {
            panic!("real MSBT profile rejected {}: {error}", path.display())
        });
        assert_eq!(
            parsed.messages.len(),
            parsed.records.len(),
            "text/raw label counts disagree in {}",
            path.display()
        );
        let mut records: Vec<_> = parsed.records.iter().collect();
        records.sort_by_key(|(label, _)| *label);
        let mut encodings = BTreeMap::new();
        let mut controls = BTreeMap::new();
        let mut raw_bytes = 0usize;
        let mut unresolved = 0usize;
        for (label, record) in records {
            let encoded = reencode(record);
            let mismatch = encoded
                .iter()
                .zip(&record.raw)
                .position(|(left, right)| left != right)
                .unwrap_or(encoded.len().min(record.raw.len()));
            assert!(
                encoded == record.raw,
                "token round-trip differs for label {label:?} in {}: raw_bytes={}, encoded_bytes={}, first_difference={mismatch}; inspect terminator/trailing bytes and control syntax without discarding source data",
                path.display(),
                record.raw.len(),
                encoded.len()
            );
            raw_bytes += record.raw.len();
            unresolved += usize::from(record.completeness == MsbtCompleteness::UnresolvedControls);
            let encoding = match record.encoding {
                MsbtEncoding::Utf8 => "utf8-le",
                MsbtEncoding::Utf16Le => "utf16-le",
                MsbtEncoding::Utf16Be => "utf16-be",
            };
            *encodings.entry(encoding).or_insert(0usize) += 1;
            for token in &record.tokens {
                if let MsbtToken::Control(control) = token {
                    let marker = match control.kind {
                        MsbtControlKind::Start => "0x0e",
                        MsbtControlKind::End => "0x0f",
                    };
                    *controls
                        .entry((marker, control.group, control.tag))
                        .or_insert(0usize) += 1;
                }
            }
        }
        println!(
            "real_msbt_profile_smoke: messages={}, raw_bytes={raw_bytes}, unresolved_messages={unresolved}, encodings={encodings:?}, control_kinds={}",
            parsed.records.len(),
            controls.len()
        );
        for ((marker, group, tag), count) in controls.iter().take(32) {
            println!("control marker={marker}, group={group}, tag={tag}, occurrences={count}");
        }
        if controls.len() > 32 {
            println!("additional_control_kinds={}", controls.len() - 32);
        }
    }
}
