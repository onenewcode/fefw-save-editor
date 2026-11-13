//! CQRS Mutation Commands with transactional Memento undo/redo capabilities.

use crate::domain::{ConvoySlot, GameSettings, SaveFile, UnitStats};
use crate::error::{Result, SaveError};

/// Common trait for all state-mutating commands.
pub trait Command: std::fmt::Debug + Send {
    /// Execute the forward mutation on the target SaveFile.
    fn execute(&mut self, save: &mut SaveFile) -> Result<()>;

    /// Revert the mutation on the target SaveFile (Undo).
    fn undo(&mut self, save: &mut SaveFile) -> Result<()>;

    /// Human-readable description of the operation.
    fn describe(&self) -> String;
}

/// Command to mutate player gold.
#[derive(Debug, Clone)]
pub struct SetGoldCommand {
    pub new_gold: u32,
    pub old_gold: Option<u32>,
}

impl SetGoldCommand {
    pub fn new(new_gold: u32) -> Self {
        Self {
            new_gold,
            old_gold: None,
        }
    }
}

impl Command for SetGoldCommand {
    fn execute(&mut self, save: &mut SaveFile) -> Result<()> {
        let mut eco = match save.economy()? {
            Some(e) => e,
            None => return Err(SaveError::BlockNotFound("GameUserData".to_string())),
        };
        if self.old_gold.is_none() {
            self.old_gold = Some(eco.gold);
        }
        eco.write_gold_in_place(&mut save.container.payload, self.new_gold);
        Ok(())
    }

    fn undo(&mut self, save: &mut SaveFile) -> Result<()> {
        if let Some(old) = self.old_gold {
            let mut eco = match save.economy()? {
                Some(e) => e,
                None => return Err(SaveError::BlockNotFound("GameUserData".to_string())),
            };
            eco.write_gold_in_place(&mut save.container.payload, old);
        }
        Ok(())
    }

    fn describe(&self) -> String {
        format!("Set Gold to {}", self.new_gold)
    }
}

/// Command to mutate character level and EXP.
#[derive(Debug, Clone)]
pub struct SetUnitLevelExpCommand {
    pub unit_idx: usize,
    pub new_level: u8,
    pub new_exp: u8,
    pub old_level: Option<u8>,
    pub old_exp: Option<u8>,
}

impl SetUnitLevelExpCommand {
    pub fn new(unit_idx: usize, new_level: u8, new_exp: u8) -> Self {
        Self {
            unit_idx,
            new_level,
            new_exp,
            old_level: None,
            old_exp: None,
        }
    }
}

impl Command for SetUnitLevelExpCommand {
    fn execute(&mut self, save: &mut SaveFile) -> Result<()> {
        let units = save.units()?;
        if self.unit_idx >= units.len() {
            return Err(SaveError::UnitNotFound(self.unit_idx as u32));
        }
        let u = &units[self.unit_idx];
        if self.old_level.is_none() {
            self.old_level = Some(u.level);
            self.old_exp = Some(u.exp);
        }
        u.write_level_exp_in_place(&mut save.container.payload, self.new_level, self.new_exp);
        Ok(())
    }

    fn undo(&mut self, save: &mut SaveFile) -> Result<()> {
        if let (Some(old_lvl), Some(old_e)) = (self.old_level, self.old_exp) {
            let units = save.units()?;
            if self.unit_idx < units.len() {
                units[self.unit_idx].write_level_exp_in_place(
                    &mut save.container.payload,
                    old_lvl,
                    old_e,
                );
            }
        }
        Ok(())
    }

    fn describe(&self) -> String {
        format!(
            "Set Unit #{} Level/EXP to {}/{}",
            self.unit_idx, self.new_level, self.new_exp
        )
    }
}

/// Command to mutate unit gained stats.
#[derive(Debug, Clone)]
pub struct SetUnitStatsCommand {
    pub unit_idx: usize,
    pub new_stats: UnitStats,
    pub old_stats: Option<UnitStats>,
}

