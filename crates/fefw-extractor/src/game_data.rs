//! Bounded decoding of GameData records with an explicitly supplied disk layout.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::ops::Range;

const DESCRIPTOR_SIZE: usize = 32;
const MAX_SOURCE_BYTES: usize = 64 * 1024 * 1024;
const MAX_FIELDS: usize = 4096;
const MAX_ROWS: usize = 65_536;
const MAX_DECODED_CELLS: usize = 1_000_000;
const MAX_STRING_BYTES: usize = 16 * 1024;
const MAX_DECODED_BYTES: usize = 64 * 1024 * 1024;

/// Disk regions established by a format-specific header reader.
#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct GameDataLayout {
    pub descriptor_range: Range<usize>,
    pub row_range: Range<usize>,
    pub row_size: usize,
    pub row_count: usize,
    pub string_range: Range<usize>,
    pub pointer_base: usize,
    pub key_offset: usize,
    pub string_types: Vec<String>,
}

/// A field descriptor retains its original type even when its value is opaque.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct GameDataField {
    pub name: String,
    pub type_name: String,
    pub source_offset: usize,
    pub offset: usize,
    pub size: usize,
}

/// Values whose interpretation is supported by the supplied disk layout.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum GameDataValue {
    Unsigned(u8),
    Text(Option<String>),
    Opaque(Vec<u8>),
}

/// One record identity, independent of all message references in its fields.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct GameDataRow {
    pub id: String,
    pub source_offset: usize,
    pub fields: BTreeMap<String, GameDataValue>,
}

/// Decoded records and the descriptors used to locate their values.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct GameDataTable {
    pub fields: Vec<GameDataField>,
    pub rows: Vec<GameDataRow>,
}

/// A structured decoding failure with the offending source position when known.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum GameDataError {
    InvalidLayout(&'static str),
    LimitExceeded(&'static str),
    Truncated { offset: usize, size: usize },
    InvalidDescriptor { offset: usize, reason: &'static str },
    InvalidPointer { offset: usize },
    UnterminatedString { offset: usize },
    InvalidUtf8 { offset: usize },
    EmptyIdentity { offset: usize },
    DuplicateIdentity { offset: usize, id: String },
}

impl fmt::Display for GameDataError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidLayout(reason) => write!(formatter, "invalid GameData layout: {reason}"),
            Self::LimitExceeded(limit) => write!(formatter, "GameData {limit} limit exceeded"),
            Self::Truncated { offset, size } => {
                write!(
                    formatter,
                    "truncated GameData field at {offset:#x}, size {size}"
                )
            }
            Self::InvalidDescriptor { offset, reason } => {
                write!(
                    formatter,
                    "invalid GameData descriptor at {offset:#x}: {reason}"
                )
            }
            Self::InvalidPointer { offset } => {
                write!(formatter, "invalid GameData string pointer at {offset:#x}")
            }
            Self::UnterminatedString { offset } => {
                write!(formatter, "unterminated GameData string at {offset:#x}")
            }
            Self::InvalidUtf8 { offset } => {
                write!(formatter, "invalid GameData UTF-8 at {offset:#x}")
            }
            Self::EmptyIdentity { offset } => {
                write!(formatter, "empty GameData record identity at {offset:#x}")
            }
            Self::DuplicateIdentity { offset, id } => {
                write!(
                    formatter,
                    "duplicate GameData record identity {id:?} at {offset:#x}"
                )
            }
        }
    }
}

impl std::error::Error for GameDataError {}

