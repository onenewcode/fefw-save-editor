//! Visual Diff Engine for pre-save inspection and change audit.
//!
//! Compares two SaveFile states (or snapshot vs modified state)
//! to produce structured human-readable diff entries displayed in the Diff Drawer.

use serde::{Deserialize, Serialize};

use crate::domain::SaveFile;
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

    /// Compare two SaveFiles and compute the diff across all domain aggregates.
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

        // 3. Compare Units
        let old_units = old_save.units()?;
        let new_units = new_save.units()?;

        for (i, (o, n)) in old_units.iter().zip(new_units.iter()).enumerate() {
            let unit_label = format!("Unit #{i} (PID 0x{:08X})", n.person_id);
            diff.push_if_diff("Unit", &unit_label, "Level", o.level, n.level);
            diff.push_if_diff("Unit", &unit_label, "EXP", o.exp, n.exp);

            if o.stats != n.stats {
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
                let o_arr = o.stats.to_array();
                let n_arr = n.stats.to_array();
                for (name, (&ov, &nv)) in STAT_NAMES.iter().zip(o_arr.iter().zip(n_arr.iter())) {
                    diff.push_if_diff("Unit", &unit_label, &format!("Stat {name}"), ov, nv);
                }
            }

            if o.active_class != n.active_class {
                diff.push(
                    "Unit",
                    &unit_label,
                    "Active Class",
                    format_args!("0x{:08X}", o.active_class),
                    format_args!("0x{:08X}", n.active_class),
                );
            }
        }

        if new_units.len() > old_units.len() {
            diff.push(
                "Unit",
                "Unit Pool",
                "Count",
                old_units.len(),
                new_units.len(),
            );
        }

        Ok(diff)
    }
}
