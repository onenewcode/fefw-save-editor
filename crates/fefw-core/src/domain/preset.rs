//! Character Build Presets: Serialization, import/export, and pre-configured build templates.

use serde::{Deserialize, Serialize};

use super::SaveFile;
use super::unit::{UnitAggregate, UnitStats};
use crate::error::{Result, SaveError};

/// Standalone, portable unit build preset.
///
/// Covers identity, class, level/EXP, HP, gained stats, and mastery EXP.
/// Inventory replacement is not part of presets yet.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UnitPreset {
    pub name: String,
    pub description: String,
    pub person_id: Option<u32>,
    pub active_class: Option<u32>,
    pub level: Option<u8>,
    pub exp: Option<u8>,
    pub hp: Option<u8>,
    pub stats: UnitStats,
    pub masteries: Vec<u16>,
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
            hp: Some(unit.hp),
            stats: unit.stats,
            masteries: unit.masteries.iter().map(|m| m.exp).collect(),
        }
    }

    /// God Mode preset: maximum gained stats (+50 to all stats) and 99 HP.
    pub fn template_god_mode() -> Self {
        Self {
            name: "God Mode".to_string(),
            description: "Max growth stats (+50 to Str, Mag, Dex, Spd, Lck, Def, Res, Cha, HP)"
                .to_string(),
            person_id: None,
            active_class: None,
            level: Some(20),
            exp: Some(0),
            hp: Some(99),
            stats: UnitStats::all(50),
            masteries: vec![1000; 13], // Rank S across all 13 weapon categories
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
            hp: None,
            stats: UnitStats::default(),
            masteries: Vec::new(),
        }
    }

    /// Apply this preset to a target unit in SaveFile.
    ///
    /// # Errors
    ///
    /// Returns an error when the unit index is invalid, the preset has more
    /// masteries than the target unit, level/EXP are not provided together, or
    /// the underlying payload write fails.
    pub fn apply(&self, save: &mut SaveFile, unit_idx: usize) -> Result<()> {
        let u = save.unit_at(unit_idx)?;

        // Validate all inputs before mutating the payload.
        if self.masteries.len() > u.masteries.len() {
            return Err(SaveError::Corrupted(format!(
                "Preset has {} masteries but unit #{} only has {}",
                self.masteries.len(),
                unit_idx,
                u.masteries.len()
            )));
        }
        if self.level.is_some() != self.exp.is_some() {
            return Err(SaveError::Corrupted(
                "Preset level and exp must be provided together".to_string(),
            ));
        }

        // 1. Write identity and class
        if let Some(pid) = self.person_id {
            u.write_person_id_in_place(&mut save.container.payload, pid);
        }
        if let Some(jid) = self.active_class {
            u.write_active_class_in_place(&mut save.container.payload, jid);
        }

        // 2. Write stats
        u.write_stats_in_place(&mut save.container.payload, self.stats);

        // 3. Write level / exp
        if let (Some(l), Some(e)) = (self.level, self.exp) {
            u.write_level_exp_in_place(&mut save.container.payload, l, e);
        }

        // 4. Write current HP (+64)
        if let Some(hp) = self.hp {
            u.write_current_hp_in_place(&mut save.container.payload, hp);
        }

        // 5. Write masteries
        for (i, &exp) in self.masteries.iter().enumerate() {
            u.write_mastery_exp_in_place(&mut save.container.payload, i, exp);
        }

        Ok(())
    }

    /// Serialize this preset as pretty JSON.
    ///
    /// # Errors
    ///
    /// Returns an error when serialization fails.
    pub fn to_json(&self) -> Result<String> {
        serde_json::to_string_pretty(self)
            .map_err(|error| crate::error::json_error("preset serialization", error))
    }

    /// Parse a preset from JSON.
    ///
    /// # Errors
    ///
    /// Returns an error when the input is not a valid preset document.
    pub fn from_json(json: &str) -> Result<Self> {
        serde_json::from_str(json)
            .map_err(|error| crate::error::json_error("preset deserialization", error))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::unit::WeaponMastery;

    #[test]
    fn test_unit_preset_serialization_roundtrip() {
        let god = UnitPreset::template_god_mode();
        let json = god.to_json().expect("to_json");
        let parsed = UnitPreset::from_json(&json).expect("from_json");
        assert_eq!(god, parsed);
        assert_eq!(parsed.stats.str, 50);
        assert_eq!(parsed.masteries.len(), 13);
    }

    #[test]
    fn test_from_unit_captures_identity_and_class() {
        let unit = UnitAggregate {
            start: 0,
            end: 100,
            flags: 0,
            person_id: 0x1234_5678,
            active_class: 0x9ABC_DEF0,
            progress: [0; 9],
            stats: UnitStats::all(5),
            level: 10,
            exp: 20,
            hp: 30,
            pending_hp: 0,
            hp_stock: 40,
            max_hp_stock: 40,
            masteries: vec![WeaponMastery {
                discipline: 0,
                exp: 500,
            }],
            classes: Vec::new(),
            items: Vec::new(),
            skill_lists: Vec::new(),
            item_section_range: None,
            skill_list_ranges: Vec::new(),
        };

        let preset = UnitPreset::from_unit(&unit, "Build", "Identity");
        assert_eq!(preset.person_id, Some(0x1234_5678));
        assert_eq!(preset.active_class, Some(0x9ABC_DEF0));
        assert_eq!(preset.masteries, vec![500]);
    }
}
