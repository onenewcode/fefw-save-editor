//! Batch Multi-Slot Manager and Propagation Controller (TASK-3.8.1, TASK-3.8.2).
//!
//! Enables cross-slot comparison matrix and selective bulk synchronization of currencies,
//! playthrough rules, convoy inventory, and character builds across save slots.

use serde::{Deserialize, Serialize};

use crate::domain::SaveFile;
use crate::domain::economy::{EconomyAggregate, GameSettings};
use crate::domain::unit::UnitAggregate;
use crate::error::{Result, SaveError};

/// Summary row comparing a save slot in the Multi-Slot Matrix.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SlotMatrixRow {
    pub slot_name: String,
    pub path: String,
    pub unit_count: usize,
    pub gold: u32,
    pub renown: u32,
    pub karma_shards: u32,
    pub difficulty: String,
    pub mode: String,
    pub playthrough: u8,
}

impl SlotMatrixRow {
    pub fn from_save(slot_name: &str, save: &SaveFile) -> Self {
        let eco = save.economy().ok().flatten().unwrap_or(EconomyAggregate {
            user_data_start: 0,
            gold: 0,
            renown: 0,
            karma_shards: 0,
        });
        let st = save.settings().unwrap_or(GameSettings {
            playthrough: 1,
            difficulty: 0,
            mode: 0,
        });
        let units = save.units().unwrap_or_default();

        Self {
            slot_name: slot_name.to_string(),
            path: save
                .container
                .path
                .as_ref()
                .map(|p| p.display().to_string())
                .unwrap_or_default(),
            unit_count: units.len(),
            gold: eco.gold,
            renown: eco.renown,
            karma_shards: eco.karma_shards,
            difficulty: st.difficulty_name().to_string(),
            mode: st.mode_name().to_string(),
            playthrough: st.playthrough,
        }
    }
}

/// Batch Propagator: syncs specific game domains selectively across multiple target save files.
pub struct BatchPropagator;

impl BatchPropagator {
    /// Sync gold across multiple save files in-place.
    pub fn sync_gold(targets: &mut [&mut SaveFile], gold: u32) -> Result<()> {
        for save in targets.iter_mut() {
            let mut eco = match save.economy()? {
                Some(e) => e,
                None => continue,
            };
            eco.write_gold_in_place(&mut save.container.payload, gold);
        }
        Ok(())
    }

    /// Sync currencies (Gold, Renown, Karma Shards) across multiple save files in-place.
    pub fn sync_currencies(
        targets: &mut [&mut SaveFile],
        gold: u32,
        renown: u32,
        karma_shards: u32,
    ) -> Result<()> {
        for save in targets.iter_mut() {
            let mut eco = match save.economy()? {
                Some(e) => e,
                None => continue,
            };
            eco.write_gold_in_place(&mut save.container.payload, gold);
            eco.write_currencies_in_place(&mut save.container.payload, renown, karma_shards);
        }
        Ok(())
    }

    /// Sync campaign difficulty and mode across multiple save files in-place.
    pub fn sync_settings(targets: &mut [&mut SaveFile], settings: GameSettings) -> Result<()> {
        for save in targets.iter_mut() {
            let header = match save.block_table.get("Header") {
                Some(h) => h,
                None => continue,
            };
            settings.write_to_header(&mut save.container.payload[header.start..header.end]);
        }
        Ok(())
    }

    /// Propagate Convoy warehouse contents from source save to all target save files.
    pub fn sync_convoy(source: &SaveFile, targets: &mut [&mut SaveFile]) -> Result<usize> {
        let source_convoy = match source.convoy()? {
            Some(c) => c,
            None => return Err(SaveError::BlockNotFound("Transporter".to_string())),
        };
        let mut updated = 0;
        for target in targets.iter_mut() {
            target.replace_convoy(&source_convoy.slots)?;
            updated += 1;
        }

        Ok(updated)
    }

    /// Copy a unit build from a source unit into target saves at given index.
    pub fn sync_unit(
        source_unit: &UnitAggregate,
        targets: &mut [&mut SaveFile],
        target_unit_idx: usize,
    ) -> Result<()> {
        let preset = crate::domain::preset::UnitPreset::from_unit(source_unit, "BatchSync", "Sync");
        for target in targets.iter_mut() {
            let _ = preset.apply(target, target_unit_idx);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_slot_matrix_row_and_sync() {
        let mut p1 = vec![0u8; 72];
        let table_offset = 64;
        let v = crate::infra::pointer::encode_ptr(table_offset, 1);
        crate::infra::endian::write_u32_le(&mut p1[0..4], v);

        let user_data_hash = crate::infra::hash::fnv1_32(b"GameUserData");
        crate::infra::endian::write_u32_le(&mut p1[table_offset..table_offset + 4], user_data_hash);
        crate::infra::endian::write_u32_le(
            &mut p1[table_offset + 4..table_offset + 8],
            crate::infra::pointer::encode_ptr(4, 0),
        );
        crate::infra::endian::write_u32_le(&mut p1[4..8], crate::infra::pointer::encode_ptr(64, 0));
        p1[8] = 23; // GameUserData body tag 23

        let mut save1 = SaveFile::from_payload(p1.clone()).expect("save1");
        let mut save2 = SaveFile::from_payload(p1).expect("save2");

        let row1 = SlotMatrixRow::from_save("Auto", &save1);
        assert_eq!(row1.slot_name, "Auto");
        assert_eq!(row1.gold, 0);

        let mut targets = [&mut save1, &mut save2];
        BatchPropagator::sync_gold(&mut targets, 777_777).expect("sync_gold");

        assert_eq!(targets[0].economy().unwrap().unwrap().gold, 777_777);
        assert_eq!(targets[1].economy().unwrap().unwrap().gold, 777_777);
    }
}
