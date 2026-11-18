//! CQRS Mutation Commands with transactional Memento undo/redo capabilities.

use crate::domain::{CarriedItem, ConvoySlot, GameSettings, SaveFile, UnitStats};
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
        let old_gold = save.set_gold(self.new_gold)?;
        if self.old_gold.is_none() {
            self.old_gold = Some(old_gold);
        }
        Ok(())
    }

    fn undo(&mut self, save: &mut SaveFile) -> Result<()> {
        if let Some(old) = self.old_gold {
            save.set_gold(old)?;
        }
        Ok(())
    }

    fn describe(&self) -> String {
        format!("Set Gold to {}", self.new_gold)
    }
}

/// Command to mutate player renown.
#[derive(Debug, Clone)]
pub struct SetRenownCommand {
    pub new_renown: u32,
    pub old_renown: Option<u32>,
}

impl SetRenownCommand {
    pub fn new(new_renown: u32) -> Self {
        Self {
            new_renown,
            old_renown: None,
        }
    }
}

impl Command for SetRenownCommand {
    fn execute(&mut self, save: &mut SaveFile) -> Result<()> {
        let mut eco = match save.economy()? {
            Some(e) => e,
            None => return Err(SaveError::BlockNotFound("GameUserData".to_string())),
        };
        if self.old_renown.is_none() {
            self.old_renown = Some(eco.renown);
        }
        eco.write_renown_in_place(&mut save.container.payload, self.new_renown);
        Ok(())
    }

    fn undo(&mut self, save: &mut SaveFile) -> Result<()> {
        if let Some(old) = self.old_renown {
            let mut eco = match save.economy()? {
                Some(e) => e,
                None => return Err(SaveError::BlockNotFound("GameUserData".to_string())),
            };
            eco.write_renown_in_place(&mut save.container.payload, old);
        }
        Ok(())
    }

    fn describe(&self) -> String {
        format!("Set Renown to {}", self.new_renown)
    }
}

/// Command to mutate player karma shards.
#[derive(Debug, Clone)]
pub struct SetKarmaCommand {
    pub new_karma: u32,
    pub old_karma: Option<u32>,
}

impl SetKarmaCommand {
    pub fn new(new_karma: u32) -> Self {
        Self {
            new_karma,
            old_karma: None,
        }
    }
}

impl Command for SetKarmaCommand {
    fn execute(&mut self, save: &mut SaveFile) -> Result<()> {
        let mut eco = match save.economy()? {
            Some(e) => e,
            None => return Err(SaveError::BlockNotFound("GameUserData".to_string())),
        };
        if self.old_karma.is_none() {
            self.old_karma = Some(eco.karma_shards);
        }
        eco.write_karma_in_place(&mut save.container.payload, self.new_karma);
        Ok(())
    }

    fn undo(&mut self, save: &mut SaveFile) -> Result<()> {
        if let Some(old) = self.old_karma {
            let mut eco = match save.economy()? {
                Some(e) => e,
                None => return Err(SaveError::BlockNotFound("GameUserData".to_string())),
            };
            eco.write_karma_in_place(&mut save.container.payload, old);
        }
        Ok(())
    }

    fn describe(&self) -> String {
        format!("Set Karma Shards to {}", self.new_karma)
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
        let u = save.unit_at(self.unit_idx)?;
        if self.old_level.is_none() {
            self.old_level = Some(u.level);
            self.old_exp = Some(u.exp);
        }
        u.write_level_exp_in_place(&mut save.container.payload, self.new_level, self.new_exp);
        Ok(())
    }

