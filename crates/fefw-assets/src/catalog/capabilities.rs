//! Language-free catalog capabilities and fingerprints.
//!
//! The existing `catalog.rkyv` schema carries display metadata only. It has no verified
//! stack/home table, item-class rules, or skill semantic-kind table. This module therefore
//! exposes every catalog item as searchable/displayable while keeping stackability and
//! write access either unknown or read-only. No localized name and no [`ItemKind`] is
//! allowed to become stackability evidence.

use std::collections::{BTreeMap, HashMap};
use std::fmt;

use super::common::{CatalogRuleEvidence, ItemKind};
use super::model::{ArchivedLanguageCatalogArchive, LanguageCatalogArchive};

/// Version of the capability semantics and canonical fingerprint encoding.
pub const CATALOG_CAPABILITY_SCHEMA_VERSION: u32 = 1;

/// Drift identity for the language-free inputs this capability model understands.
///
/// The value is an opaque FNV-1a 64 fingerprint over canonical bytes. It is not a
/// cryptographic digest and never proves that a rule is correct.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct AssetsCatalogFingerprint(u64);

impl AssetsCatalogFingerprint {
    pub const UNKNOWN: Self = Self(0);

    #[must_use]
    pub const fn from_u64(value: u64) -> Self {
        Self(value)
    }

    #[must_use]
    pub const fn as_u64(self) -> u64 {
        self.0
    }

    #[must_use]
    pub const fn is_known(self) -> bool {
        self.0 != 0
    }

    #[must_use]
    pub fn of_canonical_bytes(bytes: &[u8]) -> Self {
        Self(fnv1a_64(bytes).max(1))
    }
}

impl fmt::Display for AssetsCatalogFingerprint {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:016x}", self.0)
    }
}

/// Invalid catalog identity or ordering observed while building a capability snapshot.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum CatalogCapabilityError {
    #[error("catalog item 0x{hash:08X} appears more than once")]
    DuplicateItem { hash: u32 },
    #[error("catalog skill 0x{hash:08X} appears more than once")]
    DuplicateSkill { hash: u32 },
    #[error("catalog {table} identity 0x{previous:08X} is followed by 0x{current:08X}")]
    Unsorted {
        table: &'static str,
        previous: u32,
        current: u32,
    },
}

/// Read/write access for a catalog target.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum CatalogWriteAccess {
    /// The rule set cannot establish whether a write is safe.
    #[default]
    Unknown,
    /// The target is known but writes are not admitted for this rule revision.
    ReadOnly,
    /// The target and rule evidence passed every admission gate.
    Writable,
}

impl CatalogWriteAccess {
    #[must_use]
    pub const fn allows_write(self) -> bool {
        matches!(self, Self::Writable)
    }
}

/// Non-localized reason attached to an item capability.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum CatalogCapabilityReason {
    RuleMetadataUnavailable,
    UnknownItem,
    UnverifiedEvidence { level: CatalogRuleEvidence },
    DuplicateIdentity,
    UnsortedIdentity,
    InvalidArchive,
}

/// A catalog item's verified storage classification.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CatalogStackability {
    Regular,
    Stack {
        home_ordinal: u16,
        home_slot: u16,
        capacity: u16,
    },
    Unknown(CatalogCapabilityReason),
}

impl CatalogStackability {
    #[must_use]
    pub const fn is_stack(&self) -> bool {
        matches!(self, Self::Stack { .. })
    }

    #[must_use]
    pub const fn is_unknown(&self) -> bool {
        matches!(self, Self::Unknown(_))
    }
}

/// Capability for one item identity.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CatalogItemCapability {
    pub item_hash: u32,
    pub kind: ItemKind,
    pub stackability: CatalogStackability,
    pub write_access: CatalogWriteAccess,
    pub evidence: CatalogRuleEvidence,
    pub reason: CatalogCapabilityReason,
}

impl CatalogItemCapability {
    /// Capability for display metadata that carries no verified rule table.
    #[must_use]
    pub fn display_only(item_hash: u32, kind: ItemKind) -> Self {
        Self {
            item_hash,
            kind,
            stackability: CatalogStackability::Unknown(
                CatalogCapabilityReason::RuleMetadataUnavailable,
            ),
            write_access: CatalogWriteAccess::Unknown,
            evidence: CatalogRuleEvidence::Unknown,
            reason: CatalogCapabilityReason::RuleMetadataUnavailable,
        }
    }

    #[must_use]
    pub const fn allows_write(&self) -> bool {
        self.write_access.allows_write()
    }
}

/// Immutable capability snapshot computed from one loaded catalog archive.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CatalogCapabilitySnapshot {
    fingerprint: AssetsCatalogFingerprint,
    evidence: CatalogRuleEvidence,
    has_complete_stack_rules: bool,
    items: HashMap<u32, CatalogItemCapability>,
}

