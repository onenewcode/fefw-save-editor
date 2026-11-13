//! Visual Diff Engine for pre-save inspection and change audit.
//!
//! Compares two SaveFile states (or snapshot vs modified state)
//! to produce structured human-readable diff entries displayed in the Diff Drawer.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::domain::{SaveFile, UnitAggregate};
use crate::error::Result;

/// A single granular change entry in the Diff Drawer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiffEntry {
    pub category: String,    // "Unit", "Convoy", "Economy", "Support", "Flag"
    pub entity_name: String, // e.g., "Byleth", "Storage Row 5", "Gold", "Flag 0x1234"
    pub field: String,       // e.g., "Strength", "Item ID", "Points"
    pub before: String,
    pub after: String,
}

/// Collection of all changes between two save states.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SaveDiff {
    pub entries: Vec<DiffEntry>,
}

impl SaveDiff {
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Append a single diff entry.
    pub fn push(
        &mut self,
        category: &str,
        entity_name: &str,
        field: &str,
        before: impl std::fmt::Display,
        after: impl std::fmt::Display,
    ) {
        self.entries.push(DiffEntry {
            category: category.to_string(),
            entity_name: entity_name.to_string(),
            field: field.to_string(),
            before: before.to_string(),
            after: after.to_string(),
        });
    }

    /// Conditionally append a diff entry if before and after values differ.
    pub fn push_if_diff<T: PartialEq + std::fmt::Display>(
        &mut self,
        category: &str,
        entity_name: &str,
        field: &str,
        before: T,
        after: T,
    ) {
        if before != after {
            self.push(category, entity_name, field, before, after);
        }
    }

    /// Compare economy, settings, units, convoy, and flags.
    ///
    /// Support matrices require a catalog-provided hash set and are intentionally
    /// not included in this diff.
    pub fn compute(old_save: &SaveFile, new_save: &SaveFile) -> Result<Self> {
        let mut diff = Self::default();

        // 1. Compare Economy
        let old_eco = old_save.economy()?;
        let new_eco = new_save.economy()?;
        if let (Some(o), Some(n)) = (old_eco, new_eco) {
            diff.push_if_diff("Economy", "Player", "Gold", o.gold, n.gold);
            diff.push_if_diff("Economy", "Player", "Renown EXP", o.renown, n.renown);
            diff.push_if_diff(
                "Economy",
                "Player",
                "Karma Shards",
                o.karma_shards,
                n.karma_shards,
            );
        }

        // 2. Compare Settings
        let old_st = old_save.settings();
        let new_st = new_save.settings();
        if let (Some(o), Some(n)) = (old_st, new_st) {
            diff.push_if_diff(
                "Settings",
                "Game",
                "Difficulty",
                o.difficulty_name(),
                n.difficulty_name(),
            );
            diff.push_if_diff("Settings", "Game", "Mode", o.mode_name(), n.mode_name());
            diff.push_if_diff(
                "Settings",
                "Game",
                "Playthrough",
                o.playthrough,
                n.playthrough,
            );
        }

        diff.compare_units(old_save, new_save)?;
        diff.compare_convoy(old_save, new_save)?;
        diff.compare_flags(old_save, new_save);

        Ok(diff)
    }