impl SetUnitStatsCommand {
    pub fn new(unit_idx: usize, new_stats: UnitStats) -> Self {
        Self {
            unit_idx,
            new_stats,
            old_stats: None,
        }
    }
}

impl Command for SetUnitStatsCommand {
    fn execute(&mut self, save: &mut SaveFile) -> Result<()> {
        let units = save.units()?;
        if self.unit_idx >= units.len() {
            return Err(SaveError::UnitNotFound(self.unit_idx as u32));
        }
        let u = &units[self.unit_idx];
        if self.old_stats.is_none() {
            self.old_stats = Some(u.stats);
        }
        u.write_stats_in_place(&mut save.container.payload, self.new_stats);
        Ok(())
    }

    fn undo(&mut self, save: &mut SaveFile) -> Result<()> {
        if let Some(old) = self.old_stats {
            let units = save.units()?;
            if self.unit_idx < units.len() {
                units[self.unit_idx].write_stats_in_place(&mut save.container.payload, old);
            }
        }
        Ok(())
    }

    fn describe(&self) -> String {
        format!("Set Unit #{} Gained Stats", self.unit_idx)
    }
}

/// Command to mutate unit weapon mastery EXP.
#[derive(Debug, Clone)]
pub struct SetUnitMasteryCommand {
    pub unit_idx: usize,
    pub entry_idx: usize,
    pub new_exp: u16,
    pub old_exp: Option<u16>,
}

impl SetUnitMasteryCommand {
    pub fn new(unit_idx: usize, entry_idx: usize, new_exp: u16) -> Self {
        Self {
            unit_idx,
            entry_idx,
            new_exp,
            old_exp: None,
        }
    }
}

impl Command for SetUnitMasteryCommand {
    fn execute(&mut self, save: &mut SaveFile) -> Result<()> {
        let units = save.units()?;
        if self.unit_idx >= units.len() {
            return Err(SaveError::UnitNotFound(self.unit_idx as u32));
        }
        let u = &units[self.unit_idx];
        if self.old_exp.is_none() {
            let current = u.masteries.get(self.entry_idx).map(|m| m.exp).unwrap_or(0);
            self.old_exp = Some(current);
        }
        u.write_mastery_exp_in_place(&mut save.container.payload, self.entry_idx, self.new_exp);
        Ok(())
    }

    fn undo(&mut self, save: &mut SaveFile) -> Result<()> {
        if let Some(old) = self.old_exp {
            let units = save.units()?;
            if self.unit_idx < units.len() {
                units[self.unit_idx].write_mastery_exp_in_place(
                    &mut save.container.payload,
                    self.entry_idx,
                    old,
                );
            }
        }
        Ok(())
    }

    fn describe(&self) -> String {
        format!(
            "Set Unit #{} Mastery #{} EXP to {}",
            self.unit_idx, self.entry_idx, self.new_exp
        )
    }
}

/// Command to mutate unit active class JID.
#[derive(Debug, Clone)]
pub struct SetUnitClassCommand {
    pub unit_idx: usize,
    pub new_jid: u32,
    pub old_jid: Option<u32>,
}

impl SetUnitClassCommand {
    pub fn new(unit_idx: usize, new_jid: u32) -> Self {
        Self {
            unit_idx,
            new_jid,
            old_jid: None,
        }
    }
}

impl Command for SetUnitClassCommand {
    fn execute(&mut self, save: &mut SaveFile) -> Result<()> {
        let units = save.units()?;
        if self.unit_idx >= units.len() {
            return Err(SaveError::UnitNotFound(self.unit_idx as u32));
        }
        let u = &units[self.unit_idx];
        if self.old_jid.is_none() {
            self.old_jid = Some(u.active_class);
        }
        u.write_active_class_in_place(&mut save.container.payload, self.new_jid);
        Ok(())
    }

