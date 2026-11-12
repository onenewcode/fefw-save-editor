//! High-level SaveFile orchestrator binding Container, AST BlockTable, and Domain Models.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use crate::infra::endian::{read_u16_le, write_u16_le, write_u32_le};

use super::convoy::ConvoyAggregate;
use super::economy::{EconomyAggregate, GameSettings};
use super::flag_registry::FlagRegistryAggregate;
use super::support_matrix::SupportMatrixAggregate;
use super::unit::UnitAggregate;
use crate::error::{Result, SaveError};
use crate::infra::ast::{BlockTable, SaveTree};
use crate::infra::container::SaveContainer;
use crate::infra::splice::{copy_object, splice};

/// Top-level Domain Aggregate representing an open save file slot.
#[derive(Debug, Clone)]
pub struct SaveFile {
    pub container: SaveContainer,
    pub block_table: BlockTable,
    pub tree: SaveTree,
}

impl SaveFile {
    /// Load and fully parse a save file from disk.
    pub fn from_file(path: impl AsRef<Path>) -> Result<Self> {
        let container = SaveContainer::from_file(path)?;
        let block_table = BlockTable::parse(&container.payload)?;
        let tree = SaveTree::read(&container.payload)?;

        Ok(Self {
            container,
            block_table,
            tree,
        })
    }

    /// Load from raw container bytes.
    pub fn from_bytes(raw: Vec<u8>, path: Option<PathBuf>) -> Result<Self> {
        let container = SaveContainer::from_bytes(raw, path)?;
        let block_table = BlockTable::parse(&container.payload)?;
        let tree = SaveTree::read(&container.payload)?;

        Ok(Self {
            container,
            block_table,
            tree,
        })
    }

    /// Create from standalone decompressed payload (e.g. for testing).
    pub fn from_payload(payload: Vec<u8>) -> Result<Self> {
        // Construct a minimal dummy container around the payload
        let mut raw = vec![0u8; 0x124];
        write_u32_le(&mut raw[0x000..0x004], crate::infra::container::MAGIC);
        write_u32_le(
            &mut raw[0x004..0x008],
            crate::infra::container::HDR_FNV_LEN as u32,
        );
        let compressed = zstd::encode_all(payload.as_slice(), 3)
            .map_err(|e| SaveError::CompressionError(e.to_string()))?;
        raw.extend_from_slice(&compressed);

        let container = SaveContainer {
            raw,
            zstd_offset: 0x124,
            payload,
            path: None,
        };
        let block_table = BlockTable::parse(&container.payload)?;
        let tree = SaveTree::read(&container.payload)?;

        Ok(Self {
            container,
            block_table,
            tree,
        })
    }

    /// Parse and return all character units present in the UnitPool block.
    pub fn units(&self) -> Result<Vec<UnitAggregate>> {
        let pool = match self.block_table.get("UnitPool") {
            Some(b) => b,
            None => return Ok(Vec::new()),
        };

        let p = &self.container.payload;
        if pool.start + 8 > pool.end {
            return Ok(Vec::new());
        }

        let count = read_u16_le(&p[pool.start + 6..pool.start + 8]) as usize;
        let mut out = Vec::with_capacity(count);
        let mut at = pool.start + 8;

        for _ in 0..count {
            if at >= pool.end {
                break;
            }
            let u = UnitAggregate::parse(p, at)?;
            let next_at = u.end;
            out.push(u);
            if next_at <= at {
                break;
            }
            at = next_at;
        }

        Ok(out)
    }

    /// Parse and return the Convoy storage inventory if present in Transporter.
    pub fn convoy(&self) -> Result<Option<ConvoyAggregate>> {
        let transporter = match self.block_table.get("Transporter") {
            Some(b) => b,
            None => return Ok(None),
        };

        for n in &self.tree.nodes {
            if transporter.start <= n.start
                && n.end <= transporter.end
                && crate::infra::ast::is_convoy(&self.container.payload, n.start, n.end)
            {
                let convoy = ConvoyAggregate::parse(&self.container.payload, n.start)?;
                return Ok(Some(convoy));
            }
        }

        Ok(None)
    }