    fn compare_units(&mut self, old_save: &SaveFile, new_save: &SaveFile) -> Result<()> {
        let old_units = old_save.units()?;
        let new_units = new_save.units()?;
        let old_by_pid: BTreeMap<u32, &UnitAggregate> =
            old_units.iter().map(|u| (u.person_id, u)).collect();
        let new_by_pid: BTreeMap<u32, &UnitAggregate> =
            new_units.iter().map(|u| (u.person_id, u)).collect();

        for (pid, old) in &old_by_pid {
            let Some(new) = new_by_pid.get(pid) else {
                self.push(
                    "Unit",
                    &format!("Unit (PID 0x{pid:08X})"),
                    "Present",
                    true,
                    false,
                );
                continue;
            };

            let unit_label = format!("Unit (PID 0x{pid:08X})");
            self.push_if_diff("Unit", &unit_label, "Level", old.level, new.level);
            self.push_if_diff("Unit", &unit_label, "EXP", old.exp, new.exp);
            self.push_if_diff("Unit", &unit_label, "HP", old.hp, new.hp);
            self.push_if_diff("Unit", &unit_label, "Max HP", old.max_hp, new.max_hp);
            self.push_if_diff(
                "Unit",
                &unit_label,
                "Item Count",
                old.items.len(),
                new.items.len(),
            );
            self.push_if_diff(
                "Unit",
                &unit_label,
                "Mastery Count",
                old.masteries.len(),
                new.masteries.len(),
            );
            for i in 0..old.masteries.len().min(new.masteries.len()) {
                if old.masteries[i].exp != new.masteries[i].exp {
                    self.push(
                        "Unit",
                        &unit_label,
                        &format!("Mastery #{i}"),
                        old.masteries[i].exp,
                        new.masteries[i].exp,
                    );
                }
            }
            for i in 0..old.items.len().min(new.items.len()) {
                if old.items[i].id != new.items[i].id || old.items[i].tag != new.items[i].tag {
                    self.push(
                        "Unit",
                        &unit_label,
                        &format!("Item #{i}"),
                        format!("0x{:08X} tag 0x{:02X}", old.items[i].id, old.items[i].tag),
                        format!("0x{:08X} tag 0x{:02X}", new.items[i].id, new.items[i].tag),
                    );
                }
            }
            if old.active_class != new.active_class {
                self.push(
                    "Unit",
                    &unit_label,
                    "Active Class",
                    format_args!("0x{:08X}", old.active_class),
                    format_args!("0x{:08X}", new.active_class),
                );
            }

            let old_stats = old.stats.to_array();
            let new_stats = new.stats.to_array();
            for (name, (&before, &after)) in STAT_NAMES
                .iter()
                .zip(old_stats.iter().zip(new_stats.iter()))
            {
                if before != after {
                    self.push("Unit", &unit_label, &format!("Stat {name}"), before, after);
                }
            }
        }

        for pid in new_by_pid.keys() {
            if !old_by_pid.contains_key(pid) {
                self.push(
                    "Unit",
                    &format!("Unit (PID 0x{pid:08X})"),
                    "Present",
                    false,
                    true,
                );
            }
        }

        Ok(())
    }

    fn compare_convoy(&mut self, old_save: &SaveFile, new_save: &SaveFile) -> Result<()> {
        let (old, new) = match (old_save.convoy()?, new_save.convoy()?) {
            (Some(old), Some(new)) => (old, new),
            (Some(_), None) => {
                self.push("Convoy", "Convoy", "Present", true, false);
                return Ok(());
            }
            (None, Some(_)) => {
                self.push("Convoy", "Convoy", "Present", false, true);
                return Ok(());
            }
            (None, None) => return Ok(()),
        };

        let common = old.slots.len().min(new.slots.len());
        for i in 0..common {
            let before = &old.slots[i];
            let after = &new.slots[i];
            if before.qty != after.qty {
                self.push(
                    "Convoy",
                    &format!("Slot #{i}"),
                    "Quantity",
                    before.qty,
                    after.qty,
                );
            }

            let before_id = before.item.as_ref().map(|item| item.id);
            let after_id = after.item.as_ref().map(|item| item.id);
            if before_id != after_id {
                self.push(
                    "Convoy",
                    &format!("Slot #{i}"),
                    "Item ID",
                    format_optional_id(before_id),
                    format_optional_id(after_id),
                );
            }
        }

        if old.slots.len() != new.slots.len() {
            self.push(
                "Convoy",
                "Convoy",
                "Slot Count",
                old.slots.len(),
                new.slots.len(),
            );
        }
        Ok(())
    }

    fn compare_flags(&mut self, old_save: &SaveFile, new_save: &SaveFile) {
        let old_flags: BTreeMap<u32, i32> = old_save
            .flags()
            .maps
            .iter()
            .flat_map(|map| map.flags.iter().map(|flag| (flag.hash, flag.value)))
            .collect();
        let new_flags: BTreeMap<u32, i32> = new_save
            .flags()
            .maps
            .iter()
            .flat_map(|map| map.flags.iter().map(|flag| (flag.hash, flag.value)))
            .collect();

        for (hash, before) in &old_flags {
            match new_flags.get(hash) {
                Some(after) if after != before => {
                    self.push(
                        "Flag",
                        &format!("Flag 0x{hash:08X}"),
                        "Value",
                        before,
                        after,
                    );
                }
                None => {
                    self.push(
                        "Flag",
                        &format!("Flag 0x{hash:08X}"),
                        "Present",
                        true,
                        false,
                    );
                }
                _ => {}
            }
        }
        for hash in new_flags.keys() {
            if !old_flags.contains_key(hash) {
                self.push(
                    "Flag",
                    &format!("Flag 0x{hash:08X}"),
                    "Present",
                    false,
                    true,
                );
            }
        }
    }
}

fn format_optional_id(id: Option<u32>) -> String {
    id.map_or_else(|| "empty".to_string(), |id| format!("0x{id:08X}"))
}

