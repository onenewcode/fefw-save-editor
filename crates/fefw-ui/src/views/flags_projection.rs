//! Pure flag projection: exact occurrence identity, semantic gates, and stable ordering.

use std::cmp::Ordering;

/// Exact physical identity of a flag occurrence.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct FlagOccurrenceKey {
    pub hash: u32,
    pub map_index: u32,
    pub entry_index: u32,
    pub occurrence: u32,
}

/// A typed, revision-bound flag write capability supplied by the active document scope.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DirectionCapability {
    Verified { revision: u64 },
    Unavailable,
}

/// Independent capabilities for set-on, set-off, and deletion.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FlagWriteCapabilities {
    pub observed_revision: u64,
    pub set_true: DirectionCapability,
    pub set_false: DirectionCapability,
    pub delete: DirectionCapability,
}

impl FlagWriteCapabilities {
    /// Read-only document scope: no write direction is admitted.
    pub const READ_ONLY: Self = Self {
        observed_revision: 0,
        set_true: DirectionCapability::Unavailable,
        set_false: DirectionCapability::Unavailable,
        delete: DirectionCapability::Unavailable,
    };

    /// Editable scope: narrow 0..=1 flags can toggle between off (0) and on (1).
    #[must_use]
    pub const fn for_narrow_booleans(observed_revision: u64) -> Self {
        Self {
            observed_revision,
            set_true: DirectionCapability::Verified {
                revision: observed_revision,
            },
            set_false: DirectionCapability::Verified {
                revision: observed_revision,
            },
            delete: DirectionCapability::Unavailable,
        }
    }

    /// Offers set-on for one observed revision while keeping set-off and deletion disabled.
    #[must_use]
    pub const fn set_true_only(observed_revision: u64) -> Self {
        Self {
            observed_revision,
            set_true: DirectionCapability::Verified {
                revision: observed_revision,
            },
            set_false: DirectionCapability::Unavailable,
            delete: DirectionCapability::Unavailable,
        }
    }
}

/// Semantics presented for one flag occurrence.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FlagSemantics {
    VerifiedBoolean { on: bool },
    Numeric,
    Unknown { raw: i32 },
}

impl FlagSemantics {
    /// Returns whether a boolean surface is justified.
    #[must_use]
    pub const fn is_verified_boolean(self) -> bool {
        matches!(self, Self::VerifiedBoolean { .. })
    }
}

/// Writes are modelled separately so "set false" cannot be mistaken for deletion.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FlagWriteGates {
    pub set_true: bool,
    pub set_false: bool,
    pub delete: bool,
}

impl FlagWriteGates {
    /// No write direction is available.
    pub const NONE: Self = Self {
        set_true: false,
        set_false: false,
        delete: false,
    };
}

/// One projected flag occurrence.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FlagProjection {
    pub key: FlagOccurrenceKey,
    pub value: i32,
    pub is_wide: bool,
    pub semantics: FlagSemantics,
    pub gates: FlagWriteGates,
}

impl FlagProjection {
    /// Returns the exact hexadecimal identity.
    #[must_use]
    pub fn hex(self) -> String {
        format!("0x{:08X}", self.key.hash)
    }

    /// Returns the map/occurrence disambiguator.
    #[must_use]
    pub fn location(self) -> String {
        format!(
            "map {} #{}, occurrence {}",
            self.key.map_index, self.key.entry_index, self.key.occurrence
        )
    }
}

/// Projects a flag without inferring semantics from width or a zero/one value.
#[must_use]
pub fn project_flag(
    key: FlagOccurrenceKey,
    is_wide: bool,
    value: i32,
    capabilities: FlagWriteCapabilities,
) -> FlagProjection {
    let set_true = capability_is_current(capabilities.set_true, capabilities.observed_revision);
    let set_false = capability_is_current(capabilities.set_false, capabilities.observed_revision);
    let delete = capability_is_current(capabilities.delete, capabilities.observed_revision);
    let semantics = if is_wide || !(0..=1).contains(&value) {
        FlagSemantics::Numeric
    } else if set_true || set_false {
        FlagSemantics::VerifiedBoolean { on: value == 1 }
    } else {
        FlagSemantics::Unknown { raw: value }
    };
    let gates = match semantics {
        FlagSemantics::VerifiedBoolean { on } => FlagWriteGates {
            set_true: !on && set_true,
            set_false: on && set_false,
            delete,
        },
        FlagSemantics::Numeric | FlagSemantics::Unknown { .. } => FlagWriteGates::NONE,
    };
    FlagProjection {
        key,
        value,
        is_wide,
        semantics,
        gates,
    }
}