    /// Repair and salvage corrupted or misaligned convoy warehouse slots.
    pub fn repair_convoy(&mut self) -> Result<usize> {
        let node_info = self
            .tree
            .nodes
            .iter()
            .find(|n| {
                n.leaf && crate::infra::ast::is_convoy(&self.container.payload, n.start, n.end)
            })
            .map(|n| (n.start, n.end));

        if let Some((start, _end)) = node_info {
            let repaired_slots =
                ConvoyAggregate::salvage_and_repair(&self.container.payload, start, None)?;
            let count = repaired_slots.len();
            self.replace_convoy(&repaired_slots)?;
            Ok(count)
        } else {
            Err(SaveError::BlockNotFound("Transporter".to_string()))
        }
    }

    /// Replace the convoy node body with a normalized slot list, relocating every AST
    /// pointer and re-parsing the resulting payload.
    pub fn replace_convoy(&mut self, slots: &[super::convoy::ConvoySlot]) -> Result<()> {
        if slots.len() > crate::domain::convoy::CONVOY_CAPACITY {
            return Err(SaveError::Corrupted(format!(
                "Convoy has {} slots, capacity is {}",
                slots.len(),
                crate::domain::convoy::CONVOY_CAPACITY
            )));
        }

        let (start, end) = self
            .tree
            .nodes
            .iter()
            .find(|n| {
                n.leaf && crate::infra::ast::is_convoy(&self.container.payload, n.start, n.end)
            })
            .map(|n| (n.start, n.end))
            .ok_or_else(|| SaveError::BlockNotFound("Transporter".to_string()))?;

        let convoy = ConvoyAggregate {
            start,
            end,
            slots: slots.to_vec(),
        };
        let mut body = convoy.serialize_body();
        while !body.len().is_multiple_of(4) {
            body.push(0);
        }

        let owner = self.tree.node_at(start).unwrap_or(0);
        let new_payload = crate::infra::splice::splice(
            &self.tree,
            &self.container.payload,
            owner,
            start + 4,
            end - start - 4,
            &body,
        )?;

        self.container.payload = new_payload;
        self.tree = SaveTree::read(&self.container.payload)?;
        self.block_table = BlockTable::parse(&self.container.payload)?;
        Ok(())
    }

    /// Parse economy (Gold, Renown, Karma) from GameUserData.
    pub fn economy(&self) -> Result<Option<EconomyAggregate>> {
        let user_data = match self.block_table.get("GameUserData") {
            Some(b) => b,
            None => return Ok(None),
        };

        let eco = EconomyAggregate::parse(&self.container.payload, user_data.start)?;
        Ok(Some(eco))
    }

    /// Parse game settings (playthrough, difficulty, mode) from Header.
    pub fn settings(&self) -> Option<GameSettings> {
        let header = self.block_table.get("Header")?;
        let slice = &self.container.payload[header.start..header.end];
        GameSettings::parse_from_header(slice)
    }

    /// Locate and return the support points matrix in GameUserData.
    pub fn supports(&self, known_hashes: &HashSet<u32>) -> Option<SupportMatrixAggregate> {
        let user_data = self.block_table.get("GameUserData")?;
        SupportMatrixAggregate::scan_table(
            &self.container.payload,
            user_data.start,
            user_data.end,
            known_hashes,
        )
    }

    /// Parse all dynamic flag maps in GameUserData.
    pub fn flags(&self) -> FlagRegistryAggregate {
        let user_data = match self.block_table.get("GameUserData") {
            Some(b) => b,
            None => return FlagRegistryAggregate::default(),
        };

        FlagRegistryAggregate::scan(&self.container.payload, user_data.start, user_data.end)
    }