    fn undo(&mut self, save: &mut SaveFile) -> Result<()> {
        if let Some(old) = self.old_jid {
            let units = save.units()?;
            if self.unit_idx < units.len() {
                units[self.unit_idx].write_active_class_in_place(&mut save.container.payload, old);
            }
        }
        Ok(())
    }

    fn describe(&self) -> String {
        format!(
            "Set Unit #{} Class to {:#010x}",
            self.unit_idx, self.new_jid
        )
    }
}

/// Command to mutate unit current and maximum HP.
#[derive(Debug, Clone)]
pub struct SetUnitHpCommand {
    pub unit_idx: usize,
    pub new_hp: u32,
    pub new_max_hp: u32,
    pub old_hp: Option<u32>,
    pub old_max_hp: Option<u32>,
}

impl SetUnitHpCommand {
    pub fn new(unit_idx: usize, new_hp: u32, new_max_hp: u32) -> Self {
        Self {
            unit_idx,
            new_hp,
            new_max_hp,
            old_hp: None,
            old_max_hp: None,
        }
    }
}

impl Command for SetUnitHpCommand {
    fn execute(&mut self, save: &mut SaveFile) -> Result<()> {
        let units = save.units()?;
        if self.unit_idx >= units.len() {
            return Err(SaveError::UnitNotFound(self.unit_idx as u32));
        }
        let u = &units[self.unit_idx];
        if self.old_hp.is_none() {
            self.old_hp = Some(u.hp);
            self.old_max_hp = Some(u.max_hp);
        }
        u.write_hp_in_place(&mut save.container.payload, self.new_hp, self.new_max_hp);
        Ok(())
    }

    fn undo(&mut self, save: &mut SaveFile) -> Result<()> {
        if let (Some(old_hp), Some(old_max)) = (self.old_hp, self.old_max_hp) {
            let units = save.units()?;
            if self.unit_idx < units.len() {
                units[self.unit_idx].write_hp_in_place(
                    &mut save.container.payload,
                    old_hp,
                    old_max,
                );
            }
        }
        Ok(())
    }

    fn describe(&self) -> String {
        format!(
            "Set Unit #{} HP to {}/{}",
            self.unit_idx, self.new_hp, self.new_max_hp
        )
    }
}

/// Command to mutate game playthrough settings.
#[derive(Debug, Clone)]
pub struct SetGameSettingsCommand {
    pub new_settings: GameSettings,
    pub old_settings: Option<GameSettings>,
}

impl SetGameSettingsCommand {
    pub fn new(difficulty: u8, mode: u8, playthrough: u8) -> Self {
        Self {
            new_settings: GameSettings {
                difficulty,
                mode,
                playthrough,
            },
            old_settings: None,
        }
    }
}

impl Command for SetGameSettingsCommand {
    fn execute(&mut self, save: &mut SaveFile) -> Result<()> {
        if self.old_settings.is_none() {
            self.old_settings = save.settings();
        }
        let header = match save.block_table.get("Header") {
            Some(h) => h,
            None => return Err(SaveError::BlockNotFound("Header".to_string())),
        };
        self.new_settings
            .write_to_header(&mut save.container.payload[header.start..header.end]);
        Ok(())
    }

    fn undo(&mut self, save: &mut SaveFile) -> Result<()> {
        if let (Some(old), Some(header)) = (self.old_settings, save.block_table.get("Header")) {
            old.write_to_header(&mut save.container.payload[header.start..header.end]);
        }
        Ok(())
    }

    fn describe(&self) -> String {
        format!(
            "Set Settings: {} / {}",
            self.new_settings.difficulty_name(),
            self.new_settings.mode_name()
        )
    }
}

/// Command to mutate a convoy slot's quantity.
#[derive(Debug, Clone)]
pub struct SetConvoySlotQtyCommand {
    pub slot_idx: usize,
    pub new_qty: u16,
    pub old_slot: Option<ConvoySlot>,
}

impl SetConvoySlotQtyCommand {
    pub fn new(slot_idx: usize, new_qty: u16) -> Self {
        Self {
            slot_idx,
            new_qty,
            old_slot: None,
        }
    }
}