fn capability_is_current(capability: DirectionCapability, observed_revision: u64) -> bool {
    matches!(
        capability,
        DirectionCapability::Verified { revision } if revision == observed_revision
    )
}

/// Flag table ordering.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FlagSort {
    Hash,
    Value,
}

/// Stable tie-break by hash, then map, entry, and occurrence.
#[must_use]
pub fn compare_flags(left: &FlagProjection, right: &FlagProjection, order: FlagSort) -> Ordering {
    let identity = left
        .key
        .hash
        .cmp(&right.key.hash)
        .then_with(|| left.key.map_index.cmp(&right.key.map_index))
        .then_with(|| left.key.entry_index.cmp(&right.key.entry_index))
        .then_with(|| left.key.occurrence.cmp(&right.key.occurrence));
    match order {
        FlagSort::Hash => identity,
        FlagSort::Value => (left.value == 0)
            .cmp(&(right.value == 0))
            .then_with(|| right.value.cmp(&left.value))
            .then(identity),
    }
}

/// Searches the localized name, raw catalog identity, and hexadecimal hash.
#[must_use]
pub fn matches_query(query: &str, name: &str, raw_identity: &str, hash: u32) -> bool {
    let query = query.trim().to_lowercase();
    if query.is_empty() {
        return true;
    }
    let hex = format!("{hash:08X}").to_lowercase();
    let prefixed = format!("0x{hex}");
    name.to_lowercase().contains(&query)
        || raw_identity.to_lowercase().contains(&query)
        || hex.contains(query.trim_start_matches("0x"))
        || prefixed.contains(&query)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(hash: u32, map_index: u32, entry_index: u32, occurrence: u32) -> FlagOccurrenceKey {
        FlagOccurrenceKey {
            hash,
            map_index,
            entry_index,
            occurrence,
        }
    }

    #[test]
    fn zero_or_one_is_not_editable_when_read_only() {
        let flag = project_flag(
            key(0xABCD, 0, 0, 0),
            false,
            1,
            FlagWriteCapabilities::READ_ONLY,
        );
        assert_eq!(flag.semantics, FlagSemantics::Unknown { raw: 1 });
        assert_eq!(flag.gates, FlagWriteGates::NONE);
    }

    #[test]
    fn numeric_values_are_exact_and_never_toggle_shaped() {
        let negative = project_flag(
            key(1, 0, 0, 0),
            false,
            -2,
            FlagWriteCapabilities::for_narrow_booleans(1),
        );
        let wide = project_flag(
            key(2, 0, 1, 0),
            true,
            255,
            FlagWriteCapabilities::for_narrow_booleans(1),
        );
        assert_eq!(negative.semantics, FlagSemantics::Numeric);
        assert_eq!(negative.value, -2);
        assert_eq!(wide.semantics, FlagSemantics::Numeric);
        assert_eq!(wide.value, 255);
        assert_eq!(negative.gates, FlagWriteGates::NONE);
        assert_eq!(wide.gates, FlagWriteGates::NONE);
    }

    #[test]
    fn duplicate_hashes_sort_by_map_and_entry() {
        let a = project_flag(
            key(7, 0, 1, 0),
            false,
            0,
            FlagWriteCapabilities::for_narrow_booleans(1),
        );
        let b = project_flag(
            key(7, 0, 2, 0),
            false,
            0,
            FlagWriteCapabilities::for_narrow_booleans(1),
        );
        let c = project_flag(
            key(7, 1, 0, 0),
            false,
            1,
            FlagWriteCapabilities::for_narrow_booleans(1),
        );
        let mut flags = [c, b, a];
        flags.sort_by(|left, right| compare_flags(left, right, FlagSort::Hash));
        assert_eq!(
            flags.map(|flag| (flag.key.map_index, flag.key.entry_index)),
            [(0, 1), (0, 2), (1, 0)]
        );
    }

    #[test]
    fn unknown_hash_remains_searchable_by_hex_and_raw_identity() {
        assert!(matches_query("abcd", "Flag 0x0000ABCD", "", 0xABCD));
        assert!(matches_query(
            "mystery",
            "Flag 0x0000ABCD",
            "mystery_flag",
            0xABCD
        ));
        assert!(!matches_query(
            "other",
            "Flag 0x0000ABCD",
            "mystery_flag",
            0xABCD
        ));
    }
}