/// Decode only descriptor-addressed rows; no identity is inferred from the string pool.
///
/// The caller must establish the disk regions from a supported file header. The
/// runtime row layout does not establish those regions. Only `u8` and `b8` type
/// names are interpreted without an explicit string-type mapping.
///
/// # Errors
///
/// Invalid regions, descriptors, pointers, UTF-8, duplicate identities and
/// resource limits fail the whole table before any rows can be published.
pub(crate) fn parse(
    source: &[u8],
    layout: &GameDataLayout,
) -> Result<GameDataTable, GameDataError> {
    validate_layout(source, layout)?;
    let mut budget = MAX_DECODED_BYTES;
    let fields = read_fields(source, layout, &mut budget)?;
    let mut rows = Vec::with_capacity(layout.row_count);
    let mut identities = BTreeSet::new();

    for row_index in 0..layout.row_count {
        let source_offset = layout.row_range.start + row_index * layout.row_size;
        let id = read_text(
            source,
            source_offset + layout.key_offset,
            layout,
            &mut budget,
        )?
        .filter(|value| !value.is_empty())
        .ok_or(GameDataError::EmptyIdentity {
            offset: source_offset,
        })?;
        spend(&mut budget, id.len())?;
        if !identities.insert(id.clone()) {
            return Err(GameDataError::DuplicateIdentity {
                offset: source_offset,
                id,
            });
        }
        let mut values = BTreeMap::new();
        for field in &fields {
            let offset = source_offset + field.offset;
            let value = if matches!(field.type_name.as_str(), "u8" | "b8") {
                GameDataValue::Unsigned(source[offset])
            } else if layout.string_types.contains(&field.type_name) {
                GameDataValue::Text(read_text(source, offset, layout, &mut budget)?)
            } else {
                spend(&mut budget, field.size)?;
                GameDataValue::Opaque(source[offset..offset + field.size].to_vec())
            };
            spend(&mut budget, field.name.len())?;
            values.insert(field.name.clone(), value);
        }
        rows.push(GameDataRow {
            id,
            source_offset,
            fields: values,
        });
    }

    Ok(GameDataTable { fields, rows })
}

fn validate_layout(source: &[u8], layout: &GameDataLayout) -> Result<(), GameDataError> {
    if source.len() > MAX_SOURCE_BYTES {
        return Err(GameDataError::LimitExceeded("source size"));
    }
    let ranges = [
        &layout.descriptor_range,
        &layout.row_range,
        &layout.string_range,
    ];
    for range in ranges {
        if range.start > range.end || range.end > source.len() {
            return Err(GameDataError::InvalidLayout("region is outside the source"));
        }
    }
    if overlaps(&layout.descriptor_range, &layout.row_range)
        || overlaps(&layout.descriptor_range, &layout.string_range)
        || overlaps(&layout.row_range, &layout.string_range)
    {
        return Err(GameDataError::InvalidLayout("regions overlap"));
    }
    let descriptor_bytes = layout.descriptor_range.len();
    if descriptor_bytes == 0 || !descriptor_bytes.is_multiple_of(DESCRIPTOR_SIZE) {
        return Err(GameDataError::InvalidLayout(
            "descriptor region has an invalid size",
        ));
    }
    if descriptor_bytes / DESCRIPTOR_SIZE > MAX_FIELDS {
        return Err(GameDataError::LimitExceeded("field count"));
    }
    if (descriptor_bytes / DESCRIPTOR_SIZE)
        .checked_mul(layout.row_count)
        .is_none_or(|cells| cells > MAX_DECODED_CELLS)
    {
        return Err(GameDataError::LimitExceeded("decoded cell count"));
    }
    if layout.row_count > MAX_ROWS {
        return Err(GameDataError::LimitExceeded("row count"));
    }
    if layout.row_size == 0 || !layout.row_size.is_multiple_of(8) {
        return Err(GameDataError::InvalidLayout(
            "record size is not eight-byte aligned",
        ));
    }
    if layout.row_size.checked_mul(layout.row_count) != Some(layout.row_range.len()) {
        return Err(GameDataError::InvalidLayout(
            "record count does not match the row region",
        ));
    }
    if layout
        .key_offset
        .checked_add(8)
        .is_none_or(|end| end > layout.row_size)
    {
        return Err(GameDataError::InvalidLayout(
            "record key is outside the row",
        ));
    }
    if layout.pointer_base >= source.len() {
        return Err(GameDataError::InvalidLayout(
            "pointer base is outside the source",
        ));
    }
    let mut string_types = BTreeSet::new();
    for type_name in &layout.string_types {
        if type_name.is_empty()
            || matches!(type_name.as_str(), "u8" | "b8")
            || !string_types.insert(type_name)
        {
            return Err(GameDataError::InvalidLayout(
                "string type mapping is ambiguous",
            ));
        }
    }
    Ok(())
}