    fn undo(&mut self, save: &mut SaveFile) -> Result<()> {
        if let (Some(old_lvl), Some(old_e)) = (self.old_level, self.old_exp) {
            let u = save.unit_at(self.unit_idx)?;
            u.write_level_exp_in_place(&mut save.container.payload, old_lvl, old_e);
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
        let u = save.unit_at(self.unit_idx)?;
        if self.old_stats.is_none() {
            self.old_stats = Some(u.stats);
        }
        u.write_stats_in_place(&mut save.container.payload, self.new_stats);
        Ok(())
    }

    fn undo(&mut self, save: &mut SaveFile) -> Result<()> {
        if let Some(old) = self.old_stats {
            let u = save.unit_at(self.unit_idx)?;
            u.write_stats_in_place(&mut save.container.payload, old);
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
        let u = save.unit_at(self.unit_idx)?;
        let Some(mastery) = u.masteries.get(self.entry_idx) else {
            return Err(SaveError::Corrupted(format!(
                "Mastery index {} exceeds unit mastery count {}",
                self.entry_idx,
                u.masteries.len()
            )));
        };
        if self.old_exp.is_none() {
            self.old_exp = Some(mastery.exp);
        }
        u.write_mastery_exp_in_place(&mut save.container.payload, self.entry_idx, self.new_exp);
        Ok(())
    }

    fn undo(&mut self, save: &mut SaveFile) -> Result<()> {
        if let Some(old) = self.old_exp {
            let u = save.unit_at(self.unit_idx)?;
            if self.entry_idx >= u.masteries.len() {
                return Err(SaveError::Corrupted(format!(
                    "Mastery index {} exceeds unit mastery count {}",
                    self.entry_idx,
                    u.masteries.len()
                )));
            }
            u.write_mastery_exp_in_place(&mut save.container.payload, self.entry_idx, old);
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

/// Command to replace a unit's carried-items section, adding or removing entries.
#[derive(Debug, Clone)]
pub struct SetUnitItemsCommand {
    pub unit_idx: usize,
    pub items: Vec<CarriedItem>,
    old_items: Option<Vec<CarriedItem>>,
}

impl SetUnitItemsCommand {
    pub fn new(unit_idx: usize, items: Vec<CarriedItem>) -> Self {
        Self {
            unit_idx,
            items,
            old_items: None,
        }
    }
}

impl Command for SetUnitItemsCommand {
    fn execute(&mut self, save: &mut SaveFile) -> Result<()> {
        if self.old_items.is_none() {
            self.old_items = Some(save.unit_at(self.unit_idx)?.items);
        }
        save.write_carried_items(self.unit_idx, &self.items)
    }

    fn undo(&mut self, save: &mut SaveFile) -> Result<()> {
        if let Some(old) = self.old_items.clone() {
            save.write_carried_items(self.unit_idx, &old)?;
        }
        Ok(())
    }

    fn describe(&self) -> String {
        format!(
            "Set Unit #{} carried items to {} entries",
            self.unit_idx,
            self.items.len()
        )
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
    old_entries: Option<Vec<u32>>,
}

impl SetUnitSkillListCommand {
    pub fn new(unit_idx: usize, list_idx: usize, entries: Vec<u32>) -> Self {
        Self {
            unit_idx,
            list_idx,
            entries,
            old_entries: None,
        }
    }
}

impl Command for SetUnitSkillListCommand {
    fn execute(&mut self, save: &mut SaveFile) -> Result<()> {
        if self.old_entries.is_none() {
            let unit = save.unit_at(self.unit_idx)?;
            self.old_entries = unit.skill_lists.get(self.list_idx).cloned();
        }
        save.write_skill_list(self.unit_idx, self.list_idx, &self.entries)
    }

    fn undo(&mut self, save: &mut SaveFile) -> Result<()> {
        if let Some(old) = self.old_entries.clone() {
            save.write_skill_list(self.unit_idx, self.list_idx, &old)?;
        }
        Ok(())
    }

    fn describe(&self) -> String {
        format!(
            "Set Unit #{} Skill list {} to {} entries",
            self.unit_idx,
            self.list_idx,
            self.entries.len()
        )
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
    pub old_skill_id: Option<u32>,
}

impl SetUnitSkillCommand {
    pub fn new(unit_idx: usize, list_idx: usize, entry_idx: usize, new_skill_id: u32) -> Self {
        Self {
            unit_idx,
            list_idx,
            entry_idx,
            new_skill_id,
            old_skill_id: None,
        }
    }
}

impl Command for SetUnitSkillCommand {
    fn execute(&mut self, save: &mut SaveFile) -> Result<()> {
        let unit = save.unit_at(self.unit_idx)?;
        if self.old_skill_id.is_none() {
            let current = unit
                .skill_lists
                .get(self.list_idx)
                .and_then(|list| list.get(self.entry_idx))
                .copied()
                .ok_or_else(|| {
                    SaveError::Corrupted(format!(
                        "skill entry {} of list {} does not exist",
                        self.entry_idx, self.list_idx
                    ))
                })?;
            self.old_skill_id = Some(current);
        }
        unit.write_skill_in_place(
            &mut save.container.payload,
            self.list_idx,
            self.entry_idx,
            self.new_skill_id,
        )
    }

    fn undo(&mut self, save: &mut SaveFile) -> Result<()> {
        if let Some(old) = self.old_skill_id {
            let unit = save.unit_at(self.unit_idx)?;
            unit.write_skill_in_place(
                &mut save.container.payload,
                self.list_idx,
                self.entry_idx,
                old,
            )?;
        }
        Ok(())
    }

    fn describe(&self) -> String {
        format!(
            "Set Unit #{} Skill list {} Entry {} to 0x{:08X}",
            self.unit_idx, self.list_idx, self.entry_idx, self.new_skill_id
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
        let u = save.unit_at(self.unit_idx)?;
        if self.old_jid.is_none() {
            self.old_jid = Some(u.active_class);
        }
        u.write_active_class_in_place(&mut save.container.payload, self.new_jid);
        Ok(())
    }

    fn undo(&mut self, save: &mut SaveFile) -> Result<()> {
        if let Some(old) = self.old_jid {
            let u = save.unit_at(self.unit_idx)?;
            u.write_active_class_in_place(&mut save.container.payload, old);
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
        let u = save.unit_at(self.unit_idx)?;
        if self.old_hp.is_none() {
            self.old_hp = Some(u.hp);
            self.old_max_hp = Some(u.max_hp);
        }
        u.write_hp_in_place(&mut save.container.payload, self.new_hp, self.new_max_hp);
        Ok(())
    }

    fn undo(&mut self, save: &mut SaveFile) -> Result<()> {
        if let (Some(old_hp), Some(old_max)) = (self.old_hp, self.old_max_hp) {
            let u = save.unit_at(self.unit_idx)?;
            u.write_hp_in_place(&mut save.container.payload, old_hp, old_max);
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
        save.set_settings(self.new_settings)
    }

    fn undo(&mut self, save: &mut SaveFile) -> Result<()> {
        if let Some(old) = self.old_settings {
            save.set_settings(old)?;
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
            let mut slots = convoy.slots;
            let slot_count = slots.len();
            let slot = slots.get_mut(self.slot_idx).ok_or_else(|| {
                SaveError::Corrupted(format!(
                    "Slot index {} exceeds convoy length {}",
                    self.slot_idx, slot_count
                ))
            })?;
            *slot = old.clone();
            save.replace_convoy(&slots)?;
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
            let mut slots = convoy.slots;
            let slot_count = slots.len();
            let slot = slots.get_mut(self.slot_idx).ok_or_else(|| {
                SaveError::Corrupted(format!(
                    "Slot index {} exceeds convoy length {}",
                    self.slot_idx, slot_count
                ))
            })?;
            *slot = old.clone();
            save.replace_convoy(&slots)?;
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

/// Command to mutate a single support pair's affinity points.
#[derive(Debug, Clone)]
pub struct SetSupportPairPointsCommand {
    pub pair_hash: u32,
    pub new_points: u32,
    pub old_points: Option<u32>,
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
            new_points: new_points.min(crate::domain::MAX_SUPPORT_POINTS),
            old_points: None,
            known_hashes,
        }
    }
}

impl Command for SetSupportPairPointsCommand {
    fn execute(&mut self, save: &mut SaveFile) -> Result<()> {
        let mut matrix = match save.supports(&self.known_hashes) {
            Some(m) => m,
            None => return Err(SaveError::BlockNotFound("SupportMatrix".to_string())),
        };
        if self.old_points.is_none() {
            self.old_points = matrix.entries.get(&self.pair_hash).map(|e| e.points);
        }
        if !matrix.set_points_in_place(&mut save.container.payload, self.pair_hash, self.new_points)
        {
            return Err(SaveError::Corrupted(format!(
                "Failed to write support points for pair 0x{:08X}",
                self.pair_hash
            )));
        }
        Ok(())
    }

    fn undo(&mut self, save: &mut SaveFile) -> Result<()> {
        if let Some(old) = self.old_points {
            let mut matrix = match save.supports(&self.known_hashes) {
                Some(m) => m,
                None => return Err(SaveError::BlockNotFound("SupportMatrix".to_string())),
            };
            if !matrix.set_points_in_place(&mut save.container.payload, self.pair_hash, old) {
                return Err(SaveError::Corrupted(format!(
                    "Failed to restore support points for pair 0x{:08X}",
                    self.pair_hash
                )));
            }
        }
        Ok(())
    }

    fn describe(&self) -> String {
        format!(
            "Set Support Pair 0x{:08X} Points to {}",
            self.pair_hash, self.new_points
        )
    }
}

/// Command to set all support pairs' affinity points (e.g. max 3200 pts).
#[derive(Debug, Clone)]
pub struct BatchSetSupportPointsCommand {
    pub points: u32,
    pub old_points: Option<std::collections::HashMap<u32, u32>>,
    pub known_hashes: std::collections::HashSet<u32>,
}

impl BatchSetSupportPointsCommand {
    pub fn new(points: u32, known_hashes: std::collections::HashSet<u32>) -> Self {
        Self {
            points: points.min(crate::domain::MAX_SUPPORT_POINTS),
            old_points: None,
            known_hashes,
        }
    }
}

impl Command for BatchSetSupportPointsCommand {
    fn execute(&mut self, save: &mut SaveFile) -> Result<()> {
        let matrix = match save.supports(&self.known_hashes) {
            Some(m) => m,
            None => return Err(SaveError::BlockNotFound("SupportMatrix".to_string())),
        };
        for &pair_hash in self.known_hashes.iter() {
            let Some(entry) = matrix.entries.get(&pair_hash) else {
                return Err(SaveError::Corrupted(format!(
                    "Failed to write support points for pair 0x{:08X}",
                    pair_hash
                )));
            };
            let points_end = entry.offset.checked_add(8).ok_or_else(|| {
                SaveError::Corrupted("Support points offset overflows usize".to_string())
            })?;
            if points_end > save.container.payload.len() {
                return Err(SaveError::PayloadTooShort(
                    save.container.payload.len(),
                    points_end,
                ));
            }
        }
        if self.old_points.is_none() {
            let old: std::collections::HashMap<u32, u32> =
                matrix.entries.iter().map(|(&h, e)| (h, e.points)).collect();
            self.old_points = Some(old);
        }
        let mut matrix = matrix;
        for &pair_hash in self.known_hashes.iter() {
            matrix.set_points_in_place(&mut save.container.payload, pair_hash, self.points);
        }
        Ok(())
    }

    fn undo(&mut self, save: &mut SaveFile) -> Result<()> {
        if let Some(old_map) = &self.old_points {
            let matrix = match save.supports(&self.known_hashes) {
                Some(m) => m,
                None => return Err(SaveError::BlockNotFound("SupportMatrix".to_string())),
            };
            for &pair_hash in old_map.keys() {
                let Some(entry) = matrix.entries.get(&pair_hash) else {
                    return Err(SaveError::Corrupted(format!(
                        "Failed to restore support points for pair 0x{:08X}",
                        pair_hash
                    )));
                };
                let points_end = entry.offset.checked_add(8).ok_or_else(|| {
                    SaveError::Corrupted("Support points offset overflows usize".to_string())
                })?;
                if points_end > save.container.payload.len() {
                    return Err(SaveError::PayloadTooShort(
                        save.container.payload.len(),
                        points_end,
                    ));
                }
            }
            let mut matrix = matrix;
            for (&pair_hash, &old_p) in old_map {
                matrix.set_points_in_place(&mut save.container.payload, pair_hash, old_p);
            }
        }
        Ok(())
    }

    fn describe(&self) -> String {
        format!("Max All Support Pairs Points to {}", self.points)
    }
}

/// Command to unlock all support conversation flags (C, B, A, S).
#[derive(Debug, Clone)]
pub struct BatchUnlockSupportConversationsCommand {
    pub flag_hashes: Vec<u32>,
    pub old_flag_values: Option<std::collections::HashMap<u32, i32>>,
}

impl BatchUnlockSupportConversationsCommand {
    pub fn new(flag_hashes: Vec<u32>) -> Self {
        Self {
            flag_hashes,
            old_flag_values: None,
        }
    }
}

impl Command for BatchUnlockSupportConversationsCommand {
    fn execute(&mut self, save: &mut SaveFile) -> Result<()> {
        if self.flag_hashes.is_empty() {
            return Ok(());
        }
        if self.old_flag_values.is_none() {
            let mut old = std::collections::HashMap::with_capacity(self.flag_hashes.len());
            for &h in &self.flag_hashes {
                old.insert(h, save.get_flag_value(h).unwrap_or(0));
            }
            self.old_flag_values = Some(old);
        }
        let mut staged = save.clone();
        for &h in &self.flag_hashes {
            staged.set_flag(h, 1)?;
        }
        *save = staged;
        Ok(())
    }

    fn undo(&mut self, save: &mut SaveFile) -> Result<()> {
        let Some(old) = &self.old_flag_values else {
            return Ok(());
        };
        if old.is_empty() {
            return Ok(());
        }
        let mut staged = save.clone();
        for (&h, &prev_val) in old {
            staged.set_flag(h, prev_val)?;
        }
        *save = staged;
        Ok(())
    }

    fn describe(&self) -> String {
        "Unlock All Support Conversations (C/B/A/S)".to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::infra::endian::{write_u16_le, write_u32_le};
    use crate::infra::hash::fnv1_32;
    use crate::infra::pointer::encode_ptr;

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

        let renown_cmd = SetRenownCommand::new(500_000);
        assert_eq!(renown_cmd.describe(), "Set Renown to 500000");

        let karma_cmd = SetKarmaCommand::new(100_000);
        assert_eq!(karma_cmd.describe(), "Set Karma Shards to 100000");

        let mut known = std::collections::HashSet::new();
        known.insert(0x1234);
        let sup_cmd = SetSupportPairPointsCommand::new(0x1234, 3200, known.clone());
        assert_eq!(
            sup_cmd.describe(),
            "Set Support Pair 0x00001234 Points to 3200"
        );

        let batch_sup_cmd = BatchSetSupportPointsCommand::new(3200, known);
        assert_eq!(
            batch_sup_cmd.describe(),
            "Max All Support Pairs Points to 3200"
        );

        let unlock_cmd = BatchUnlockSupportConversationsCommand::new(vec![0xAAAA, 0xBBBB]);
        assert_eq!(
            unlock_cmd.describe(),
            "Unlock All Support Conversations (C/B/A/S)"
        );
    }

    fn save_without_flag_maps() -> SaveFile {
        let mut payload = vec![0u8; 72];
        let table_offset = 64;
        write_u32_le(&mut payload[0..4], encode_ptr(table_offset, 1));
        write_u32_le(
            &mut payload[table_offset..table_offset + 4],
            fnv1_32(b"GameUserData"),
        );
        write_u32_le(
            &mut payload[table_offset + 4..table_offset + 8],
            encode_ptr(4, 0),
        );
        write_u32_le(&mut payload[4..8], encode_ptr(64, 0));
        payload[8] = 23;
        SaveFile::from_payload(payload).expect("create save")
    }

    #[test]
    fn test_batch_unlock_propagates_missing_flag_map() {
        let mut save = save_without_flag_maps();
        let payload_before = save.container().payload.clone();
        let mut command = BatchUnlockSupportConversationsCommand::new(vec![0xAAAA]);
        assert!(command.execute(&mut save).is_err());
        assert_eq!(save.container().payload, payload_before);
    }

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
    fn test_mastery_command_execute_and_undo_reject_unknown_entry() {
        let mut save = minimal_unit_save();
        let mut command = SetUnitMasteryCommand::new(0, 0, 2560);
        assert!(command.execute(&mut save).is_err());
        assert_eq!(command.old_exp, None);
        command.old_exp = Some(0);
        assert!(command.undo(&mut save).is_err());
    }

    fn support_matrix_save() -> (SaveFile, std::collections::HashSet<u32>) {
        let table_offset = 0x3F8;
        let user_start = 4;
        let user_end = table_offset;
        let mut payload = vec![0u8; table_offset + 16];
        let mut known = std::collections::HashSet::new();
        for index in 0..40 {
            known.insert(0x1000 + index);
        }

        write_u32_le(&mut payload[0..4], encode_ptr(table_offset, 2));
        write_u32_le(
            &mut payload[user_start..user_start + 4],
            encode_ptr(user_end, 0),
        );
        write_u32_le(
            &mut payload[table_offset..table_offset + 4],
            fnv1_32(b"Header"),
        );
        write_u32_le(
            &mut payload[table_offset + 4..table_offset + 8],
            encode_ptr(user_start, 0),
        );
        write_u32_le(
            &mut payload[table_offset + 8..table_offset + 12],
            fnv1_32(b"GameUserData"),
        );
        write_u32_le(
            &mut payload[table_offset + 12..table_offset + 16],
            encode_ptr(user_start, 0),
        );
        for (index, &hash) in known.iter().enumerate() {
            let offset = user_start + 12 + index * 12;
            write_u32_le(&mut payload[offset..offset + 4], hash);
            write_u32_le(&mut payload[offset + 4..offset + 8], 100);
        }

        let save = SaveFile::from_payload(payload).expect("create support matrix save");
        (save, known)
    }

    #[test]
    fn test_batch_support_points_propagates_missing_entry() {
        let (mut save, mut known) = support_matrix_save();
        let payload_before = save.container().payload.clone();
        known.insert(0x9000);
        let mut command = BatchSetSupportPointsCommand::new(3200, known.clone());
        assert!(command.execute(&mut save).is_err());
        assert_eq!(save.container().payload, payload_before);
        command.old_points = Some(known.iter().map(|&hash| (hash, 100)).collect());
        assert!(command.undo(&mut save).is_err());
    }
}