impl Command for SetConvoySlotQtyCommand {
    fn execute(&mut self, save: &mut SaveFile) -> Result<()> {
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
        if self.old_slot.is_none() {
            self.old_slot = Some(convoy.slots[self.slot_idx].clone());
        }

        let mut slots = convoy.slots;
        if self.new_qty == 0 {
            slots[self.slot_idx] = ConvoySlot::empty();
        } else {
            slots[self.slot_idx].qty = self.new_qty;
        }

        save.replace_convoy(&slots)
    }

    fn undo(&mut self, save: &mut SaveFile) -> Result<()> {
        if let Some(old) = &self.old_slot {
            let convoy = match save.convoy()? {
                Some(c) => c,
                None => return Err(SaveError::BlockNotFound("Transporter".to_string())),
            };
            if self.slot_idx < convoy.slots.len() {
                let mut slots = convoy.slots;
                slots[self.slot_idx] = old.clone();
                save.replace_convoy(&slots)?;
            }
        }
        Ok(())
    }

    fn describe(&self) -> String {
        format!(
            "Set Convoy Slot #{} Quantity to {}",
            self.slot_idx + 1,
            self.new_qty
        )
    }
}

/// Command to replace or clear a convoy slot.
#[derive(Debug, Clone)]
pub struct ReplaceConvoySlotCommand {
    pub slot_idx: usize,
    pub new_slot: ConvoySlot,
    pub old_slot: Option<ConvoySlot>,
}

impl ReplaceConvoySlotCommand {
    pub fn new(slot_idx: usize, new_slot: ConvoySlot) -> Self {
        Self {
            slot_idx,
            new_slot,
            old_slot: None,
        }
    }
}

impl Command for ReplaceConvoySlotCommand {
    fn execute(&mut self, save: &mut SaveFile) -> Result<()> {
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
        if self.old_slot.is_none() {
            self.old_slot = Some(convoy.slots[self.slot_idx].clone());
        }

        let mut slots = convoy.slots;
        slots[self.slot_idx] = self.new_slot.clone();
        save.replace_convoy(&slots)
    }

    fn undo(&mut self, save: &mut SaveFile) -> Result<()> {
        if let Some(old) = &self.old_slot {
            let convoy = match save.convoy()? {
                Some(c) => c,
                None => return Err(SaveError::BlockNotFound("Transporter".to_string())),
            };
            if self.slot_idx < convoy.slots.len() {
                let mut slots = convoy.slots;
                slots[self.slot_idx] = old.clone();
                save.replace_convoy(&slots)?;
            }
        }
        Ok(())
    }

    fn describe(&self) -> String {
        if self.new_slot.is_empty() {
            format!("Clear Convoy Slot #{}", self.slot_idx + 1)
        } else {
            format!("Replace Convoy Slot #{}", self.slot_idx + 1)
        }
    }
}

/// Command to repair and defragment convoy warehouse slots.
#[derive(Debug, Clone, Default)]
pub struct RepairConvoyCommand {
    pub old_slots: Option<Vec<ConvoySlot>>,
    pub repaired_count: usize,
}

impl RepairConvoyCommand {
    pub fn new() -> Self {
        Self::default()
    }
}

impl Command for RepairConvoyCommand {
    fn execute(&mut self, save: &mut SaveFile) -> Result<()> {
        let convoy = match save.convoy()? {
            Some(c) => c,
            None => return Err(SaveError::BlockNotFound("Transporter".to_string())),
        };
        if self.old_slots.is_none() {
            self.old_slots = Some(convoy.slots);
        }

        self.repaired_count = save.repair_convoy()?;
        Ok(())
    }

    fn undo(&mut self, save: &mut SaveFile) -> Result<()> {
        if let Some(old) = &self.old_slots {
            save.replace_convoy(old)?;
        }
        Ok(())
    }