const STAT_NAMES: [&str; 9] = [
    "HP Gained",
    "Str",
    "Mag",
    "Dex",
    "Spd",
    "Lck",
    "Def",
    "Res",
    "Cha",
];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::infra::endian::{write_u16_le, write_u32_le};
    use crate::infra::hash::fnv1_32;
    use crate::infra::pointer::encode_ptr;

    fn save_with_unit(pid: u32, level: u8) -> SaveFile {
        let unit_start = 12;
        let unit_end = 104;
        let table_offset = 104;
        let mut payload = vec![0u8; table_offset + 8];

        write_u32_le(&mut payload[0..4], encode_ptr(table_offset, 1));
        write_u32_le(&mut payload[4..8], encode_ptr(unit_end, 0));
        write_u16_le(&mut payload[10..12], 1);

        write_u32_le(
            &mut payload[unit_start..unit_start + 4],
            encode_ptr(unit_end, 0),
        );
        write_u16_le(&mut payload[unit_start + 4..unit_start + 6], 36);
        write_u32_le(&mut payload[unit_start + 10..unit_start + 14], pid);
        write_u32_le(&mut payload[unit_start + 14..unit_start + 18], 0x3333_4444);
        payload[unit_start + 59] = level;
        write_u16_le(&mut payload[unit_start + 64..unit_start + 66], 20);
        write_u16_le(&mut payload[unit_start + 66..unit_start + 68], 20);

        let section = unit_start + 80;
        write_u32_le(
            &mut payload[unit_start + 72..unit_start + 76],
            encode_ptr(section, 0),
        );
        write_u32_le(&mut payload[section..section + 4], 0xFFFF_FFFF);
        write_u32_le(
            &mut payload[section + 8..section + 12],
            encode_ptr(unit_end, 0),
        );
        write_u32_le(
            &mut payload[table_offset..table_offset + 4],
            fnv1_32(b"UnitPool"),
        );
        write_u32_le(
            &mut payload[table_offset + 4..table_offset + 8],
            encode_ptr(4, 0),
        );

        SaveFile::from_payload(payload).expect("create save")
    }

    #[test]
    fn reports_unit_level_changes_and_additions() {
        let old = save_with_unit(0x1111_2222, 1);
        let changed = save_with_unit(0x1111_2222, 2);
        let diff = SaveDiff::compute(&old, &changed).expect("diff");
        assert!(diff.entries.iter().any(|entry| entry.field == "Level"));

        let replaced = save_with_unit(0x3333_4444, 1);
        let diff = SaveDiff::compute(&old, &replaced).expect("diff");
        assert!(
            diff.entries
                .iter()
                .any(|entry| entry.field == "Present" && entry.before == "true")
        );
        assert!(
            diff.entries
                .iter()
                .any(|entry| entry.field == "Present" && entry.after == "true")
        );
    }

    fn make_test_payload() -> Vec<u8> {
        let mut payload = vec![0u8; 72];
        let table_offset = 64;
        write_u32_le(&mut payload[0..4], encode_ptr(table_offset, 1));
        let header_hash = crate::infra::hash::fnv1_32(b"Header");
        write_u32_le(&mut payload[table_offset..table_offset + 4], header_hash);
        write_u32_le(
            &mut payload[table_offset + 4..table_offset + 8],
            encode_ptr(4, 0),
        );
        write_u32_le(&mut payload[4..8], encode_ptr(64, 0));
        // Settings in Header at slice 12..16 (i.e. payload[16..20])
        payload[16] = 15; // settings tag
        payload[17] = 1; // playthrough = 1
        payload[18] = 0; // difficulty = 0 (Normal)
        payload[19] = 0; // mode = 0 (Casual)
        payload
    }

    #[test]
    fn test_save_diff_identical_saves_empty() {
        let payload = make_test_payload();
        let s1 = SaveFile::from_payload(payload.clone()).expect("parse s1");
        let s2 = SaveFile::from_payload(payload).expect("parse s2");

        let diff = SaveDiff::compute(&s1, &s2).expect("compute diff");
        assert!(diff.is_empty());
        assert_eq!(diff.len(), 0);
    }

    #[test]
    fn test_save_diff_settings_mutation() {
        let payload = make_test_payload();
        let s1 = SaveFile::from_payload(payload.clone()).expect("parse s1");
        let mut s2 = SaveFile::from_payload(payload).expect("parse s2");

        // Mutate difficulty to Maddening in s2
        s2.container.payload[18] = 2;

        let diff = SaveDiff::compute(&s1, &s2).expect("compute diff");
        assert!(!diff.is_empty());
        assert_eq!(diff.len(), 1);
        assert_eq!(diff.entries[0].category, "Settings");
        assert_eq!(diff.entries[0].entity_name, "Game");
        assert_eq!(diff.entries[0].field, "Difficulty");
        assert_eq!(diff.entries[0].before, "Normal");
        assert_eq!(diff.entries[0].after, "Maddening");
    }
}
