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

    /// Compare two SaveFiles and compute the diff across all domain aggregates.
    pub fn compute(old_save: &SaveFile, new_save: &SaveFile) -> Result<Self> {
        let mut entries = Vec::new();

        // 1. Compare Economy
        let old_eco = old_save.economy()?;
        let new_eco = new_save.economy()?;
        if let (Some(o), Some(n)) = (old_eco, new_eco) {
            if o.gold != n.gold {
                entries.push(DiffEntry {
                    category: "Economy".to_string(),
                    entity_name: "Player".to_string(),
                    field: "Gold".to_string(),
                    before: o.gold.to_string(),
                    after: n.gold.to_string(),
                });
            }
            if o.renown != n.renown {
                entries.push(DiffEntry {
                    category: "Economy".to_string(),
                    entity_name: "Player".to_string(),
                    field: "Renown EXP".to_string(),
                    before: o.renown.to_string(),
                    after: n.renown.to_string(),
                });
            }
            if o.karma_shards != n.karma_shards {
                entries.push(DiffEntry {
                    category: "Economy".to_string(),
                    entity_name: "Player".to_string(),
                    field: "Karma Shards".to_string(),
                    before: o.karma_shards.to_string(),
                    after: n.karma_shards.to_string(),
                });
            }
        }

        // 2. Compare Settings
        let old_st = old_save.settings();
        let new_st = new_save.settings();
        if let (Some(o), Some(n)) = (old_st, new_st) {
            if o.difficulty != n.difficulty {
                entries.push(DiffEntry {
                    category: "Settings".to_string(),
                    entity_name: "Game".to_string(),
                    field: "Difficulty".to_string(),
                    before: o.difficulty_name().to_string(),
                    after: n.difficulty_name().to_string(),
                });
            }
            if o.mode != n.mode {
                entries.push(DiffEntry {
                    category: "Settings".to_string(),
                    entity_name: "Game".to_string(),
                    field: "Mode".to_string(),
                    before: o.mode_name().to_string(),
                    after: n.mode_name().to_string(),
                });
            }
            if o.playthrough != n.playthrough {
                entries.push(DiffEntry {
                    category: "Settings".to_string(),
                    entity_name: "Game".to_string(),
                    field: "Playthrough".to_string(),
                    before: o.playthrough.to_string(),
                    after: n.playthrough.to_string(),
                });
            }
        }

        // 3. Compare Units
        let old_units = old_save.units()?;
        let new_units = new_save.units()?;

        for (i, (o, n)) in old_units.iter().zip(new_units.iter()).enumerate() {
            let unit_label = format!("Unit #{} (PID 0x{:08X})", i, n.person_id);

            if o.level != n.level {
                entries.push(DiffEntry {
                    category: "Unit".to_string(),
                    entity_name: unit_label.clone(),
                    field: "Level".to_string(),
                    before: o.level.to_string(),
                    after: n.level.to_string(),
                });
            }
            if o.exp != n.exp {
                entries.push(DiffEntry {
                    category: "Unit".to_string(),
                    entity_name: unit_label.clone(),
                    field: "EXP".to_string(),
                    before: o.exp.to_string(),
                    after: n.exp.to_string(),
                });
            }
            if o.stats != n.stats {
                let stat_names = [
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
                for (s_idx, (&ov, &nv)) in o_arr.iter().zip(n_arr.iter()).enumerate() {
                    if ov != nv {
                        entries.push(DiffEntry {
                            category: "Unit".to_string(),
                            entity_name: unit_label.clone(),
                            field: format!("Stat {}", stat_names[s_idx]),
                            before: ov.to_string(),
                            after: nv.to_string(),
                        });
                    }
                }
            }
            if o.active_class != n.active_class {
                entries.push(DiffEntry {
                    category: "Unit".to_string(),
                    entity_name: unit_label.clone(),
                    field: "Active Class".to_string(),
                    before: format!("0x{:08X}", o.active_class),
                    after: format!("0x{:08X}", n.active_class),
                });
            }
        }

        if new_units.len() > old_units.len() {
            entries.push(DiffEntry {
                category: "Unit".to_string(),
                entity_name: "Unit Pool".to_string(),
                field: "Count".to_string(),
                before: old_units.len().to_string(),
                after: new_units.len().to_string(),
            });
        }

        Ok(Self { entries })
    }
}
