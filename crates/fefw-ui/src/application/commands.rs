//! Save-file mutation commands.
//!
//! Each command applies one size-preserving or spliced mutation to a `SaveFile`;
//! the workspace edits a private candidate and publishes it atomically.

use fefw_core::domain::{CarriedItem, ConvoySlot, GameSettings, SaveFile, UnitStats};
use fefw_core::error::{Result, SaveError};

/// Command to mutate player gold.
#[derive(Debug, Clone)]
pub struct SetGoldCommand {
    pub new_gold: u32,
}

impl SetGoldCommand {
    pub fn new(new_gold: u32) -> Self {
        Self { new_gold }
    }
}

impl SetGoldCommand {
    pub fn execute(&self, save: &mut SaveFile) -> Result<()> {
        save.set_gold(self.new_gold)?;
        Ok(())
    }
}

/// Command to mutate player renown.
#[derive(Debug, Clone)]
pub struct SetRenownCommand {
    pub new_renown: u32,
}

impl SetRenownCommand {
    pub fn new(new_renown: u32) -> Self {
        Self { new_renown }
    }
}

impl SetRenownCommand {
    pub fn execute(&self, save: &mut SaveFile) -> Result<()> {
        let mut eco = match save.economy()? {
            Some(e) => e,
            None => return Err(SaveError::BlockNotFound("GameUserData".to_string())),
        };
        eco.write_renown_in_place(&mut save.container_mut().payload, self.new_renown);
        Ok(())
    }
}

/// Command to mutate player karma shards.
#[derive(Debug, Clone)]
pub struct SetKarmaCommand {
    pub new_karma: u32,
}

impl SetKarmaCommand {
    pub fn new(new_karma: u32) -> Self {
        Self { new_karma }
    }
}

impl SetKarmaCommand {
    pub fn execute(&self, save: &mut SaveFile) -> Result<()> {
        let mut eco = match save.economy()? {
            Some(e) => e,
            None => return Err(SaveError::BlockNotFound("GameUserData".to_string())),
        };
        eco.write_karma_in_place(&mut save.container_mut().payload, self.new_karma);
        Ok(())
    }
}

/// Command to mutate character level and EXP.
#[derive(Debug, Clone)]
pub struct SetUnitLevelExpCommand {
    pub unit_idx: usize,
    pub new_level: u8,
    pub new_exp: u8,
}

impl SetUnitLevelExpCommand {
    pub fn new(unit_idx: usize, new_level: u8, new_exp: u8) -> Self {
        Self {
            unit_idx,
            new_level,
            new_exp,
        }
    }
}

impl SetUnitLevelExpCommand {
    pub fn execute(&self, save: &mut SaveFile) -> Result<()> {
        let u = save.unit_at(self.unit_idx)?;
        u.write_level_exp_in_place(
            &mut save.container_mut().payload,
            self.new_level,
            self.new_exp,
        );
        Ok(())
    }
}

/// Command to mutate unit gained stats.
#[derive(Debug, Clone)]
pub struct SetUnitStatsCommand {
    pub unit_idx: usize,
    pub new_stats: UnitStats,
}

impl SetUnitStatsCommand {
    pub fn new(unit_idx: usize, new_stats: UnitStats) -> Self {
        Self {
            unit_idx,
            new_stats,
        }
    }
}

impl SetUnitStatsCommand {
    pub fn execute(&self, save: &mut SaveFile) -> Result<()> {
        let u = save.unit_at(self.unit_idx)?;
        u.write_stats_in_place(&mut save.container_mut().payload, self.new_stats);
        Ok(())
    }
}

/// Command to mutate unit weapon mastery EXP.
#[derive(Debug, Clone)]
pub struct SetUnitMasteryCommand {
    pub unit_idx: usize,
    pub entry_idx: usize,
    pub new_exp: u16,
}

impl SetUnitMasteryCommand {
    pub fn new(unit_idx: usize, entry_idx: usize, new_exp: u16) -> Self {
        Self {
            unit_idx,
            entry_idx,
            new_exp,
        }
    }
}

impl SetUnitMasteryCommand {
    pub fn execute(&self, save: &mut SaveFile) -> Result<()> {
        let u = save.unit_at(self.unit_idx)?;
        u.masteries.get(self.entry_idx).ok_or_else(|| {
            SaveError::Corrupted(format!(
                "Mastery index {} exceeds unit mastery count {}",
                self.entry_idx,
                u.masteries.len()
            ))
        })?;
        u.write_mastery_exp_in_place(
            &mut save.container_mut().payload,
            self.entry_idx,
            self.new_exp,
        );
        Ok(())
    }
}

