//! High-level SaveFile orchestrator binding Container, AST BlockTable, and Domain Models.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use tracing::{debug, info};

use crate::infra::endian::{read_u16_le, read_u32_le, write_i32_le, write_u16_le, write_u32_le};

use super::convoy::ConvoyAggregate;
use super::economy::{EconomyAggregate, GameSettings};
use super::flag_registry::FlagRegistryAggregate;
use super::support_matrix::SupportMatrixAggregate;
use super::unit::{CarriedItem, UnitAggregate};
use crate::error::{Result, SaveError};
use crate::infra::ast::{BlockTable, SaveTree};
use crate::infra::container::SaveContainer;
use crate::infra::splice::{copy_object, splice_with_tree};

/// Top-level Domain Aggregate representing an open save file slot.
#[derive(Clone)]
pub struct SaveFile {
    pub(crate) container: SaveContainer,
    pub(crate) block_table: BlockTable,
    pub(crate) tree: SaveTree,
}

impl std::fmt::Debug for SaveFile {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SaveFile")
            .field("container", &self.container)
            .field("blocks", &self.block_table.blocks.len())
            .field("nodes", &self.tree.nodes.len())
            .field("refs", &self.tree.refs.len())
            .finish()
    }
}

/// Section list starts on a 4-byte boundary after the mastery/class lists. A fresh record has no
/// entries, so only the two zero count bytes and two alignment bytes precede it.
const UNIT_SECTION_PREFIX_REL: usize = 80;

/// Builds a byte-exact fresh unit record at absolute payload offset `at`.
///
/// Layout: header (identity, level 1, 0 EXP, 0 stats, 20/20 HP) · zero mastery count · zero class
/// count · section-list prefix · `section_count` empty sections. Every section has an empty body
/// (`[0, u16 count = 0]` plus one alignment byte), so items, arts, and skills start empty.
fn synthesize_unit_record(at: usize, pid: u32, class_jid: u32, skill_list_count: usize) -> Vec<u8> {
    let section_count = skill_list_count.saturating_add(1).min(15);
    let total_len = UNIT_SECTION_PREFIX_REL + 8 + section_count * 8;
    let mut record = vec![0u8; total_len];

    // Header: end pointer, magic signature, identity, level/EXP, HP, section pointer.
    write_u32_le(
        &mut record[0..4],
        crate::infra::pointer::encode_ptr(at + total_len, 0),
    );
    write_u16_le(&mut record[4..6], 36);
    write_u32_le(&mut record[10..14], pid);
    write_u32_le(&mut record[14..18], class_jid);
    record[59] = 1;
    record[64] = 20;
    record[66] = 20;
    write_u32_le(
        &mut record[72..76],
        crate::infra::pointer::encode_ptr(at + UNIT_SECTION_PREFIX_REL, 0),
    );

    // Section-list prefix uses the same sentinel word as shipped records.
    write_u32_le(
        &mut record[UNIT_SECTION_PREFIX_REL..UNIT_SECTION_PREFIX_REL + 4],
        0xFFFF_FFFF,
    );

    for section in 0..section_count {
        let section_rel = UNIT_SECTION_PREFIX_REL + 8 + section * 8;
        let next_rel = if section + 1 < section_count {
            section_rel + 8
        } else {
            total_len
        };
        write_u32_le(
            &mut record[section_rel..section_rel + 4],
            crate::infra::pointer::encode_ptr(at + next_rel, 0),
        );
        // Body at section_rel + 4: `[u8 0, u16 count = 0, u8 padding]`, already zeroed.
    }

    record
}

#[derive(Debug, Clone, Copy)]
struct UnitSpliceTarget {
    at: usize,
    length: usize,
    owner_idx: usize,
    pool_start: usize,
    new_count: Option<u16>,
}

impl SaveFile {
    /// Borrow the underlying save container.
    pub fn container(&self) -> &SaveContainer {
        &self.container
    }

    /// Mutably borrow the underlying save container.
    pub fn container_mut(&mut self) -> &mut SaveContainer {
        &mut self.container
    }

    /// Borrow the parsed block table.
    pub fn block_table(&self) -> &BlockTable {
        &self.block_table
    }

    /// Borrow the parsed payload AST.
    pub fn tree(&self) -> &SaveTree {
        &self.tree
    }

    /// Load and fully parse a save file from disk.
    pub fn from_file(path: impl AsRef<Path>) -> Result<Self> {
        let p = path.as_ref();
        info!(path = %p.display(), "loading save file from disk");
        let container = SaveContainer::from_file(p)?;
        Self::from_container(container)
    }

    /// Load from raw container bytes.
    pub fn from_bytes(raw: Vec<u8>, path: Option<PathBuf>) -> Result<Self> {
        debug!(bytes = raw.len(), "loading save file from in-memory bytes");
        let container = SaveContainer::from_bytes(raw, path)?;
        Self::from_container(container)
    }

    /// Create from standalone decompressed payload (e.g. for testing).
    pub fn from_payload(payload: Vec<u8>) -> Result<Self> {
        // Construct a minimal dummy container around the payload
        let mut raw = vec![0u8; 0x124];
        write_u32_le(&mut raw[0x000..0x004], crate::infra::container::MAGIC);
        let hdr_len = u32::try_from(crate::infra::container::HDR_FNV_LEN)
            .map_err(|_| SaveError::Corrupted("header FNV length exceeds u32".to_string()))?;
        write_u32_le(&mut raw[0x004..0x008], hdr_len);

        let container = SaveContainer {
            raw,
            zstd_offset: 0x124,
            payload,
            path: None,
        };
        Self::from_container(container)
    }

    fn from_container(container: SaveContainer) -> Result<Self> {
        let block_table = BlockTable::parse(&container.payload)?;
        let tree = SaveTree::read(&container.payload)?;

        debug!(
            blocks = block_table.blocks.len(),
            nodes = tree.nodes.len(),
            refs = tree.refs.len(),
            "save file parsed successfully"
        );

        Ok(Self {
            container,
            block_table,
            tree,
        })
    }