impl Default for CatalogCapabilitySnapshot {
    fn default() -> Self {
        Self::empty()
    }
}

impl CatalogCapabilitySnapshot {
    #[must_use]
    pub fn empty() -> Self {
        Self {
            fingerprint: AssetsCatalogFingerprint::UNKNOWN,
            evidence: CatalogRuleEvidence::Unknown,
            has_complete_stack_rules: false,
            items: HashMap::new(),
        }
    }

    pub fn try_from_language_archive(
        archive: &LanguageCatalogArchive,
    ) -> Result<Self, CatalogCapabilityError> {
        Self::from_catalog_entries(
            archive
                .items
                .iter()
                .map(|item| (item.hash, item.item_kind())),
            archive.skills.iter().map(|skill| skill.hash),
        )
    }

    pub fn try_from_archived(
        archive: &ArchivedLanguageCatalogArchive,
    ) -> Result<Self, CatalogCapabilityError> {
        Self::from_catalog_entries(
            archive.items.iter().map(|item| {
                (
                    item.hash.to_native(),
                    item.kind.as_str().parse().unwrap_or(ItemKind::Other),
                )
            }),
            archive.skills.iter().map(|skill| skill.hash.to_native()),
        )
    }

    /// Build a snapshot from stable catalog identities.
    ///
    /// Inputs must already be sorted and unique. Duplicate or out-of-order
    /// identities are rejected instead of being overwritten or deduplicated.
    pub fn from_catalog_entries(
        items: impl IntoIterator<Item = (u32, ItemKind)>,
        skills: impl IntoIterator<Item = u32>,
    ) -> Result<Self, CatalogCapabilityError> {
        let mut by_hash = BTreeMap::new();
        for (hash, kind) in items {
            if let Some((&previous, _)) = by_hash.last_key_value()
                && previous >= hash
            {
                return Err(if previous == hash {
                    CatalogCapabilityError::DuplicateItem { hash }
                } else {
                    CatalogCapabilityError::Unsorted {
                        table: "item",
                        previous,
                        current: hash,
                    }
                });
            }
            by_hash.insert(hash, kind);
        }
        let mut previous_skill = None;
        let mut skill_hashes = Vec::new();
        for hash in skills {
            if let Some(previous) = previous_skill
                && previous >= hash
            {
                return Err(if previous == hash {
                    CatalogCapabilityError::DuplicateSkill { hash }
                } else {
                    CatalogCapabilityError::Unsorted {
                        table: "skill",
                        previous,
                        current: hash,
                    }
                });
            }
            previous_skill = Some(hash);
            skill_hashes.push(hash);
        }
        let skills = skill_hashes;

        let mut canonical = Vec::new();
        canonical.extend_from_slice(b"fefw.catalog-capabilities\0");
        canonical.extend_from_slice(&CATALOG_CAPABILITY_SCHEMA_VERSION.to_le_bytes());

        let item_count = u32::try_from(by_hash.len()).unwrap_or(u32::MAX);
        canonical.extend_from_slice(&item_count.to_le_bytes());
        for (hash, kind) in &by_hash {
            canonical.extend_from_slice(&hash.to_le_bytes());
            canonical.push(kind.raw_type());
        }

        let skill_count = u32::try_from(skills.len()).unwrap_or(u32::MAX);
        canonical.extend_from_slice(&skill_count.to_le_bytes());
        for hash in skills {
            canonical.extend_from_slice(&hash.to_le_bytes());
        }

        // These switches are part of the fingerprint so a future archive can rotate it
        // when it adds verified rules without changing the current binary layout.
        canonical.push(0); // complete stack/home table
        canonical.push(CatalogRuleEvidence::Unknown as u8);

        let fingerprint = AssetsCatalogFingerprint::of_canonical_bytes(&canonical);
        let items = by_hash
            .into_iter()
            .map(|(hash, kind)| (hash, CatalogItemCapability::display_only(hash, kind)))
            .collect();

        Ok(Self {
            fingerprint,
            evidence: CatalogRuleEvidence::Unknown,
            has_complete_stack_rules: false,
            items,
        })
    }

    /// Construct from a resolver-validated archive.
    ///
    /// Kept crate-internal so unchecked duplicate identities cannot be hidden
    /// behind a public constructor.
    pub(crate) fn from_validated_archived(
        archive: &ArchivedLanguageCatalogArchive,
    ) -> Result<Self, CatalogCapabilityError> {
        Self::try_from_archived(archive)
    }

    #[must_use]
    pub const fn fingerprint(&self) -> AssetsCatalogFingerprint {
        self.fingerprint
    }

    #[must_use]
    pub const fn evidence(&self) -> CatalogRuleEvidence {
        self.evidence
    }