/// Command to replace a unit's carried-items section, adding or removing entries.
#[derive(Debug, Clone)]
pub struct SetUnitItemsCommand {
    pub unit_idx: usize,
    pub items: Vec<CarriedItem>,
}

impl SetUnitItemsCommand {
    pub fn new(unit_idx: usize, items: Vec<CarriedItem>) -> Self {
        Self { unit_idx, items }
    }
}

impl SetUnitItemsCommand {
    pub fn execute(&self, save: &mut SaveFile) -> Result<()> {
        save.write_carried_items(self.unit_idx, &self.items)
    }
}

/// Command to replace a unit's whole skill list, adding or removing entries.
///
/// Resizing changes the record length, so the command goes through the splice engine and keeps
/// the previous entries for undo.
#[derive(Debug, Clone)]
pub struct SetUnitSkillListCommand {
    pub unit_idx: usize,
    pub list_idx: usize,
    pub entries: Vec<u32>,
}

impl SetUnitSkillListCommand {
    pub fn new(unit_idx: usize, list_idx: usize, entries: Vec<u32>) -> Self {
        Self {
            unit_idx,
            list_idx,
            entries,
        }
    }
}

impl SetUnitSkillListCommand {
    pub fn execute(&self, save: &mut SaveFile) -> Result<()> {
        save.write_skill_list(self.unit_idx, self.list_idx, &self.entries)
    }
}

/// Command to replace one skill list entry (combat art or passive skill) on a unit.
///
/// The replacement is size-preserving: the entry keeps its tag and record size, so no other
/// byte moves and the splice engine is not involved. A slot that does not exist is an error
/// rather than an append, so a misdirected edit can never create a list entry.
#[derive(Debug, Clone)]
pub struct SetUnitSkillCommand {
    pub unit_idx: usize,
    pub list_idx: usize,
    pub entry_idx: usize,
    pub new_skill_id: u32,
}

impl SetUnitSkillCommand {
    pub fn new(unit_idx: usize, list_idx: usize, entry_idx: usize, new_skill_id: u32) -> Self {
        Self {
            unit_idx,
            list_idx,
            entry_idx,
            new_skill_id,
        }
    }
}

impl SetUnitSkillCommand {
    pub fn execute(&self, save: &mut SaveFile) -> Result<()> {
        let unit = save.unit_at(self.unit_idx)?;
        unit.skill_lists
            .get(self.list_idx)
            .and_then(|list| list.get(self.entry_idx))
            .ok_or_else(|| {
                SaveError::Corrupted(format!(
                    "skill entry {} of list {} does not exist",
                    self.entry_idx, self.list_idx
                ))
            })?;
        unit.write_skill_in_place(
            &mut save.container_mut().payload,
            self.list_idx,
            self.entry_idx,
            self.new_skill_id,
        )
    }
}

/// Command to mutate unit active class JID.
#[derive(Debug, Clone)]
pub struct SetUnitClassCommand {
    pub unit_idx: usize,
    pub new_jid: u32,
}

impl SetUnitClassCommand {
    pub fn new(unit_idx: usize, new_jid: u32) -> Self {
        Self { unit_idx, new_jid }
    }
}

impl SetUnitClassCommand {
    pub fn execute(&self, save: &mut SaveFile) -> Result<()> {
        let u = save.unit_at(self.unit_idx)?;
        u.write_active_class_in_place(&mut save.container_mut().payload, self.new_jid);
        Ok(())
    }
}

/// Command to mutate unit current HP (`u8` at offset `+64`).
#[derive(Debug, Clone)]
pub struct SetUnitHpCommand {
    pub unit_idx: usize,
    pub new_hp: u8,
}

impl SetUnitHpCommand {
    pub fn new(unit_idx: usize, new_hp: u8) -> Self {
        Self { unit_idx, new_hp }
    }
}

impl SetUnitHpCommand {
    pub fn execute(&self, save: &mut SaveFile) -> Result<()> {
        let u = save.unit_at(self.unit_idx)?;
        u.write_current_hp_in_place(&mut save.container_mut().payload, self.new_hp);
        Ok(())
    }
}

/// Command to mutate game playthrough settings.
#[derive(Debug, Clone)]
pub struct SetGameSettingsCommand {
    pub new_settings: GameSettings,
}

