//! CQRS Mutation Commands with transactional Memento undo/redo capabilities.

use crate::domain::{GameSettings, SaveFile, UnitStats};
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