    /// Clones a unit from another save file (or current save) into this save's UnitPool.
    ///
    /// If `replace_idx` is `Some(i)`, overwrites the unit at that index.
    /// Otherwise, appends the new unit to the end of the pool and increments the count.
    pub fn copy_unit_from(
        &mut self,
        src_file: &SaveFile,
        src_unit: &UnitAggregate,
        replace_idx: Option<usize>,
    ) -> Result<()> {
        let src_node_idx = match src_file.tree.node_at(src_unit.start) {
            Some(i) => i,
            None => {
                return Err(SaveError::Corrupted(
                    "Source unit is not a top-level node".to_string(),
                ));
            }
        };

        let pool = match self.block_table.get("UnitPool") {
            Some(p) => p.clone(),
            None => return Err(SaveError::BlockNotFound("UnitPool".to_string())),
        };

        let owner_idx = match self.tree.node_at(pool.start) {
            Some(o) => o,
            None => {
                return Err(SaveError::Corrupted(
                    "UnitPool node not found in tree".to_string(),
                ));
            }
        };

        let units = self.units()?;
        let (at, length) = match replace_idx {
            Some(rep) => {
                if rep >= units.len() {
                    return Err(SaveError::UnitNotFound(rep as u32));
                }
                (units[rep].start, units[rep].end - units[rep].start)
            }
            None => {
                let at_pos = if let Some(last) = units.last() {
                    last.end
                } else {
                    pool.start + 8
                };
                (at_pos, 0)
            }
        };

        let unit_bytes = copy_object(
            &src_file.tree,
            &src_file.container.payload,
            src_node_idx,
            at,
        )?;
        let mut new_payload = splice(
            &self.tree,
            &self.container.payload,
            owner_idx,
            at,
            length,
            &unit_bytes,
        )?;

        // Update unit count in header if appended
        if replace_idx.is_none() {
            let new_count = (units.len() + 1) as u16;
            write_u16_le(&mut new_payload[pool.start + 6..pool.start + 8], new_count);
        }

        // Re-parse tree and block table
        self.block_table = BlockTable::parse(&new_payload)?;
        self.tree = SaveTree::read(&new_payload)?;
        self.container.payload = new_payload;

        Ok(())
    }

    /// Synthesizes a new character unit from an existing template (AC-MUT-17).
    ///
    /// Clones the template, then zeroes gained stats, sets level 1, EXP 0, and updates PID and class.
    pub fn new_unit(&mut self, template_idx: usize, pid: u32, class_jid: u32) -> Result<()> {
        let units = self.units()?;
        if template_idx >= units.len() {
            return Err(SaveError::UnitNotFound(template_idx as u32));
        }
        let tmpl = units[template_idx].clone();
        let current_file = self.clone();
        self.copy_unit_from(&current_file, &tmpl, None)?;

        let updated_units = self.units()?;
        if let Some(new_u) = updated_units.last() {
            let p = &mut self.container.payload;
            new_u.write_person_id_in_place(p, pid);
            new_u.write_active_class_in_place(p, class_jid);
            new_u.write_stats_in_place(p, crate::domain::unit::UnitStats::default());
            new_u.write_level_exp_in_place(p, 1, 0);
            new_u.write_hp_in_place(p, 20, 20);
        }
        Ok(())
    }

    /// Deletes a character unit from the save, checking that no external references point to it.
    pub fn remove_unit(&mut self, unit_idx: usize) -> Result<()> {
        let pool = match self.block_table.get("UnitPool") {
            Some(p) => p.clone(),
            None => return Err(SaveError::BlockNotFound("UnitPool".to_string())),
        };

        let units = self.units()?;
        if unit_idx >= units.len() {
            return Err(SaveError::UnitNotFound(unit_idx as u32));
        }

        let u = &units[unit_idx];

        // Ensure no external references point into the unit record
        for r in &self.tree.refs {
            if (r.at < u.start || r.at >= u.end)
                && !r.is_end
                && u.start <= r.target
                && r.target < u.end
            {
                return Err(SaveError::Corrupted(format!(
                    "External reference at 0x{:X} points into unit [0x{:X}..0x{:X}]",
                    r.at, u.start, u.end
                )));
            }
        }

        let owner_idx = match self.tree.node_at(pool.start) {
            Some(o) => o,
            None => {
                return Err(SaveError::Corrupted(
                    "UnitPool node not found in tree".to_string(),
                ));
            }
        };

        let mut new_payload = splice(
            &self.tree,
            &self.container.payload,
            owner_idx,
            u.start,
            u.end - u.start,
            &[],
        )?;

        // Decrement unit count
        let new_count = (units.len() - 1) as u16;
        write_u16_le(&mut new_payload[pool.start + 6..pool.start + 8], new_count);

        // Re-parse tree and block table
        self.block_table = BlockTable::parse(&new_payload)?;
        self.tree = SaveTree::read(&new_payload)?;
        self.container.payload = new_payload;

        Ok(())
    }