fn read_fields(
    source: &[u8],
    layout: &GameDataLayout,
    budget: &mut usize,
) -> Result<Vec<GameDataField>, GameDataError> {
    let mut fields = Vec::with_capacity(layout.descriptor_range.len() / DESCRIPTOR_SIZE);
    let mut names = BTreeSet::new();
    let mut spans = Vec::new();

    for source_offset in layout.descriptor_range.clone().step_by(DESCRIPTOR_SIZE) {
        let invalid = |reason| GameDataError::InvalidDescriptor {
            offset: source_offset,
            reason,
        };
        let base_name = read_text(source, source_offset, layout, budget)?
            .filter(|value| !value.is_empty())
            .ok_or_else(|| invalid("missing field name"))?;
        let type_name = read_text(source, source_offset + 8, layout, budget)?
            .filter(|value| !value.is_empty())
            .ok_or_else(|| invalid("missing field type"))?;
        let name = if names.insert(base_name.clone()) {
            base_name
        } else {
            // GameData descriptors may intentionally repeat a display field name for
            // variant blocks (for example, multiple conditional stat ranges). Keep all
            // descriptors addressable without collapsing their row bytes; profiles can
            // continue to bind the first occurrence by its original name and use #N for
            // later occurrences.
            let mut suffix = 2usize;
            loop {
                let candidate = format!("{base_name}#{suffix}");
                if names.insert(candidate.clone()) {
                    break candidate;
                }
                suffix += 1;
            }
        };
        spend(budget, name.len())?;
        let size = usize::try_from(i32::from_le_bytes(read_array(source, source_offset + 24)?))
            .map_err(|_| invalid("negative field size"))?;
        let offset = usize::try_from(i32::from_le_bytes(read_array(source, source_offset + 28)?))
            .map_err(|_| invalid("negative field offset"))?;
        let end = offset
            .checked_add(size)
            .ok_or_else(|| invalid("field range overflows"))?;
        if size == 0 || end > layout.row_size {
            return Err(invalid("field range is outside the row"));
        }
        if matches!(type_name.as_str(), "u8" | "b8") && size != 1 {
            return Err(invalid("u8 and b8 fields must occupy one byte"));
        }
        if layout.string_types.contains(&type_name) && size != 8 {
            return Err(invalid("string reference must occupy eight bytes"));
        }
        let span = offset..end;
        if spans.iter().any(|other| overlaps(other, &span)) {
            return Err(invalid("fields overlap"));
        }
        spans.push(span);
        fields.push(GameDataField {
            name,
            type_name,
            source_offset,
            offset,
            size,
        });
    }

    Ok(fields)
}

fn read_text(
    source: &[u8],
    pointer_offset: usize,
    layout: &GameDataLayout,
    budget: &mut usize,
) -> Result<Option<String>, GameDataError> {
    let pointer = u64::from_le_bytes(read_array(source, pointer_offset)?);
    if pointer == 0 {
        return Ok(None);
    }
    let invalid = || GameDataError::InvalidPointer {
        offset: pointer_offset,
    };
    let relative = usize::try_from(pointer).map_err(|_| invalid())?;
    let offset = layout
        .pointer_base
        .checked_add(relative)
        .ok_or_else(invalid)?;
    if !layout.string_range.contains(&offset) {
        return Err(invalid());
    }
    let available = &source[offset..layout.string_range.end];
    let bounded = &available[..available.len().min(MAX_STRING_BYTES + 1)];
    let end = bounded.iter().position(|byte| *byte == 0).ok_or({
        if available.len() > MAX_STRING_BYTES {
            GameDataError::LimitExceeded("string size")
        } else {
            GameDataError::UnterminatedString { offset }
        }
    })?;
    let text = std::str::from_utf8(&available[..end])
        .map_err(|_| GameDataError::InvalidUtf8 { offset })?;
    spend(budget, end)?;
    Ok(Some(text.to_owned()))
}