    fn describe(&self) -> String {
        "Auto-Repair & Defragment Convoy".to_string()
    }
}

/// Command to set all occupied convoy slots' quantity to 99.
#[derive(Debug, Clone, Default)]
pub struct MaxAllConvoyCommand {
    pub old_slots: Option<Vec<ConvoySlot>>,
}

impl MaxAllConvoyCommand {
    pub fn new() -> Self {
        Self::default()
    }
}

impl Command for MaxAllConvoyCommand {
    fn execute(&mut self, save: &mut SaveFile) -> Result<()> {
        let convoy = match save.convoy()? {
            Some(c) => c,
            None => return Err(SaveError::BlockNotFound("Transporter".to_string())),
        };
        if self.old_slots.is_none() {
            self.old_slots = Some(convoy.slots.clone());
        }

        let mut slots = convoy.slots;
        for slot in &mut slots {
            if !slot.is_empty() {
                slot.qty = 99;
            }
        }
        save.replace_convoy(&slots)
    }

    fn undo(&mut self, save: &mut SaveFile) -> Result<()> {
        if let Some(old) = &self.old_slots {
            save.replace_convoy(old)?;
        }
        Ok(())
    }

    fn describe(&self) -> String {
        "Max All Convoy Quantities to 99x".to_string()
    }
}

/// Command to toggle or set a dynamic event flag.
#[derive(Debug, Clone)]
pub struct SetFlagCommand {
    pub hash: u32,
    pub new_value: i32,
    pub old_value: Option<i32>,
}

impl SetFlagCommand {
    pub fn new(hash: u32, new_value: i32) -> Self {
        Self {
            hash,
            new_value,
            old_value: None,
        }
    }
}

impl Command for SetFlagCommand {
    fn execute(&mut self, save: &mut SaveFile) -> Result<()> {
        if self.old_value.is_none() {
            self.old_value = Some(save.get_flag_value(self.hash).unwrap_or(0));
        }
        save.set_flag(self.hash, self.new_value)
    }

    fn undo(&mut self, save: &mut SaveFile) -> Result<()> {
        if let Some(old) = self.old_value {
            save.set_flag(self.hash, old)?;
        }
        Ok(())
    }

    fn describe(&self) -> String {
        format!("Set Flag 0x{:08X} to {}", self.hash, self.new_value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_unit_commands_describe() {
        let stats_cmd = SetUnitStatsCommand::new(0, UnitStats::all(30));
        assert_eq!(stats_cmd.describe(), "Set Unit #0 Gained Stats");

        let mastery_cmd = SetUnitMasteryCommand::new(1, 0, 2560);
        assert_eq!(mastery_cmd.describe(), "Set Unit #1 Mastery #0 EXP to 2560");

        let class_cmd = SetUnitClassCommand::new(2, 0x12345678);
        assert_eq!(class_cmd.describe(), "Set Unit #2 Class to 0x12345678");

        let hp_cmd = SetUnitHpCommand::new(3, 45, 50);
        assert_eq!(hp_cmd.describe(), "Set Unit #3 HP to 45/50");

        let convoy_qty_cmd = SetConvoySlotQtyCommand::new(5, 20);
        assert_eq!(
            convoy_qty_cmd.describe(),
            "Set Convoy Slot #6 Quantity to 20"
        );

        let replace_convoy_cmd = ReplaceConvoySlotCommand::new(0, ConvoySlot::empty());
        assert_eq!(replace_convoy_cmd.describe(), "Clear Convoy Slot #1");

        let repair_cmd = RepairConvoyCommand::new();
        assert_eq!(repair_cmd.describe(), "Auto-Repair & Defragment Convoy");

        let max_all_cmd = MaxAllConvoyCommand::new();
        assert_eq!(max_all_cmd.describe(), "Max All Convoy Quantities to 99x");

        let flag_cmd = SetFlagCommand::new(0x6153AB88, 1);
        assert_eq!(flag_cmd.describe(), "Set Flag 0x6153AB88 to 1");
    }
}
