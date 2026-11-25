//! Language-independent projections for treasury values and campaign rules.

use crate::application::workspace::identity::FileId;

/// A campaign rule value classified against the known values for its field.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RuleValue {
    /// A value the current application understands.
    Known(u8),
    /// The stored value is outside the known set and must not be normalized in the UI.
    Unknown(u8),
}

impl RuleValue {
    /// Returns the stored value, whether known or unknown.
    #[must_use]
    pub const fn raw(self) -> u8 {
        match self {
            Self::Known(value) | Self::Unknown(value) => value,
        }
    }

    /// Returns whether the value belongs to the known set.
    #[must_use]
    pub const fn is_known(self) -> bool {
        matches!(self, Self::Known(_))
    }
}

/// The three treasury resources in one document.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EconomyValues {
    pub gold: u32,
    pub renown: u32,
    pub karma_shards: u32,
}

/// Campaign rules with unknown raw values preserved.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CampaignRules {
    pub difficulty: RuleValue,
    pub mode: RuleValue,
    pub playthrough: RuleValue,
}

/// A parsed section or an explicit absence reason.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Section<T> {
    Present(T),
    Missing,
}

impl<T> Section<T> {
    /// Returns the present value, if any.
    #[must_use]
    pub fn value(self) -> Option<T> {
        match self {
            Self::Present(value) => Some(value),
            Self::Missing => None,
        }
    }

    /// Returns whether the section was read successfully.
    #[must_use]
    pub fn is_present(self) -> bool {
        matches!(self, Self::Present(_))
    }
}

/// Economy and campaign-rule sections projected from one document.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EconomyProjection {
    pub treasury: Section<EconomyValues>,
    pub rules: Section<CampaignRules>,
}

impl EconomyProjection {
    /// Projects optional sections without substituting zeroes or defaults.
    #[must_use]
    pub const fn new(treasury: Option<EconomyValues>, rules: Option<CampaignRules>) -> Self {
        Self {
            treasury: match treasury {
                Some(values) => Section::Present(values),
                None => Section::Missing,
            },
            rules: match rules {
                Some(values) => Section::Present(values),
                None => Section::Missing,
            },
        }
    }
}

/// Classifies a stored campaign value against the values this build understands.
#[must_use]
pub const fn classify_rule(value: u8, known: &[u8]) -> RuleValue {
    let mut index = 0;
    while index < known.len() {
        if known[index] == value {
            return RuleValue::Known(value);
        }
        index += 1;
    }
    RuleValue::Unknown(value)
}

/// Classifies a stored integer against an inclusive known range.
#[must_use]
pub const fn classify_inclusive(value: u8, minimum: u8, maximum: u8) -> RuleValue {
    if value >= minimum && value <= maximum {
        RuleValue::Known(value)
    } else {
        RuleValue::Unknown(value)
    }
}

/// Builds the file-scoped draft key used by treasury and playthrough inputs.
#[must_use]
pub fn draft_key(file_id: FileId, field: &str) -> String {
    format!("economy:{}:{field}", file_id.0)
}

/// Known difficulty values.
pub const KNOWN_DIFFICULTIES: [u8; 3] = [0, 1, 2];
/// Known mode values.
pub const KNOWN_MODES: [u8; 2] = [0, 1];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unknown_rule_values_keep_their_raw_value() {
        assert_eq!(classify_rule(2, &KNOWN_DIFFICULTIES), RuleValue::Known(2));
        assert_eq!(classify_rule(9, &KNOWN_DIFFICULTIES), RuleValue::Unknown(9));
    }

    #[test]
    fn missing_sections_are_not_zero_values() {
        let projection = EconomyProjection::new(None, None);
        assert_eq!(projection.treasury, Section::Missing);
        assert_eq!(projection.rules, Section::Missing);
        assert!(projection.treasury.value().is_none());
    }
}