fn read_array<const SIZE: usize>(
    source: &[u8],
    offset: usize,
) -> Result<[u8; SIZE], GameDataError> {
    let end = offset
        .checked_add(SIZE)
        .ok_or(GameDataError::Truncated { offset, size: SIZE })?;
    let bytes = source
        .get(offset..end)
        .ok_or(GameDataError::Truncated { offset, size: SIZE })?;
    let mut output = [0; SIZE];
    output.copy_from_slice(bytes);
    Ok(output)
}

fn spend(budget: &mut usize, bytes: usize) -> Result<(), GameDataError> {
    *budget = budget
        .checked_sub(bytes)
        .ok_or(GameDataError::LimitExceeded("decoded size"))?;
    Ok(())
}

fn overlaps(left: &Range<usize>, right: &Range<usize>) -> bool {
    !left.is_empty() && !right.is_empty() && left.start < right.end && right.start < left.end
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text_pointer(source: &mut Vec<u8>, value: &str) -> u64 {
        let pointer = u64::try_from(source.len() - 32).expect("fixture pointer fits u64");
        source.extend_from_slice(value.as_bytes());
        source.push(0);
        pointer
    }

    fn write_pointer(source: &mut [u8], offset: usize, value: u64) {
        source[offset..offset + 8].copy_from_slice(&value.to_le_bytes());
    }

    fn fixture() -> (Vec<u8>, GameDataLayout) {
        let row_start = 160;
        let row_size = 48;
        let string_start = row_start + row_size * 2;
        let mut source = vec![0; string_start];
        for (index, (name, type_name, size, offset)) in [
            ("表示名", "fixture_text_ref", 8_i32, 24_i32),
            ("説明", "fixture_text_ref", 8, 32),
            ("種類", "u8", 1, 40),
            ("不明", "unverified_type", 2, 42),
        ]
        .into_iter()
        .enumerate()
        {
            let descriptor = 32 + index * DESCRIPTOR_SIZE;
            let name_pointer = text_pointer(&mut source, name);
            let type_pointer = text_pointer(&mut source, type_name);
            write_pointer(&mut source, descriptor, name_pointer);
            write_pointer(&mut source, descriptor + 8, type_pointer);
            source[descriptor + 24..descriptor + 28].copy_from_slice(&size.to_le_bytes());
            source[descriptor + 28..descriptor + 32].copy_from_slice(&offset.to_le_bytes());
        }
        for (index, (id, name, help)) in [
            (
                "IID_盾たちの肖像画",
                "MIID_ShieldsPortrait",
                "MIID_H_ShieldsPortrait",
            ),
            ("IID_鉄の剣", "MIID_IronSword", "MIID_H_IronSword"),
        ]
        .into_iter()
        .enumerate()
        {
            let row = row_start + index * row_size;
            let id_pointer = text_pointer(&mut source, id);
            let name_pointer = text_pointer(&mut source, name);
            let help_pointer = text_pointer(&mut source, help);
            write_pointer(&mut source, row + 8, id_pointer);
            write_pointer(&mut source, row + 24, name_pointer);
            write_pointer(&mut source, row + 32, help_pointer);
            source[row + 40] = 13;
            source[row + 42..row + 44].copy_from_slice(&[0xAA, 0xBB]);
        }
        text_pointer(&mut source, "IID_H_ThisIsNotAnEntity");
        let layout = GameDataLayout {
            descriptor_range: 32..row_start,
            row_range: row_start..string_start,
            row_size,
            row_count: 2,
            string_range: string_start..source.len(),
            pointer_base: 32,
            key_offset: 8,
            string_types: vec!["fixture_text_ref".to_owned()],
        };
        (source, layout)
    }

    #[test]
    fn names_and_help_references_do_not_create_extra_identities() {
        let (source, layout) = fixture();
        let table = parse(&source, &layout).expect("bounded fixture decodes");
        assert_eq!(table.rows.len(), 2);
        assert_eq!(table.rows[0].id, "IID_盾たちの肖像画");
        assert_eq!(table.rows[1].id, "IID_鉄の剣");
        assert_eq!(
            table.rows[0].fields["表示名"],
            GameDataValue::Text(Some("MIID_ShieldsPortrait".into()))
        );
        assert_eq!(
            table.rows[0].fields["説明"],
            GameDataValue::Text(Some("MIID_H_ShieldsPortrait".into()))
        );
        assert_eq!(table.rows[0].fields["種類"], GameDataValue::Unsigned(13));
        assert_eq!(
            table.rows[0].fields["不明"],
            GameDataValue::Opaque(vec![0xAA, 0xBB])
        );
    }

    #[test]
    fn repeated_descriptor_names_remain_addressable() {
        let (mut source, layout) = fixture();
        let name_pointer = source[96..104].to_owned();
        source[128..136].copy_from_slice(&name_pointer);
        let table = parse(&source, &layout).expect("repeated descriptor names decode");
        assert_eq!(table.rows[0].fields["種類"], GameDataValue::Unsigned(13));
        assert_eq!(
            table.rows[0].fields["種類#2"],
            GameDataValue::Opaque(vec![0xAA, 0xBB])
        );
    }

    #[test]
    fn unrelated_string_pool_ids_are_not_records() {
        let (mut source, mut layout) = fixture();
        for id in ["IID_Fake", "MIID_Fake", "SID_Fake", "MSID_H_Fake"] {
            text_pointer(&mut source, id);
        }
        layout.string_range.end = source.len();
        let table = parse(&source, &layout).expect("extra strings do not change records");
        assert_eq!(table.rows.len(), layout.row_count);
    }

    #[test]
    fn text_types_require_explicit_mapping() {
        let (source, mut layout) = fixture();
        layout.string_types.clear();
        let table = parse(&source, &layout).expect("unknown fields remain opaque");
        assert!(matches!(
            table.rows[0].fields["説明"],
            GameDataValue::Opaque(_)
        ));
    }

    #[test]
    fn malformed_field_ranges_fail_the_whole_table() {
        for value in [-1_i32, 47, i32::MAX] {
            let (mut source, layout) = fixture();
            source[60..64].copy_from_slice(&value.to_le_bytes());
            assert!(
                matches!(
                    parse(&source, &layout),
                    Err(GameDataError::InvalidDescriptor { .. })
                ),
                "offset {value}"
            );
        }
    }

    #[test]
    fn duplicate_identities_are_rejected_and_fields_are_disambiguated() {
        let (mut source, layout) = fixture();
        let first_name = u64::from_le_bytes(read_array(&source, 32).expect("fixture field"));
        write_pointer(&mut source, 64, first_name);
        let table = parse(&source, &layout).expect("repeated descriptor names are valid");
        assert!(table.rows[0].fields.contains_key("表示名#2"));

        let (mut source, layout) = fixture();
        let first_id = u64::from_le_bytes(read_array(&source, 168).expect("fixture key"));
        write_pointer(&mut source, 216, first_id);
        assert!(matches!(
            parse(&source, &layout),
            Err(GameDataError::DuplicateIdentity { .. })
        ));
    }

    #[test]
    fn truncated_input_never_publishes_a_partial_table() {
        let (source, layout) = fixture();
        for length in 0..source.len() {
            assert!(
                parse(&source[..length], &layout).is_err(),
                "truncated length {length}"
            );
        }
    }

    #[test]
    fn pointers_must_target_the_bounded_string_region() {
        for pointer in [1_u64, u64::MAX] {
            let (mut source, layout) = fixture();
            write_pointer(&mut source, 168, pointer);
            assert!(matches!(
                parse(&source, &layout),
                Err(GameDataError::InvalidPointer { .. })
            ));
        }
    }

    #[test]
    fn invalid_utf8_and_unterminated_keys_are_rejected() {
        let (mut source, layout) = fixture();
        let pointer = u64::from_le_bytes(read_array(&source, 168).expect("fixture key"));
        let offset = 32 + usize::try_from(pointer).expect("fixture pointer");
        source[offset] = 0xFF;
        assert_eq!(
            parse(&source, &layout),
            Err(GameDataError::InvalidUtf8 { offset })
        );

        let (mut source, mut layout) = fixture();
        let pointer = u64::try_from(source.len() - 32).expect("fixture pointer");
        let offset = source.len();
        source.extend_from_slice(b"IID_missing_terminator");
        layout.string_range.end = source.len();
        write_pointer(&mut source, 168, pointer);
        assert_eq!(
            parse(&source, &layout),
            Err(GameDataError::UnterminatedString { offset })
        );
    }

    #[test]
    fn null_help_is_distinct_from_an_empty_record_identity() {
        let (mut source, layout) = fixture();
        write_pointer(&mut source, 192, 0);
        let table = parse(&source, &layout).expect("null optional message is supported");
        assert_eq!(table.rows[0].fields["説明"], GameDataValue::Text(None));
        write_pointer(&mut source, 168, 0);
        assert_eq!(
            parse(&source, &layout),
            Err(GameDataError::EmptyIdentity { offset: 160 })
        );
    }

    #[test]
    fn primitive_widths_and_overlapping_fields_are_rejected() {
        let (mut source, layout) = fixture();
        source[120..124].copy_from_slice(&2_i32.to_le_bytes());
        assert!(matches!(
            parse(&source, &layout),
            Err(GameDataError::InvalidDescriptor {
                reason: "u8 and b8 fields must occupy one byte",
                ..
            })
        ));

        let (mut source, layout) = fixture();
        source[56..60].copy_from_slice(&4_i32.to_le_bytes());
        assert!(matches!(
            parse(&source, &layout),
            Err(GameDataError::InvalidDescriptor {
                reason: "string reference must occupy eight bytes",
                ..
            })
        ));

        let (mut source, layout) = fixture();
        source[92..96].copy_from_slice(&28_i32.to_le_bytes());
        assert!(matches!(
            parse(&source, &layout),
            Err(GameDataError::InvalidDescriptor {
                reason: "fields overlap",
                ..
            })
        ));
    }

    #[test]
    fn layout_regions_count_and_type_mapping_are_validated() {
        let (source, layout) = fixture();
        let mut invalid = layout.clone();
        invalid.row_range.start -= 1;
        assert_eq!(
            parse(&source, &invalid),
            Err(GameDataError::InvalidLayout("regions overlap"))
        );

        let mut invalid = layout.clone();
        invalid.row_count = 1;
        assert_eq!(
            parse(&source, &invalid),
            Err(GameDataError::InvalidLayout(
                "record count does not match the row region"
            ))
        );

        let mut invalid = layout.clone();
        invalid.string_types.push("u8".to_owned());
        assert_eq!(
            parse(&source, &invalid),
            Err(GameDataError::InvalidLayout(
                "string type mapping is ambiguous"
            ))
        );

        let mut invalid = layout;
        invalid.row_count = usize::MAX;
        assert_eq!(
            parse(&source, &invalid),
            Err(GameDataError::LimitExceeded("decoded cell count"))
        );
    }

    #[test]
    fn oversized_strings_fail_before_unbounded_scanning_or_allocation() {
        let (mut source, mut layout) = fixture();
        let pointer = u64::try_from(source.len() - 32).expect("fixture pointer");
        source.resize(source.len() + MAX_STRING_BYTES + 1, b'x');
        source.push(0);
        layout.string_range.end = source.len();
        write_pointer(&mut source, 168, pointer);
        assert_eq!(
            parse(&source, &layout),
            Err(GameDataError::LimitExceeded("string size"))
        );
    }
}