    #[must_use]
    pub const fn has_complete_stack_rules(&self) -> bool {
        self.has_complete_stack_rules
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.items.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    #[must_use]
    pub fn item(&self, item_hash: u32) -> Option<&CatalogItemCapability> {
        self.items.get(&item_hash)
    }

    #[must_use]
    pub fn stackability(&self, item_hash: u32) -> CatalogStackability {
        self.item(item_hash).map_or_else(
            || CatalogStackability::Unknown(CatalogCapabilityReason::UnknownItem),
            |item| item.stackability.clone(),
        )
    }
}

fn fnv1a_64(bytes: &[u8]) -> u64 {
    const BASIS: u64 = 0xCBF2_9CE4_8422_2325;
    const PRIME: u64 = 0x0000_0100_0000_01B3;

    let mut hash = BASIS;
    for byte in bytes {
        hash = (hash ^ u64::from(*byte)).wrapping_mul(PRIME);
    }
    hash
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::{ItemDisplayInfo, LanguageCatalogArchive};

    fn archive(lang: &str, item_name: &str) -> LanguageCatalogArchive {
        LanguageCatalogArchive {
            lang: lang.to_string(),
            units: Vec::new(),
            jobs: Vec::new(),
            items: vec![ItemDisplayInfo {
                hash: 0x1000_0001,
                name: item_name.to_string(),
                kind: "Consumable".to_string(),
            }],
            skills: Vec::new(),
            flags: Vec::new(),
            support_chars: Vec::new(),
        }
    }

    #[test]
    fn fingerprint_is_language_and_name_independent() {
        let en = CatalogCapabilitySnapshot::try_from_language_archive(&archive("en", "Potion"))
            .expect("valid English snapshot");
        let ja = CatalogCapabilitySnapshot::try_from_language_archive(&archive("ja", "傷薬"))
            .expect("valid Japanese snapshot");

        assert_eq!(en.fingerprint(), ja.fingerprint());
        assert!(en.fingerprint().is_known());
    }

    #[test]
    fn fingerprint_changes_with_item_identity_or_kind() {
        let base = CatalogCapabilitySnapshot::try_from_language_archive(&archive("en", "Potion"))
            .expect("valid base snapshot");
        let mut changed_kind = archive("en", "Potion");
        changed_kind.items[0].kind = "Sword".to_string();
        let changed_kind = CatalogCapabilitySnapshot::try_from_language_archive(&changed_kind)
            .expect("valid changed snapshot");

        assert_ne!(base.fingerprint(), changed_kind.fingerprint());
    }

    #[test]
    fn existing_items_are_searchable_but_not_stackable_by_kind_or_name() {
        let snapshot =
            CatalogCapabilitySnapshot::try_from_language_archive(&archive("en", "Potion"))
                .expect("valid snapshot");
        let item = snapshot
            .item(0x1000_0001)
            .expect("known catalog item stays available");

        assert_eq!(item.kind, ItemKind::Consumable);
        assert!(matches!(
            item.stackability,
            CatalogStackability::Unknown(CatalogCapabilityReason::RuleMetadataUnavailable)
        ));
        assert_eq!(item.write_access, CatalogWriteAccess::Unknown);
        assert!(!item.allows_write());
    }

    #[test]
    fn unowned_or_unknown_items_do_not_default_to_stack() {
        let snapshot =
            CatalogCapabilitySnapshot::try_from_language_archive(&archive("en", "Potion"))
                .expect("valid snapshot");

        assert!(matches!(
            snapshot.stackability(0xDEAD_BEEF),
            CatalogStackability::Unknown(CatalogCapabilityReason::UnknownItem)
        ));
    }

    #[test]
    fn duplicate_item_identity_returns_typed_error() {
        let error = CatalogCapabilitySnapshot::from_catalog_entries(
            [
                (0x1000_0001, ItemKind::Consumable),
                (0x1000_0001, ItemKind::Consumable),
            ],
            [],
        )
        .expect_err("duplicate item identities must not be overwritten");

        assert_eq!(
            error,
            CatalogCapabilityError::DuplicateItem { hash: 0x1000_0001 }
        );
    }

    #[test]
    fn duplicate_skill_identity_returns_typed_error() {
        let error = CatalogCapabilitySnapshot::from_catalog_entries([], [0x2000_0001, 0x2000_0001])
            .expect_err("duplicate skill identities must not be deduplicated");

        assert_eq!(
            error,
            CatalogCapabilityError::DuplicateSkill { hash: 0x2000_0001 }
        );
    }

    #[test]
    fn unsorted_identity_returns_typed_error() {
        let error = CatalogCapabilitySnapshot::from_catalog_entries(
            [
                (0x1000_0002, ItemKind::Consumable),
                (0x1000_0001, ItemKind::Consumable),
            ],
            [],
        )
        .expect_err("catalog identities must remain sorted");

        assert_eq!(
            error,
            CatalogCapabilityError::Unsorted {
                table: "item",
                previous: 0x1000_0002,
                current: 0x1000_0001,
            }
        );
    }
}