    /// Parse and return all character units present in the UnitPool block.
    pub fn units(&self) -> Result<Vec<UnitAggregate>> {
        let Some(pool) = self.block_table.get("UnitPool") else {
            return Ok(Vec::new());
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
            if u.end > pool.end {
                return Err(SaveError::Corrupted(format!(
                    "Unit at 0x{at:X} extends past the UnitPool block"
                )));
            }
            let next_at = u.end;
            out.push(u);
            if next_at <= at {
                break;
            }
            at = next_at;
        }

        if out.len() < count {
            return Err(SaveError::Corrupted(format!(
                "UnitPool declares {count} units but only {} were parsed",
                out.len()
            )));
        }

        Ok(out)
    }

    /// Returns the number of character units declared in the `UnitPool` block without parsing unit bodies.
    pub fn unit_count(&self) -> usize {
        let Some(pool) = self.block_table.get("UnitPool") else {
            return 0;
        };
        let p = &self.container.payload;
        if pool.start + 8 > pool.end || pool.end > p.len() {
            return 0;
        }
        read_u16_le(&p[pool.start + 6..pool.start + 8]) as usize
    }

    /// Efficiently locate the index of a character unit with the given Person ID
    /// by scanning unit headers without deserializing unit bodies.
    pub fn find_unit_index_by_pid(&self, target_pid: u32) -> Result<Option<usize>> {
        let Some(pool) = self.block_table.get("UnitPool") else {
            return Ok(None);
        };
        let p = &self.container.payload;
        if pool.start + 8 > pool.end || pool.end > p.len() {
            return Ok(None);
        }

        let count = read_u16_le(&p[pool.start + 6..pool.start + 8]) as usize;
        let mut at = pool.start + 8;

        for idx in 0..count {
            if at + 14 > pool.end {
                break;
            }
            let end_raw = read_u32_le(&p[at..at + 4]);
            let end = match crate::infra::pointer::decode_ptr_usize(end_raw) {
                Some(e) if e > at && e <= pool.end => e,
                _ => {
                    return Err(SaveError::Corrupted(format!(
                        "Invalid unit end pointer at 0x{at:X}"
                    )));
                }
            };
            let pid = read_u32_le(&p[at + 10..at + 14]);
            if pid == target_pid {
                return Ok(Some(idx));
            }
            at = end;
        }

        Ok(None)
    }