impl SetGameSettingsCommand {
    pub fn new(difficulty: u8, mode: u8, playthrough: u8) -> Self {
        Self {
            new_settings: GameSettings {
                difficulty,
                mode,
                playthrough,
            },
        }
    }
}

impl SetGameSettingsCommand {
    pub fn execute(&self, save: &mut SaveFile) -> Result<()> {
        save.set_settings(self.new_settings)
    }
}

/// Command to replace or clear a convoy slot.
#[derive(Debug, Clone)]
pub struct ReplaceConvoySlotCommand {
    pub slot_idx: usize,
    pub new_slot: ConvoySlot,
}

impl ReplaceConvoySlotCommand {
    pub fn new(slot_idx: usize, new_slot: ConvoySlot) -> Self {
        Self { slot_idx, new_slot }
    }
}

impl ReplaceConvoySlotCommand {
    pub fn execute(&self, save: &mut SaveFile) -> Result<()> {
        let convoy = match save.convoy()? {
            Some(c) => c,
            None => return Err(SaveError::BlockNotFound("Transporter".to_string())),
        };
        if self.slot_idx >= convoy.slots.len() {
            return Err(SaveError::Corrupted(format!(
                "Slot index {} exceeds convoy length {}",
                self.slot_idx,
                convoy.slots.len()
            )));
        }
        let mut slots = convoy.slots;
        slots[self.slot_idx] = self.new_slot.clone();
        save.replace_convoy(&slots)
    }
}

/// Command to toggle or set a dynamic event flag.
#[derive(Debug, Clone)]
pub struct SetFlagCommand {
    pub hash: u32,
    pub new_value: i32,
}

impl SetFlagCommand {
    pub fn new(hash: u32, new_value: i32) -> Self {
        Self { hash, new_value }
    }
}

impl SetFlagCommand {
    pub fn execute(&self, save: &mut SaveFile) -> Result<()> {
        save.set_flag(self.hash, self.new_value)
    }
}

/// Command to mutate a single support pair's affinity points.
#[derive(Debug, Clone)]
pub struct SetSupportPairPointsCommand {
    pub pair_hash: u32,
    pub new_points: u32,
    pub known_hashes: std::collections::HashSet<u32>,
}

impl SetSupportPairPointsCommand {
    pub fn new(
        pair_hash: u32,
        new_points: u32,
        known_hashes: std::collections::HashSet<u32>,
    ) -> Self {
        Self {
            pair_hash,
            new_points: new_points.min(fefw_core::domain::MAX_SUPPORT_POINTS),
            known_hashes,
        }
    }
}

impl SetSupportPairPointsCommand {
    pub fn execute(&self, save: &mut SaveFile) -> Result<()> {
        let mut matrix = match save.supports(&self.known_hashes) {
            Some(m) => m,
            None => return Err(SaveError::BlockNotFound("SupportMatrix".to_string())),
        };
        if !matrix.set_points_in_place(
            &mut save.container_mut().payload,
            self.pair_hash,
            self.new_points,
        ) {
            return Err(SaveError::Corrupted(format!(
                "Failed to write support points for pair 0x{:08X}",
                self.pair_hash
            )));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fefw_core::infra::endian::{write_u16_le, write_u32_le};
    use fefw_core::infra::hash::fnv1_32;
    use fefw_core::infra::pointer::encode_ptr;

    fn minimal_unit_save() -> SaveFile {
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
        write_u32_le(&mut payload[unit_start + 10..unit_start + 14], 0x1111_2222);
        write_u32_le(&mut payload[unit_start + 14..unit_start + 18], 0x3333_4444);
        payload[unit_start + 59] = 1;
        write_u16_le(&mut payload[unit_start + 64..unit_start + 66], 20);
        write_u16_le(&mut payload[unit_start + 66..unit_start + 68], 20);
        write_u32_le(
            &mut payload[unit_start + 72..unit_start + 76],
            encode_ptr(unit_start + 80, 0),
        );
        write_u32_le(&mut payload[unit_start + 80..unit_start + 84], 0xFFFF_FFFF);
        write_u32_le(
            &mut payload[unit_start + 88..unit_start + 92],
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

        SaveFile::from_payload(payload).expect("create minimal unit save")
    }

    #[test]
    fn test_mastery_command_rejects_unknown_entry_without_writing() {
        let mut save = minimal_unit_save();
        let before = save.container().payload.clone();
        let command = SetUnitMasteryCommand::new(0, 0, 2560);
        assert!(command.execute(&mut save).is_err());
        assert_eq!(save.container().payload, before);
    }
}
