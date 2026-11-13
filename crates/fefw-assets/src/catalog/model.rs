//! Game Entity View Models & Display Metadata.

use crate::catalog::common::{FlagCategory, ItemKind};
use rkyv::{Archive, Deserialize, Serialize};
use serde::{Deserialize as SerdeDeserialize, Serialize as SerdeSerialize};
use std::collections::HashMap;

/// Metadata entry for a character / person ID.
#[derive(
    Archive, Serialize, Deserialize, Debug, Clone, PartialEq, Eq, SerdeSerialize, SerdeDeserialize,
)]
#[rkyv(compare(PartialEq))]
pub struct UnitDisplayInfo {
    pub hash: u32,
    pub pid: String,
    pub name: String,
    pub kind: String, // "char", "enemy", "npc"
}

/// Borrowed unit metadata from a validated rkyv archive.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UnitDisplayRef<'a> {
    pub hash: u32,
    pub pid: &'a str,
    pub name: &'a str,
    pub kind: &'a str,
}

/// Metadata entry for an item / weapon / accessory / consumable.
#[derive(
    Archive, Serialize, Deserialize, Debug, Clone, PartialEq, Eq, SerdeSerialize, SerdeDeserialize,
)]
#[rkyv(compare(PartialEq))]
pub struct ItemDisplayInfo {
    pub hash: u32,
    pub name: String,
    pub kind: String, // "Sword", "Lance", "Axe", "Bow", "Tome", "Staff", "Fist", "Shield", "Accessory", "Consumable", "Item"
}

impl ItemDisplayInfo {
    /// Parse strongly-typed [`ItemKind`] from the stored kind string.
    #[must_use]
    pub fn item_kind(&self) -> ItemKind {
        self.kind.parse().unwrap_or(ItemKind::Other)
    }
}

/// Borrowed item metadata from a validated rkyv archive.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ItemDisplayRef<'a> {
    pub hash: u32,
    pub name: &'a str,
    pub kind: &'a str,
}

impl<'a> ItemDisplayRef<'a> {
    /// Parse strongly-typed [`ItemKind`] from the borrowed kind string slice.
    #[must_use]
    pub fn item_kind(&self) -> ItemKind {
        self.kind.parse().unwrap_or(ItemKind::Other)
    }
}

/// Metadata entry for a character class / job.
#[derive(
    Archive, Serialize, Deserialize, Debug, Clone, PartialEq, Eq, SerdeSerialize, SerdeDeserialize,
)]
#[rkyv(compare(PartialEq))]
pub struct JobDisplayInfo {
    pub hash: u32,
    pub jid: String,
    pub name: String,
    pub kind: String, // "basic", "advanced", "special"
}

/// Borrowed job metadata from a validated rkyv archive.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct JobDisplayRef<'a> {
    pub hash: u32,
    pub jid: &'a str,
    pub name: &'a str,
    pub kind: &'a str,
}

/// Metadata entry for a skill / combat art.
#[derive(
    Archive, Serialize, Deserialize, Debug, Clone, PartialEq, Eq, SerdeSerialize, SerdeDeserialize,
)]
#[rkyv(compare(PartialEq))]
pub struct SkillDisplayInfo {
    pub hash: u32,
    pub sid: String,
    pub name: String,
}

/// Borrowed skill metadata from a validated rkyv archive.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SkillDisplayRef<'a> {
    pub hash: u32,
    pub sid: &'a str,
    pub name: &'a str,
}

/// Metadata entry for a named save flag.
#[derive(
    Archive, Serialize, Deserialize, Debug, Clone, PartialEq, Eq, SerdeSerialize, SerdeDeserialize,
)]
#[rkyv(compare(PartialEq))]
pub struct FlagDisplayInfo {
    pub hash: u32,
    pub name: String,
    pub label: String,
    pub category: String, // "met", "recruited", "support", "achievement", "feature", "class", "general"
}

impl FlagDisplayInfo {
    /// Parse strongly-typed [`FlagCategory`] from the stored category string.
    #[must_use]
    pub fn flag_category(&self) -> FlagCategory {
        self.category.parse().unwrap_or(FlagCategory::General)
    }
}

/// Borrowed flag metadata from a validated rkyv archive.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FlagDisplayRef<'a> {
    pub hash: u32,
    pub name: &'a str,
    pub label: &'a str,
    pub category: &'a str,
}

impl<'a> FlagDisplayRef<'a> {
    /// Parse strongly-typed [`FlagCategory`] from the borrowed category string slice.
    #[must_use]
    pub fn flag_category(&self) -> FlagCategory {
        self.category.parse().unwrap_or(FlagCategory::General)
    }
}

/// Support relationship pair entry (from common/supports.yml).
#[derive(Debug, Clone, PartialEq, Eq, SerdeSerialize, SerdeDeserialize)]
pub struct SupportPairInfo {
    pub a: String,
    pub b: String,
    pub max: String,
    pub flags: HashMap<String, u32>,
}

/// Support relationship pair entry for common binary archive.
#[derive(
    Archive, Serialize, Deserialize, Debug, Clone, PartialEq, Eq, SerdeSerialize, SerdeDeserialize,
)]
#[rkyv(compare(PartialEq))]
pub struct SupportPairArchiveEntry {
    pub a: String,
    pub b: String,
    pub max: String,
    pub flags: Vec<(String, u32)>,
}

/// Zero-copy common game topology archive (supports & support points).
#[derive(Archive, Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
pub struct CommonCatalogArchive {
    pub support_pairs: Vec<SupportPairArchiveEntry>,
    /// Sorted by hash ascending for instant binary search: (pair_hash, char_a, char_b)
    pub support_point_characters: Vec<(u32, String, String)>,
}

impl CommonCatalogArchive {
    /// Sort entries to guarantee binary search invariants.
    pub fn sort_indices(&mut self) {
        self.support_point_characters.sort_by_key(|entry| entry.0);
    }
}

/// Full single-language binary archive for zero-copy runtime loading.
#[derive(Archive, Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
pub struct LanguageCatalogArchive {
    pub lang: String,
    /// Sorted by hash ascending for binary search
    pub units: Vec<UnitDisplayInfo>,
    /// Sorted by hash ascending for binary search
    pub jobs: Vec<JobDisplayInfo>,
    /// Sorted by hash ascending for binary search
    pub items: Vec<ItemDisplayInfo>,
    /// Sorted by hash ascending for binary search
    pub skills: Vec<SkillDisplayInfo>,
    /// Sorted by hash ascending for binary search
    pub flags: Vec<FlagDisplayInfo>,
    /// Sorted by canonical id ascending for binary search
    pub support_chars: Vec<(String, String)>,
}

impl LanguageCatalogArchive {
    /// Sort all slices by their lookup keys to guarantee binary search invariants.
    pub fn sort_indices(&mut self) {
        self.units.sort_by_key(|u| u.hash);
        self.jobs.sort_by_key(|j| j.hash);
        self.items.sort_by_key(|i| i.hash);
        self.skills.sort_by_key(|s| s.hash);
        self.flags.sort_by_key(|f| f.hash);
        self.support_chars.sort_by(|a, b| a.0.cmp(&b.0));
    }
}