    /// Parse a single unit by index without scanning the rest of the pool.
    ///
    /// # Errors
    ///
    /// Returns [`SaveError::BlockNotFound`] when `UnitPool` is absent,
    /// [`SaveError::UnitNotFound`] when `unit_idx` is out of range, or
    /// [`SaveError::Corrupted`] when the pool/unit pointer structure is invalid.
    pub fn unit_at(&self, unit_idx: usize) -> Result<UnitAggregate> {
        let pool = self
            .block_table
            .get("UnitPool")
            .ok_or_else(|| SaveError::BlockNotFound("UnitPool".to_string()))?;
        let p = &self.container.payload;
        if pool.start + 8 > pool.end || pool.end > p.len() {
            return Err(SaveError::Corrupted(
                "UnitPool bounds are invalid".to_string(),
            ));
        }

        let count = read_u16_le(&p[pool.start + 6..pool.start + 8]) as usize;
        if unit_idx >= count {
            return Err(SaveError::UnitNotFound(
                u32::try_from(unit_idx).unwrap_or(u32::MAX),
            ));
        }

        let mut at = pool.start + 8;
        for _ in 0..unit_idx {
            if at >= pool.end {
                return Err(SaveError::Corrupted(
                    "UnitPool ended before the requested unit index".to_string(),
                ));
            }
            let unit = UnitAggregate::parse(p, at)?;
            if unit.end <= at || unit.end > pool.end {
                return Err(SaveError::Corrupted(format!(
                    "Unit at 0x{at:X} has an invalid end pointer"
                )));
            }
            at = unit.end;
        }
        if at >= pool.end {
            return Err(SaveError::Corrupted(
                "UnitPool ended before the requested unit index".to_string(),
            ));
        }
        let unit = UnitAggregate::parse(p, at)?;
        if unit.end > pool.end {
            return Err(SaveError::Corrupted(format!(
                "Unit at 0x{at:X} extends past the UnitPool block"
            )));
        }
        Ok(unit)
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

    /// Locate the unique convoy node inside the `Transporter` block.
    ///
    /// The search is scoped to `Transporter`; a matching-looking node elsewhere (for
    /// example inside `Header`) must never be rewritten. It prefers the unique node with
    /// the full slot layout, then accepts a unique damaged candidate. A missing block, no
    /// candidate, or an ambiguous match is a domain error.
    pub fn locate_convoy_node(&self) -> Result<(usize, usize)> {
        let transporter = self
            .block_table
            .get("Transporter")
            .ok_or_else(|| SaveError::BlockNotFound("Transporter".to_string()))?;
        let in_scope =
            |start: usize, end: usize| transporter.start <= start && end <= transporter.end;

        let valid: Vec<(usize, usize)> = self
            .tree
            .nodes
            .iter()
            .filter(|n| {
                in_scope(n.start, n.end)
                    && n.leaf
                    && crate::infra::ast::is_convoy(&self.container.payload, n.start, n.end)
            })
            .map(|n| (n.start, n.end))
            .collect();
        match valid.len() {
            1 => return Ok(valid[0]),
            count if count > 1 => {
                return Err(SaveError::Corrupted(format!(
                    "ambiguous convoy nodes in Transporter: {count} valid candidates"
                )));
            }
            _ => {}
        }

        let damaged: Vec<(usize, usize)> = self
            .tree
            .nodes
            .iter()
            .filter(|n| {
                in_scope(n.start, n.end) && self.is_damaged_convoy_candidate(n.start, n.end)
            })
            .map(|n| (n.start, n.end))
            .collect();
        match damaged.len() {
            1 => Ok(damaged[0]),
            0 => Err(SaveError::Corrupted(
                "no convoy node found inside Transporter".to_string(),
            )),
            count => Err(SaveError::Corrupted(format!(
                "ambiguous damaged convoy nodes in Transporter: {count} candidates"
            ))),
        }
    }

    /// Convenience wrapper around [`Self::locate_convoy_node`] that discards the reason.
    pub fn find_convoy_node(&self) -> Option<(usize, usize)> {
        self.locate_convoy_node().ok()
    }

    fn is_damaged_convoy_candidate(&self, start: usize, end: usize) -> bool {
        if end.saturating_sub(start) <= 8 {
            return false;
        }
        if self.container.payload.get(start + 4) != Some(&1) {
            return false;
        }
        if start + 7 > self.container.payload.len() {
            return false;
        }
        let count =
            crate::infra::endian::read_u16_le(&self.container.payload[start + 5..start + 7]);
        (1..=20000).contains(&count)
    }

    /// Repair and salvage corrupted or misaligned convoy warehouse slots.
    pub fn repair_convoy(&mut self) -> Result<usize> {
        self.repair_convoy_with_filter(None)
    }

    /// Repair and salvage convoy slots with an optional whitelist of known item IDs.
    pub fn repair_convoy_with_filter(
        &mut self,
        known_item_ids: Option<&HashSet<u32>>,
    ) -> Result<usize> {
        let (start, _end) = self.locate_convoy_node()?;

        let repaired_slots =
            ConvoyAggregate::salvage_and_repair(&self.container.payload, start, known_item_ids)?;
        let items_salvaged = repaired_slots.iter().filter(|s| !s.is_empty()).count();
        self.replace_convoy(&repaired_slots)?;
        Ok(items_salvaged)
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

        let (start, end) = self.locate_convoy_node()?;

        let mut body = ConvoyAggregate::serialize_slots(slots);
        while !body.len().is_multiple_of(4) {
            body.push(0);
        }

        let owner = self
            .tree
            .node_at(start)
            .ok_or_else(|| SaveError::Corrupted("Convoy node not found in tree".to_string()))?;
        let result = splice_with_tree(
            &self.tree,
            &self.container.payload,
            owner,
            start + 4,
            end - start - 4,
            &body,
        )?;

        self.update_payload_with_tree(result.payload, result.tree)?;
        Ok(())
    }

    fn update_payload_with_tree(&mut self, new_payload: Vec<u8>, tree: SaveTree) -> Result<()> {
        self.update_payload_parts(new_payload, tree)
    }

    fn update_payload_parts(&mut self, new_payload: Vec<u8>, tree: SaveTree) -> Result<()> {
        let block_table = BlockTable::parse(&new_payload)?;
        self.container.payload = new_payload;
        self.block_table = block_table;
        self.tree = tree;
        Ok(())
    }

    /// Parse economy (Gold, Renown, Karma) from GameUserData.
    pub fn economy(&self) -> Result<Option<EconomyAggregate>> {
        let user_data = match self.block_table.get("GameUserData") {
            Some(b) => b,
            None => return Ok(None),
        };

        // Guard the block boundary, not just the payload length: a `GameUserData`
        // block whose body is shorter than the 19 currency bytes would otherwise let
        // `EconomyAggregate::parse` read into the following block's bytes as gold,
        // renown, or karma. Every economy query and mutation routes through here, so
        // this single check covers reads, commands, batch propagation, and undo.
        let body_start = user_data.start + 4;
        if body_start
            .checked_add(19)
            .is_none_or(|end| end > user_data.end)
        {
            return Err(SaveError::Corrupted(format!(
                "GameUserData block [{:#x}..{:#x}] is too short for currencies",
                user_data.start, user_data.end
            )));
        }

        let eco = EconomyAggregate::parse(&self.container.payload, body_start)?;
        Ok(Some(eco))
    }

    /// Mutate gold in place and return its previous value.
    pub fn set_gold(&mut self, gold: u32) -> Result<u32> {
        let mut economy = self
            .economy()?
            .ok_or_else(|| SaveError::BlockNotFound("GameUserData".to_string()))?;
        let old_gold = economy.gold;
        economy.write_gold_in_place(&mut self.container.payload, gold);
        Ok(old_gold)
    }

    /// Mutate renown and karma shards in place.
    pub fn set_currencies(&mut self, renown: u32, karma_shards: u32) -> Result<()> {
        let mut economy = self
            .economy()?
            .ok_or_else(|| SaveError::BlockNotFound("GameUserData".to_string()))?;
        economy.write_currencies_in_place(&mut self.container.payload, renown, karma_shards);
        Ok(())
    }

    /// Mutate campaign settings in place.
    pub fn set_settings(&mut self, settings: GameSettings) -> Result<()> {
        let header = self
            .block_table
            .get("Header")
            .ok_or_else(|| SaveError::BlockNotFound("Header".to_string()))?;
        settings.write_to_header(&mut self.container.payload[header.start..header.end]);
        Ok(())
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

    /// Retrieve the value of a flag by hash if present in dynamic flag maps.
    pub fn get_flag_value(&self, hash: u32) -> Option<i32> {
        let registry = self.flags();
        for map in &registry.maps {
            for entry in &map.flags {
                if entry.hash == hash {
                    return Some(entry.value);
                }
            }
        }
        None
    }

    /// Mutate or insert a flag value in the save file's GameUserData block.
    pub fn set_flag(&mut self, hash: u32, value: i32) -> Result<()> {
        let mut registry = self.flags();
        if registry.set_value_in_place(&mut self.container.payload, hash, value)? {
            return Ok(());
        }

        if let Some((map_index, flag_index)) = registry.find(hash) {
            let target = &mut registry.maps[map_index].flags[flag_index];
            target.value = value;
            target.is_wide = !(0..=254).contains(&value);
            self.splice_flag_map(&registry.maps[map_index])
        } else if let Some(map) = registry.maps.first_mut() {
            map.add_flag(hash, value);
            self.splice_flag_map(map)
        } else {
            Err(SaveError::BlockNotFound(
                "GameUserData flag maps".to_string(),
            ))
        }
    }

    /// Read a flag value at a specific map/entry occurrence (duplicate hashes stay distinct).
    pub fn flag_value_at(&self, map_index: usize, entry_index: usize) -> Option<i32> {
        self.flags()
            .maps
            .get(map_index)
            .and_then(|map| map.flags.get(entry_index))
            .map(|entry| entry.value)
    }

    /// Set a flag at a specific map/entry occurrence, verifying the target identity first.
    pub fn set_flag_at(
        &mut self,
        map_index: usize,
        entry_index: usize,
        hash: u32,
        value: i32,
    ) -> Result<()> {
        let mut registry = self.flags();
        let entry = registry
            .maps
            .get(map_index)
            .and_then(|map| map.flags.get(entry_index))
            .ok_or_else(|| {
                SaveError::Corrupted(format!(
                    "flag occurrence {map_index}:{entry_index} is not present"
                ))
            })?;
        if entry.hash != hash {
            return Err(SaveError::Corrupted(format!(
                "flag occurrence {map_index}:{entry_index} has hash 0x{:08X}, expected 0x{hash:08X}",
                entry.hash
            )));
        }
        let needs_wide = !(0..=254).contains(&value);
        let (is_wide, val_offset) = (entry.is_wide, entry.val_offset);
        if is_wide == needs_wide && val_offset + 4 <= self.container.payload.len() {
            registry.maps[map_index].flags[entry_index].value = value;
            if is_wide {
                write_i32_le(
                    &mut self.container.payload[val_offset..val_offset + 4],
                    value,
                );
            } else {
                self.container.payload[val_offset] = value as u8;
            }
            return Ok(());
        }
        let target = &mut registry.maps[map_index].flags[entry_index];
        target.value = value;
        target.is_wide = needs_wide;
        self.splice_flag_map(&registry.maps[map_index])
    }

    /// Replace one parsed flag map through aligned splice and structural read-back.
    ///
    /// Used by the application layer to restore a discarded flag-map change.
    pub fn rewrite_flag_map(&mut self, map: &super::flag_registry::FlagMap) -> Result<()> {
        self.splice_flag_map(map)
    }

    /// Remove an existing flag from the save file's GameUserData block.
    pub fn remove_flag(&mut self, hash: u32) -> Result<bool> {
        let mut registry = self.flags();
        let Some((map_index, flag_index)) = registry.find(hash) else {
            return Ok(false);
        };
        registry.maps[map_index].flags.remove(flag_index);
        self.splice_flag_map(&registry.maps[map_index])?;
        Ok(true)
    }

    fn splice_flag_map(&mut self, map: &super::flag_registry::FlagMap) -> Result<()> {
        let mut body = map.serialize_body()?;
        while !body.len().is_multiple_of(4) {
            body.push(0);
        }

        let header_end = map.start.checked_add(4).ok_or_else(|| {
            SaveError::Corrupted("Flag map header offset overflows usize".to_string())
        })?;
        if header_end > self.container.payload.len() {
            return Err(SaveError::PayloadTooShort(
                self.container.payload.len(),
                header_end,
            ));
        }
        let end_raw =
            crate::infra::endian::read_u32_le(&self.container.payload[map.start..header_end]);
        let end = match crate::infra::pointer::decode_ptr_usize(end_raw) {
            Some(e) if e >= header_end && e <= self.container.payload.len() => e,
            _ => {
                return Err(SaveError::Corrupted(
                    "Invalid flag map end pointer".to_string(),
                ));
            }
        };

        let owner = self
            .tree
            .node_at(map.start)
            .ok_or_else(|| SaveError::Corrupted("Flag map node not found".to_string()))?;
        let result = splice_with_tree(
            &self.tree,
            &self.container.payload,
            owner,
            header_end,
            end - header_end,
            &body,
        )?;

        self.update_payload_with_tree(result.payload, result.tree)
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

        let units = self.units()?;
        let target = self.unit_splice_target(&units, replace_idx)?;

        let unit_bytes = copy_object(
            &src_file.tree,
            &src_file.container.payload,
            src_node_idx,
            target.at,
        )?;
        self.apply_unit_splice(target, &unit_bytes)?;

        info!(
            replace_idx = ?replace_idx,
            pid = format_args!("{:#010x}", src_unit.person_id),
            "copied unit into UnitPool"
        );

        Ok(())
    }

    /// Insert a source record at a logical position without replacing surviving records.
    ///
    /// Used by the application layer to restore a discarded unit deletion.
    pub fn insert_unit_from(
        &mut self,
        source: &SaveFile,
        source_index: usize,
        insert_index: usize,
    ) -> Result<()> {
        let units = self.units()?;
        if insert_index > units.len() {
            return Err(SaveError::Corrupted(
                "unit insertion index is outside the pool".to_string(),
            ));
        }
        let source_unit = source.unit_at(source_index)?;
        let mut target = self.unit_splice_target(&units, None)?;
        if let Some(next) = units.get(insert_index) {
            target.at = next.start;
        }
        let node = source
            .tree
            .node_at(source_unit.start)
            .ok_or_else(|| SaveError::Corrupted("source unit is not an AST node".to_string()))?;
        let bytes = copy_object(&source.tree, &source.container.payload, node, target.at)?;
        self.apply_unit_splice(target, &bytes)
    }

    /// Synthesizes a fresh character unit record (AC-MUT-17).
    ///
    /// A new character must not inherit the template's inventory, learned arts/skills, mastery
    /// progress, or class history: those bytes belong to another character. The record is built
    /// from the documented layout instead: a zeroed header with only the new identity, level 1,
    /// 0 EXP, 0 gained stats, 20/20 HP, no masteries, no class history, no carried items and empty
    /// skill lists. `template_idx` only supplies the section count so the record keeps the same
    /// structural shape as the file it is appended to. The identity tail (mount/battalion/name
    /// blobs) is not synthesized because its schema is not decoded yet; the game-facing effect of
    /// that omission is tracked in the implementation-status document.
    ///
    /// Character identities are unique within a save file: a duplicate PID is rejected before any
    /// byte is written.
    pub fn new_unit(&mut self, template_idx: usize, pid: u32, class_jid: u32) -> Result<()> {
        let units = self.units()?;
        if units.iter().any(|unit| unit.person_id == pid) {
            return Err(SaveError::DuplicateCharacter(pid));
        }
        let template = units.get(template_idx).ok_or_else(|| {
            SaveError::UnitNotFound(u32::try_from(template_idx).unwrap_or(u32::MAX))
        })?;

        let target = self.unit_splice_target(&units, None)?;
        let new_unit_at = target.at;
        let record =
            synthesize_unit_record(new_unit_at, pid, class_jid, template.skill_lists.len());
        self.apply_unit_splice(target, &record)?;

        info!(
            pid = format_args!("{pid:#010x}"),
            class_jid = format_args!("{class_jid:#010x}"),
            "created a fresh character unit in UnitPool"
        );

        Ok(())
    }

    fn unit_splice_target(
        &self,
        units: &[UnitAggregate],
        replace_idx: Option<usize>,
    ) -> Result<UnitSpliceTarget> {
        let pool = self
            .block_table
            .get("UnitPool")
            .ok_or_else(|| SaveError::BlockNotFound("UnitPool".to_string()))?;
        let pool_start = pool.start;
        let owner_idx = self
            .tree
            .node_at(pool_start)
            .ok_or_else(|| SaveError::Corrupted("UnitPool node not found in tree".to_string()))?;

        match replace_idx {
            Some(idx) => {
                let unit = units.get(idx).ok_or_else(|| {
                    SaveError::UnitNotFound(u32::try_from(idx).unwrap_or(u32::MAX))
                })?;
                Ok(UnitSpliceTarget {
                    at: unit.start,
                    length: unit.end - unit.start,
                    owner_idx,
                    pool_start,
                    new_count: None,
                })
            }
            None => {
                let at = units.last().map_or(pool_start + 8, |unit| unit.end);
                let new_count = u16::try_from(units.len() + 1)
                    .map_err(|_| SaveError::Corrupted("UnitPool count exceeds u16".to_string()))?;
                Ok(UnitSpliceTarget {
                    at,
                    length: 0,
                    owner_idx,
                    pool_start,
                    new_count: Some(new_count),
                })
            }
        }
    }

    fn apply_unit_splice(&mut self, target: UnitSpliceTarget, unit_bytes: &[u8]) -> Result<()> {
        let result = splice_with_tree(
            &self.tree,
            &self.container.payload,
            target.owner_idx,
            target.at,
            target.length,
            unit_bytes,
        )?;
        let mut new_payload = result.payload;

        if let Some(new_count) = target.new_count {
            let count_at = target.pool_start + 6;
            if count_at + 2 > new_payload.len() {
                return Err(SaveError::Corrupted(
                    "UnitPool count field is outside the payload".to_string(),
                ));
            }
            write_u16_le(&mut new_payload[count_at..count_at + 2], new_count);
        }

        self.update_payload_with_tree(new_payload, result.tree)
    }

    /// Replaces the carried-items section of a unit, resizing it in place.
    ///
    /// Items are concatenated tagged records (0x41 / 0x61); the body is padded with zero bytes
    /// to a 4-byte boundary because the splice engine moves whole 4-byte words. The parser skips
    /// padding bytes, and the result is re-parsed and compared before success.
    pub fn write_carried_items(&mut self, unit_idx: usize, items: &[CarriedItem]) -> Result<()> {
        let unit = self.unit_at(unit_idx)?;
        let (body_start, body_end) = unit.item_section_range.ok_or_else(|| {
            SaveError::Corrupted("unit record has no carried-items section".to_string())
        })?;
        let mut body = Vec::new();
        for item in items {
            body.extend_from_slice(&item.serialize());
        }
        while !body.len().is_multiple_of(4) {
            body.push(0);
        }
        let owner = self
            .tree
            .node_at(body_start.saturating_sub(4))
            .or_else(|| self.tree.node_at(unit.start))
            .ok_or_else(|| SaveError::Corrupted("item section is not an AST node".to_string()))?;
        let result = splice_with_tree(
            &self.tree,
            &self.container.payload,
            owner,
            body_start,
            body_end - body_start,
            &body,
        )?;
        self.update_payload_with_tree(result.payload, result.tree)?;
        let reparsed = self.unit_at(unit_idx)?;
        if reparsed.items != items {
            return Err(SaveError::Corrupted(
                "carried items did not read back after the resize".to_string(),
            ));
        }
        Ok(())
    }

    /// Replaces one unit skill list with a new set of entries, resizing the section in place.
    ///
    /// The section body is `[0x00, count: u16, 0x00, (tag, id: u32) * count]` padded to a
    /// 4-byte boundary. Existing entries keep their tag byte (0x41/0x43) by id; new entries use
    /// the id tag. The splice engine relocates every pointer after the section, so the record
    /// end and following sections stay valid. The result is re-parsed and compared before the
    /// caller sees success.
    pub fn write_skill_list(
        &mut self,
        unit_idx: usize,
        list_idx: usize,
        entries: &[u32],
    ) -> Result<()> {
        let unit = self.unit_at(unit_idx)?;
        let (body_start, body_end, offsets) = unit
            .skill_list_ranges
            .get(list_idx)
            .cloned()
            .ok_or_else(|| {
                SaveError::Corrupted(format!(
                    "skill list {list_idx} is outside this record's {} lists",
                    unit.skill_list_ranges.len()
                ))
            })?;
        let current_ids = unit.skill_lists.get(list_idx).cloned().unwrap_or_default();
        let mut tags: std::collections::HashMap<u32, u8> = std::collections::HashMap::new();
        for (id, offset) in current_ids.iter().zip(offsets.iter()) {
            if let Some(tag) = self.container.payload.get(*offset).copied()
                && (tag == 0x43 || tag == 0x41)
            {
                tags.entry(*id).or_insert(tag);
            }
        }

        let count = u16::try_from(entries.len())
            .map_err(|_| SaveError::Corrupted("skill list exceeds u16 entries".to_string()))?;
        let mut body = Vec::with_capacity(4 + entries.len() * 5);
        body.push(0);
        let mut count_bytes = [0u8; 2];
        write_u16_le(&mut count_bytes, count);
        body.extend_from_slice(&count_bytes);
        body.push(0);
        for id in entries {
            body.push(tags.get(id).copied().unwrap_or(0x43));
            body.extend_from_slice(&id.to_le_bytes());
        }
        while body.len() % 4 != 0 {
            body.push(0);
        }

        // The section node owns the list body: splicing its content keeps the section object
        // itself alive while its entries and the record length change.
        let owner = self
            .tree
            .node_at(body_start.saturating_sub(4))
            .or_else(|| self.tree.node_at(unit.start))
            .ok_or_else(|| SaveError::Corrupted("skill section is not an AST node".to_string()))?;
        let result = splice_with_tree(
            &self.tree,
            &self.container.payload,
            owner,
            body_start,
            body_end - body_start,
            &body,
        )?;
        self.update_payload_with_tree(result.payload, result.tree)?;

        let reparsed = self.unit_at(unit_idx)?;
        if reparsed.skill_lists.get(list_idx).map(Vec::as_slice) != Some(entries) {
            return Err(SaveError::Corrupted(format!(
                "skill list {list_idx} did not read back after the resize"
            )));
        }
        Ok(())
    }

    /// Deletes a character unit from the save, checking that no external references point to it.
    pub fn remove_unit(&mut self, unit_idx: usize) -> Result<()> {
        let pool_start = self
            .block_table
            .get("UnitPool")
            .ok_or_else(|| SaveError::BlockNotFound("UnitPool".to_string()))?
            .start;

        let units = self.units()?;
        if unit_idx >= units.len() {
            return Err(SaveError::UnitNotFound(
                u32::try_from(unit_idx).unwrap_or(u32::MAX),
            ));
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

        let owner_idx = match self.tree.node_at(pool_start) {
            Some(o) => o,
            None => {
                return Err(SaveError::Corrupted(
                    "UnitPool node not found in tree".to_string(),
                ));
            }
        };

        let result = splice_with_tree(
            &self.tree,
            &self.container.payload,
            owner_idx,
            u.start,
            u.end - u.start,
            &[],
        )?;
        let mut new_payload = result.payload;

        // Decrement unit count
        let new_count = u16::try_from(units.len() - 1)
            .map_err(|_| SaveError::Corrupted("UnitPool count exceeds u16".to_string()))?;
        write_u16_le(&mut new_payload[pool_start + 6..pool_start + 8], new_count);

        self.update_payload_with_tree(new_payload, result.tree)?;

        info!(
            unit_idx,
            pid = format_args!("{:#010x}", u.person_id),
            "removed unit from UnitPool"
        );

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
    use crate::infra::hash::fnv1_32;
    use crate::infra::pointer::{decode_ptr_usize, encode_ptr};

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
        payload[unit_start + 64] = 20;
        payload[unit_start + 66] = 20;

        let section = unit_start + 80;
        write_u32_le(
            &mut payload[unit_start + 72..unit_start + 76],
            encode_ptr(section, 0),
        );
        write_u32_le(&mut payload[section..section + 4], 0xFFFF_FFFF);
        write_u32_le(
            &mut payload[section + 8..section + 12],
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

        let bytes = save.to_bytes(3).expect("serialize payload-only save");
        let reparsed = SaveFile::from_bytes(bytes, None).expect("reparse serialized save");
        assert_eq!(reparsed.block_table().blocks.len(), 1);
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

    #[test]
    fn test_damaged_convoy_repair_recovers_items() {
        // Construct a save with a damaged convoy node that fails is_convoy
        let node_end = 200;
        let table_offset = 208;
        let mut payload = vec![0u8; table_offset + 8];

        write_u32_le(&mut payload[0..4], encode_ptr(table_offset, 1));
        // Node at 4 ending at node_end
        write_u32_le(&mut payload[4..8], encode_ptr(node_end, 0));
        payload[8] = 1; // tag 1
        write_u16_le(&mut payload[9..11], 1329); // 1329 slots
        // Deliberately corrupt alignment: slot 0 has qty=1, but 1 byte of garbage precedes it
        payload[11] = 0xFF; // garbage byte (misaligned)
        write_u16_le(&mut payload[12..14], 12); // slot 0 qty = 12
        payload[14] = 0x41; // normal item tag
        write_u32_le(&mut payload[15..19], 0xCAC4F645); // Iron Sword (valid in catalog)

        // Block table entry for Transporter
        write_u32_le(
            &mut payload[table_offset..table_offset + 4],
            crate::infra::hash::fnv1_32(b"Transporter"),
        );
        write_u32_le(
            &mut payload[table_offset + 4..table_offset + 8],
            encode_ptr(4, 0),
        );

        let mut save = SaveFile::from_payload(payload).expect("parse save");
        // is_convoy fails on this damaged node, so save.convoy() returns Ok(None)
        assert!(save.convoy().unwrap().is_none());

        // repair_convoy must find the damaged node and salvage the items!
        let salvaged_count = save.repair_convoy().expect("repair damaged convoy");
        assert_eq!(salvaged_count, 1);

        // After repair, convoy() must be healthy and readable
        let repaired = save.convoy().unwrap().expect("now healthy");
        assert_eq!(repaired.slots.len(), CONVOY_CAPACITY);
        assert_eq!(repaired.slots[0].qty, 12);
        assert_eq!(repaired.slots[0].item.as_ref().unwrap().id, 0xCAC4F645);
    }

    /// A one-record fixture whose template actually carries masteries, class history, one item
    /// and two populated skill lists. A copy-and-patch implementation would inherit all of it, so
    /// this fixture is what makes the clean-record test meaningful.
    fn rich_unit_save() -> SaveFile {
        let unit_start = 12;
        let section = unit_start + 92; // 104, 4-aligned after classes.
        let item_section = section + 8;
        let art_section = item_section + 12;
        let skill_section = art_section + 12;
        let unit_end = skill_section + 12;
        let table_offset = unit_end;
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
        payload[unit_start + 59] = 5;
        write_u16_le(&mut payload[unit_start + 60..unit_start + 62], 412);
        write_u16_le(&mut payload[unit_start + 64..unit_start + 66], 30);
        write_u16_le(&mut payload[unit_start + 66..unit_start + 68], 40);
        write_u32_le(
            &mut payload[unit_start + 72..unit_start + 76],
            encode_ptr(section, 0),
        );

        // Two masteries and one class-history row precede the section list.
        payload[unit_start + 76] = 2;
        payload[unit_start + 77] = 1;
        payload[unit_start + 78] = 7;
        payload[unit_start + 80] = 2;
        payload[unit_start + 81] = 9;
        payload[unit_start + 83] = 1; // class-history count
        payload[unit_start + 84] = 0xAA;
        payload[unit_start + 85] = 0xBB;
        payload[unit_start + 86] = 0xCC;
        payload[unit_start + 87] = 0xDD;
        payload[unit_start + 88] = 3;

        write_u32_le(&mut payload[section..section + 4], 0xFFFF_FFFF);
        write_u32_le(&mut payload[section + 4..section + 8], 0);

        write_u32_le(
            &mut payload[item_section..item_section + 4],
            encode_ptr(art_section, 0),
        );
        let body = item_section + 4;
        payload[body] = 0;
        write_u16_le(&mut payload[body + 1..body + 3], 1);
        payload[body + 3] = 0x41;
        write_u32_le(&mut payload[body + 4..body + 8], 0x5001);

        write_u32_le(
            &mut payload[art_section..art_section + 4],
            encode_ptr(skill_section, 0),
        );
        let body = art_section + 4;
        payload[body] = 0;
        write_u16_le(&mut payload[body + 1..body + 3], 1);
        payload[body + 3] = 0x43;
        write_u32_le(&mut payload[body + 4..body + 8], 0x7001);

        write_u32_le(
            &mut payload[skill_section..skill_section + 4],
            encode_ptr(unit_end, 0),
        );
        let body = skill_section + 4;
        payload[body] = 0;
        write_u16_le(&mut payload[body + 1..body + 3], 1);
        payload[body + 3] = 0x43;
        write_u32_le(&mut payload[body + 4..body + 8], 0x7002);

        write_u32_le(
            &mut payload[table_offset..table_offset + 4],
            fnv1_32(b"UnitPool"),
        );
        write_u32_le(
            &mut payload[table_offset + 4..table_offset + 8],
            encode_ptr(4, 0),
        );

        SaveFile::from_payload(payload).expect("rich synthetic payload")
    }

    #[test]
    fn test_write_carried_items_resizes_and_keeps_following_sections() {
        let mut save = rich_unit_save();
        let before = save.unit_at(0).expect("unit");
        assert_eq!(before.items.len(), 1);
        let mut items = before.items.clone();
        items.push(CarriedItem::normal(0x5002));

        save.write_carried_items(0, &items)
            .expect("append carried item");
        let grown = save.unit_at(0).expect("unit after append");
        assert_eq!(grown.items, items);
        assert_eq!(
            grown.skill_lists[0],
            vec![0x7001],
            "skill sections must survive the item resize"
        );

        save.write_carried_items(0, &items[..1])
            .expect("remove carried item");
        let shrunk = save.unit_at(0).expect("unit after removal");
        assert_eq!(shrunk.items.len(), 1);
        assert_eq!(shrunk.skill_lists[1], vec![0x7002]);
    }

    #[test]
    fn test_write_skill_list_resizes_and_keeps_following_sections() {
        let mut save = rich_unit_save();
        let before = save.unit_at(0).expect("unit");
        assert_eq!(before.skill_lists[0], vec![0x7001]);
        assert_eq!(before.skill_lists[1], vec![0x7002]);

        save.write_skill_list(0, 0, &[0x7001, 0x7101, 0x7201])
            .expect("append skills");
        let grown = save.unit_at(0).expect("unit after append");
        assert_eq!(grown.skill_lists[0], vec![0x7001, 0x7101, 0x7201]);
        assert_eq!(
            grown.skill_lists[1],
            vec![0x7002],
            "a later section must survive the resize"
        );

        save.write_skill_list(0, 0, &[0x7001])
            .expect("remove skills");
        let shrunk = save.unit_at(0).expect("unit after removal");
        assert_eq!(shrunk.skill_lists[0], vec![0x7001]);
        assert_eq!(shrunk.skill_lists[1], vec![0x7002]);

        // The payload must still be a valid save after both resizes.
        let reparsed =
            SaveFile::from_payload(save.container.payload.clone()).expect("payload still parses");
        assert_eq!(
            reparsed.unit_at(0).expect("unit").skill_lists[0],
            vec![0x7001]
        );
    }

    #[test]
    fn test_new_unit_appends_a_clean_record() {
        let mut save = rich_unit_save();
        let template_before = save.unit_at(0).expect("template unit");
        assert_eq!(template_before.masteries.len(), 2);
        assert_eq!(template_before.classes.len(), 1);
        assert_eq!(template_before.items.len(), 1);
        assert_eq!(template_before.skill_lists.len(), 2);
        assert!(
            template_before
                .skill_lists
                .iter()
                .all(|list| !list.is_empty())
        );
        assert_eq!(save.units().expect("initial units").len(), 1);
        assert_eq!(
            save.unit_at(0).expect("unit at index").person_id,
            0x1111_2222
        );
        assert!(save.unit_at(1).is_err());

        save.new_unit(0, 0xAAAA_BBBB, 0xCCCC_DDDD)
            .expect("create new unit");

        let units = save.units().expect("units after append");
        assert_eq!(units.len(), 2);
        let new_unit = &units[1];
        assert_eq!(new_unit.person_id, 0xAAAA_BBBB);
        assert_eq!(new_unit.active_class, 0xCCCC_DDDD);
        assert_eq!(new_unit.level, 1);
        assert_eq!(new_unit.exp, 0);
        assert_eq!(new_unit.stats, crate::domain::unit::UnitStats::default());
        assert_eq!(new_unit.hp, 20);
        assert_eq!(new_unit.hp_stock, 20);
        // Nothing from the template record may leak into the new character. The section count is
        // preserved so the record keeps the file's structural shape, but every list is empty.
        assert!(new_unit.masteries.is_empty());
        assert!(new_unit.classes.is_empty());
        assert!(new_unit.items.is_empty());
        assert_eq!(new_unit.skill_lists.len(), 2);
        assert!(new_unit.skill_lists.iter().all(Vec::is_empty));
        let template_after = save.unit_at(0).expect("template unit after append");
        assert_eq!(template_after.level, template_before.level);
        assert_eq!(template_after.exp, template_before.exp);
        assert_eq!(template_after.hp, template_before.hp);
        assert_eq!(template_after.hp_stock, template_before.hp_stock);
        assert_eq!(template_after.stats, template_before.stats);
        assert_eq!(template_after.masteries, template_before.masteries);
        assert_eq!(template_after.classes, template_before.classes);
        assert_eq!(template_after.items, template_before.items);
        assert_eq!(template_after.skill_lists, template_before.skill_lists);
        assert_eq!(template_after.person_id, 0x1111_2222);

        // The synthesized record survives a full container round-trip and a re-parse.
        let bytes = save.to_bytes(3).expect("serialize synthesized unit");
        let reparsed = SaveFile::from_bytes(bytes, None).expect("reparse synthesized unit");
        let reparsed_units = reparsed.units().expect("units after round-trip");
        assert_eq!(reparsed_units.len(), 2);
        assert_eq!(reparsed_units[1].person_id, 0xAAAA_BBBB);
        assert!(reparsed_units[1].items.is_empty());
        assert_eq!(reparsed_units[1].skill_lists.len(), 2);
        assert!(reparsed_units[1].skill_lists.iter().all(Vec::is_empty));
    }

    #[test]
    fn test_new_unit_rejects_a_character_that_already_exists() {
        let mut save = minimal_unit_save();
        let error = save
            .new_unit(0, 0x1111_2222, 0xCCCC_DDDD)
            .expect_err("duplicate character must be rejected");
        assert!(matches!(error, SaveError::DuplicateCharacter(0x1111_2222)));
        assert_eq!(save.units().expect("units unchanged").len(), 1);

        save.new_unit(0, 0xAAAA_BBBB, 0xCCCC_DDDD)
            .expect("first identity is accepted");
        let error = save
            .new_unit(0, 0xAAAA_BBBB, 0xDDDD_EEEE)
            .expect_err("second record with the same identity must be rejected");
        assert!(matches!(error, SaveError::DuplicateCharacter(0xAAAA_BBBB)));
        assert_eq!(save.units().expect("units unchanged").len(), 2);
    }

    #[test]
    fn test_unit_at_rejects_stale_pool_count() {
        let mut save = minimal_unit_save();
        write_u16_le(&mut save.container.payload[10..12], 2);
        assert!(save.units().is_err());
        assert!(save.unit_at(1).is_err());
    }

    #[test]
    fn test_unit_count_and_find_by_pid() {
        let save = minimal_unit_save();
        assert_eq!(save.unit_count(), 1);
        assert_eq!(save.find_unit_index_by_pid(0x1111_2222).unwrap(), Some(0));
        assert_eq!(save.find_unit_index_by_pid(0x9999_9999).unwrap(), None);
    }

    #[test]
    fn test_set_flag_without_game_user_data_fails_closed() {
        let mut save = minimal_unit_save();
        let map_start = 4;
        write_u32_le(
            &mut save.container.payload[map_start..map_start + 4],
            encode_ptr(map_start + 3, 0),
        );
        assert!(save.set_flag(0xAAAA, 1).is_err());
    }

    /// Minimal payload with a single `GameUserData` block `[4, 64)`; body starts at 8.
    fn gamedata_save() -> SaveFile {
        let mut payload = vec![0u8; 72];
        let table_offset = 64;
        write_u32_le(&mut payload[0..4], encode_ptr(table_offset, 1));
        write_u32_le(&mut payload[4..8], encode_ptr(64, 0));
        write_u32_le(
            &mut payload[table_offset..table_offset + 4],
            fnv1_32(b"GameUserData"),
        );
        write_u32_le(
            &mut payload[table_offset + 4..table_offset + 8],
            encode_ptr(4, 0),
        );
        payload[8] = 23; // GameUserData body tag
        write_u32_le(&mut payload[14..18], 1234); // gold
        SaveFile::from_payload(payload).expect("gamedata save")
    }

    #[test]
    fn test_economy_rejects_short_game_user_data_block() {
        let mut save = gamedata_save();
        assert_eq!(save.economy().expect("economy").expect("some").gold, 1234);

        // Sentinel bytes in the block that follows the declared GameUserData end.
        write_u32_le(&mut save.container_mut().payload[18..22], 0xEEEE_EEEE);
        let payload_before = save.container().payload.clone();

        // Shrink the declared block end so the body is shorter than the 19 currency
        // bytes; the adjacent sentinel must never be read as renown/karma.
        {
            let block = save
                .block_table
                .blocks
                .iter_mut()
                .find(|b| b.name == "GameUserData")
                .expect("GameUserData block");
            block.end = block.start + 4 + 10;
        }

        assert!(matches!(
            save.economy().expect_err("short block must be rejected"),
            SaveError::Corrupted(_)
        ));
        assert!(save.set_gold(7).is_err());
        assert!(save.set_currencies(1, 2).is_err());
        // No mutation reached the payload before the boundary check failed.
        assert_eq!(save.container().payload, payload_before);
    }
    #[test]
    fn test_convoy_locate_requires_transporter_block() {
        let save = minimal_unit_save();
        assert!(matches!(
            save.locate_convoy_node(),
            Err(SaveError::BlockNotFound(_))
        ));
    }

    #[test]
    fn test_convoy_locate_rejects_transporter_without_convoy_node() {
        let node_end = 100;
        let table_offset = 108;
        let mut payload = vec![0u8; table_offset + 8];
        write_u32_le(&mut payload[0..4], encode_ptr(table_offset, 1));
        write_u32_le(&mut payload[4..8], encode_ptr(node_end, 0));
        payload[8] = 0; // not a convoy tag
        write_u32_le(
            &mut payload[table_offset..table_offset + 4],
            fnv1_32(b"Transporter"),
        );
        write_u32_le(
            &mut payload[table_offset + 4..table_offset + 8],
            encode_ptr(4, 0),
        );
        let save = SaveFile::from_payload(payload).expect("parse save");
        assert!(matches!(
            save.locate_convoy_node(),
            Err(SaveError::Corrupted(_))
        ));
    }
}
