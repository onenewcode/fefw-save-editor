//! Character Build Presets: Serialization, import/export, and pre-configured build templates.

use serde::{Deserialize, Serialize};

use super::SaveFile;
use super::unit::{CarriedItem, UnitAggregate, UnitStats};
use crate::error::{Result, SaveError};

/// Standalone, portable unit build preset.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UnitPreset {
    pub name: String,
    pub description: String,
    pub person_id: Option<u32>,
    pub active_class: Option<u32>,
    pub level: Option<u8>,
    pub exp: Option<u8>,
    pub max_hp: Option<u32>,
    pub stats: UnitStats,
    pub masteries: Vec<u16>,
    pub carried_items: Vec<CarriedItem>,
}

impl UnitPreset {
    pub fn from_unit(unit: &UnitAggregate, name: &str, description: &str) -> Self {
        Self {
            name: name.to_string(),
            description: description.to_string(),
            person_id: Some(unit.person_id),
            active_class: Some(unit.active_class),
            level: Some(unit.level),
            exp: Some(unit.exp),
            max_hp: Some(unit.max_hp),
            stats: unit.stats,
            masteries: unit.masteries.iter().map(|m| m.exp).collect(),
            carried_items: unit.items.clone(),
        }
    }

    /// God Mode preset: maximum gained stats (+50 to all stats) and 99 max HP bonus.
    pub fn template_god_mode() -> Self {
        Self {
            name: "God Mode".to_string(),
            description: "Max growth stats (+50 to Str, Mag, Dex, Spd, Lck, Def, Res, Cha, HP)"
                .to_string(),
            person_id: None,
            active_class: None,
            level: Some(20),
            exp: Some(0),
            max_hp: Some(99),
            stats: UnitStats {
                hp_gained: 50,
                str: 50,
                mag: 50,
                dex: 50,
                spd: 50,
                lck: 50,
                def: 50,
                res: 50,
                cha: 50,
            },
            masteries: vec![1000; 13], // Rank S across all 13 weapon categories
            carried_items: Vec::new(),
        }
    }

    /// Base Reset preset: resets gained stats and extra HP back to zero.
    pub fn template_base_reset() -> Self {
        Self {
            name: "Base Reset".to_string(),
            description: "Reset all gained stats to zero".to_string(),
            person_id: None,
            active_class: None,
            level: None,
            exp: None,
            max_hp: None,
            stats: UnitStats {
                hp_gained: 0,
                str: 0,
                mag: 0,
                dex: 0,
                spd: 0,
                lck: 0,
                def: 0,
                res: 0,
                cha: 0,
            },
            masteries: Vec::new(),
            carried_items: Vec::new(),
        }
    }

    /// Apply this preset to a target unit in SaveFile.
    pub fn apply(&self, save: &mut SaveFile, unit_idx: usize) -> Result<()> {
        let units = save.units()?;
        if unit_idx >= units.len() {
            return Err(SaveError::UnitNotFound(unit_idx as u32));
        }
        let u = &units[unit_idx];

        // 1. Write stats
        u.write_stats_in_place(&mut save.container.payload, self.stats);

        // 2. Write level / exp
        if let (Some(l), Some(e)) = (self.level, self.exp) {
            u.write_level_exp_in_place(&mut save.container.payload, l, e);
        }

        // 3. Write max HP
        if let Some(hp) = self.max_hp {
            u.write_hp_in_place(&mut save.container.payload, hp, hp);
        }

        // 4. Write masteries
        for (i, &exp) in self.masteries.iter().enumerate().take(u.masteries.len()) {
            u.write_mastery_exp_in_place(&mut save.container.payload, i, exp);
        }

        Ok(())
    }

    pub fn to_json(&self) -> Result<String> {
        serde_json::to_string_pretty(self).map_err(|e| SaveError::Corrupted(e.to_string()))
    }

    pub fn from_json(json: &str) -> Result<Self> {
        serde_json::from_str(json).map_err(|e| SaveError::Corrupted(e.to_string()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_unit_preset_serialization_roundtrip() {
        let god = UnitPreset::template_god_mode();
        let json = god.to_json().expect("to_json");
        let parsed = UnitPreset::from_json(&json).expect("from_json");
        assert_eq!(god, parsed);
        assert_eq!(parsed.stats.str, 50);
        assert_eq!(parsed.masteries.len(), 13);
    }
}
