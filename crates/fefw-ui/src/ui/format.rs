//! Locale-independent number formatting shared by numeric surfaces.

/// Formats an integer with digit grouping (`9,999,999`), so range hints and preset labels
/// stay readable without the surrounding copy spelling the digits out.
pub fn format_integer(value: i64) -> String {
    let negative = value < 0;
    let digits = value.unsigned_abs().to_string();
    let mut grouped = String::with_capacity(digits.len() + digits.len() / 3);
    for (index, character) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            grouped.push(',');
        }
        grouped.push(character);
    }
    if negative {
        format!("-{grouped}")
    } else {
        grouped
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn format_integer_groups_digits() {
        assert_eq!(format_integer(0), "0");
        assert_eq!(format_integer(99), "99");
        assert_eq!(format_integer(999), "999");
        assert_eq!(format_integer(1_000), "1,000");
        assert_eq!(format_integer(9_999_999), "9,999,999");
        assert_eq!(format_integer(-1_234), "-1,234");
    }
}