    /// Serialize and recompress the entire save container.
    pub fn to_bytes(&self, level: i32) -> Result<Vec<u8>> {
        self.container.to_bytes(level)
    }

    /// Save to disk using atomic temporary swap with `.bak` preservation.
    pub fn save_atomic(&self, path: impl AsRef<Path>, level: i32) -> Result<()> {
        self.container.save_atomic(path, level)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::convoy::CONVOY_CAPACITY;
    use crate::infra::endian::read_u32_le;
    use crate::infra::pointer::{decode_ptr_usize, encode_ptr};

    #[test]
    fn test_save_file_wrapper() {
        // Construct a synthetic valid save payload:
        // Struct table at 64 with 1 block "Header" at 4 ending at 64
        let mut payload = vec![0u8; 72];
        let table_offset = 64;
        let v = crate::infra::pointer::encode_ptr(table_offset, 1);
        write_u32_le(&mut payload[0..4], v);

        // Header block name hash
        let header_hash = crate::infra::hash::fnv1_32(b"Header");
        write_u32_le(&mut payload[table_offset..table_offset + 4], header_hash);
        write_u32_le(
            &mut payload[table_offset + 4..table_offset + 8],
            crate::infra::pointer::encode_ptr(4, 0),
        );

        // Block at 4 ending at 64
        write_u32_le(&mut payload[4..8], crate::infra::pointer::encode_ptr(64, 0));

        let save = SaveFile::from_payload(payload).expect("create save");
        assert_eq!(save.block_table.blocks.len(), 1);
        assert_eq!(save.block_table.blocks[0].name, "Header");
    }

    #[test]
    fn test_replace_convoy_relocates_node_and_preserves_slots() {
        let mut slots = vec![super::super::convoy::ConvoySlot::empty(); CONVOY_CAPACITY];
        slots[0] = super::super::convoy::ConvoySlot::new(
            25,
            crate::domain::unit::CarriedItem::normal(0x1234_5678),
        );
        let body = ConvoyAggregate {
            start: 4,
            end: 0,
            slots: slots.clone(),
        }
        .serialize_body();
        let padded_len = (body.len() + 3) & !3;
        let body_offset = 8;
        let node_end = body_offset + padded_len;
        let table_offset = node_end + 8;
        let mut payload = vec![0u8; table_offset + 8];

        write_u32_le(&mut payload[0..4], encode_ptr(table_offset, 1));
        write_u32_le(&mut payload[4..8], encode_ptr(node_end, 0));
        payload[body_offset..body_offset + body.len()].copy_from_slice(&body);
        write_u32_le(
            &mut payload[table_offset..table_offset + 4],
            crate::infra::hash::fnv1_32(b"Transporter"),
        );
        write_u32_le(
            &mut payload[table_offset + 4..table_offset + 8],
            encode_ptr(4, 0),
        );

        let mut save = SaveFile::from_payload(payload).expect("parse convoy save");
        let parsed = save
            .convoy()
            .expect("convoy accessor")
            .expect("convoy node");
        assert_eq!(parsed.slots.len(), CONVOY_CAPACITY);
        assert_eq!(parsed.slots[0].qty, 25);

        slots[1] = super::super::convoy::ConvoySlot::new(
            7,
            crate::domain::unit::CarriedItem::normal(0xAABB_CCDD),
        );
        save.replace_convoy(&slots).expect("replace convoy");

        let reparsed = save
            .convoy()
            .expect("convoy accessor")
            .expect("convoy node");
        assert_eq!(reparsed.slots.len(), CONVOY_CAPACITY);
        assert_eq!(reparsed.slots[0].qty, 25);
        assert_eq!(reparsed.slots[1].qty, 7);
        assert_eq!(reparsed.slots[1].item.as_ref().unwrap().id, 0xAABB_CCDD);
        let convoy_node = save
            .tree
            .nodes
            .iter()
            .find(|n| n.start == 4)
            .expect("convoy AST node");
        assert_eq!(reparsed.end, convoy_node.end);
        let first_word = read_u32_le(&save.container.payload[4..8]);
        assert_eq!(decode_ptr_usize(first_word), Some(convoy_node.end));
    }
}
