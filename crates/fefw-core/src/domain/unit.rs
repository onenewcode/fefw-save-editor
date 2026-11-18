//! Domain entities and mutation operations for Units in FEFW.
//!
//! Handles:
//! - 9 Gained stats from level-ups (s16): HP gained, Str, Mag, Dex, Spd, Lck, Def, Res, Cha
//! - Level, EXP, Max HP
//! - Active Class and unlocked classes list
//! - 13 Weapon Masteries (exp 0..2560 thresholds)
//! - Section 0 carried items (normal 0x41 vs forged 0x61)
//! - Sections 1..N combat arts & skill lists (tag 0x43)

use crate::infra::endian::{
    read_i16_le, read_u16_le, read_u32_le, write_i16_le, write_u16_le, write_u32_le,
};

use serde::{Deserialize, Serialize};

use crate::error::{Result, SaveError};

/// 9 stats gained from level-ups (stored at unit.start + 37 + i * 2 as s16 LE: HP gained, Str, Mag, Dex, Spd, Lck, Def, Res, Cha).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct UnitStats {
    pub hp_gained: i16,
    pub str: i16,
    pub mag: i16,
    pub dex: i16,
    pub spd: i16,
    pub lck: i16,
    pub def: i16,
    pub res: i16,
    pub cha: i16,
}

impl UnitStats {
    pub const fn all(val: i16) -> Self {
        Self {
            hp_gained: val,
            str: val,
            mag: val,
            dex: val,
            spd: val,
            lck: val,
            def: val,
            res: val,
            cha: val,
        }
    }

    pub fn from_slice(stats: &[i16]) -> Self {
        Self {
            hp_gained: stats.first().copied().unwrap_or(0),
            str: stats.get(1).copied().unwrap_or(0),
            mag: stats.get(2).copied().unwrap_or(0),
            dex: stats.get(3).copied().unwrap_or(0),
            spd: stats.get(4).copied().unwrap_or(0),
            lck: stats.get(5).copied().unwrap_or(0),
            def: stats.get(6).copied().unwrap_or(0),
            res: stats.get(7).copied().unwrap_or(0),
            cha: stats.get(8).copied().unwrap_or(0),
        }
    }

    pub fn to_array(&self) -> [i16; 9] {
        [
            self.hp_gained,
            self.str,
            self.mag,
            self.dex,
            self.spd,
            self.lck,
            self.def,
            self.res,
            self.cha,
        ]
    }
}

/// Carried inventory item entry (Section 0 of unit record).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CarriedItem {
    pub id: u32,
    pub tag: u8,        // 0x41 ('A') for standard (5B), 0x61 ('a') for forged (13B)
    pub extra: [u8; 8], // forge metadata, meaningful only when tag == 0x61
}

impl CarriedItem {
    pub fn normal(id: u32) -> Self {
        Self {
            id,
            tag: 0x41,
            extra: [0; 8],
        }
    }

    pub fn forged(id: u32, extra: [u8; 8]) -> Self {
        Self {
            id,
            tag: 0x61,
            extra,
        }
    }

    pub fn serialize(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(if self.tag == 0x61 { 13 } else { 5 });
        self.write_to(&mut out);
        out
    }

    /// Write serialized item bytes into an existing buffer without separate heap allocation.
    pub fn write_to(&self, out: &mut Vec<u8>) {
        out.push(self.tag);
        let mut id_bytes = [0u8; 4];
        write_u32_le(&mut id_bytes, self.id);
        out.extend_from_slice(&id_bytes);
        if self.tag == 0x61 {
            out.extend_from_slice(&self.extra);
        }
    }

    /// Try parsing a carried item from a byte slice, returning the item and the number of bytes consumed.
    pub fn try_parse(slice: &[u8]) -> Option<(Self, usize)> {
        if slice.len() < 5 {
            return None;
        }
        let tag = slice[0];
        let id = read_u32_le(&slice[1..5]);
        match tag {
            0x41 => Some((Self::normal(id), 5)),
            0x61 if slice.len() >= 13 => {
                let mut extra = [0u8; 8];
                extra.copy_from_slice(&slice[5..13]);
                Some((Self::forged(id, extra), 13))
            }
            _ => None,
        }
    }
}

/// Weapon mastery entry (discipline index + EXP 0..2560).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WeaponMastery {
    pub discipline: u8,
    pub exp: u16,
}

/// Unlocked class list entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UnitClassEntry {
    pub class_id: u32,
    pub value: u8,
    pub flags: u8,
}

/// Rich domain aggregate for a single character unit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnitAggregate {
    pub start: usize,
    pub end: usize,
    pub flags: u16,
    pub person_id: u32,
    pub active_class: u32,
    pub progress: [u8; 9], // 9 bytes at +26
    pub stats: UnitStats,
    pub level: u8,
    pub exp: u8,
    pub hp: u32,
    pub max_hp: u32,
    pub masteries: Vec<WeaponMastery>,
    pub classes: Vec<UnitClassEntry>,
    pub items: Vec<CarriedItem>,
    pub skill_lists: Vec<Vec<u32>>,
    /// Byte range of the carried-items section body, when the record carries one.
    pub item_section_range: Option<(usize, usize)>,
    /// Byte ranges of each skill list section body, in `skill_lists` order.
    ///
    /// A list body starts just after its section's successor pointer and ends where the next
    /// section begins. The tuple is `(body_start, body_end, entry_offsets)`, where each entry
    /// offset points at the entry's tag byte. Editing a slot in place needs these bounds so the
    /// write never crosses into a neighbouring section or another object, and so a same-size
    /// replacement never has to move any byte.
    pub skill_list_ranges: Vec<(usize, usize, Vec<usize>)>,
}

impl UnitAggregate {
    /// Parse unit record from decompressed payload at given byte offset.
    pub fn parse(payload: &[u8], at: usize) -> Result<Self> {
        if at + 76 > payload.len() {
            return Err(SaveError::PayloadTooShort(payload.len(), at + 76));
        }

        let end_raw = read_u32_le(&payload[at..at + 4]);
        let end = match crate::infra::pointer::decode_ptr_usize(end_raw) {
            Some(e) if e > at && e <= payload.len() => e,
            _ => {
                return Err(SaveError::Corrupted(format!(
                    "Invalid unit end pointer at 0x{:X}",
                    at
                )));
            }
        };

        let flags = read_u16_le(&payload[at + 8..at + 10]);
        let person_id = read_u32_le(&payload[at + 10..at + 14]);
        let active_class = read_u32_le(&payload[at + 14..at + 18]);
        let mut progress = [0u8; 9];
        progress.copy_from_slice(&payload[at + 26..at + 35]);

        let mut stats_arr = [0i16; 9];
        for i in 0..9 {
            stats_arr[i] = read_i16_le(&payload[at + 37 + i * 2..at + 39 + i * 2]);
        }
        let stats = UnitStats::from_slice(&stats_arr);

        let level = payload.get(at + 59).copied().unwrap_or(1);
        let exp = if at + 62 <= payload.len() {
            let raw_exp = read_u16_le(&payload[at + 60..at + 62]);
            let into = (raw_exp as i32) - ((level.max(1) as i32 - 1) * 100);
            if (0..=99).contains(&into) {
                into as u8
            } else {
                (raw_exp % 100) as u8
            }
        } else {
            payload.get(at + 60).copied().unwrap_or(0)
        };
        let hp = if at + 66 <= payload.len() {
            read_u16_le(&payload[at + 64..at + 66]) as u32
        } else {
            0
        };
        let max_hp = if at + 68 <= payload.len() {
            read_u16_le(&payload[at + 66..at + 68]) as u32
        } else {
            hp
        };

        // Parse section 0 pointer at at + 72
        let sec_ptr_raw = read_u32_le(&payload[at + 72..at + 76]);
        let sec = match crate::infra::pointer::decode_ptr_usize(sec_ptr_raw) {
            Some(s) if s > at + 76 && s <= end => s,
            _ => {
                return Err(SaveError::Corrupted(format!(
                    "Invalid unit section pointer at 0x{:X}",
                    at + 72
                )));
            }
        };

        // Masteries & classes between at + 76 and sec
        let mut i = at + 76;
        let mut masteries = Vec::new();
        if i < sec {
            let nm = payload[i] as usize;
            i += 1;
            for _ in 0..nm {
                if i + 3 > sec {
                    break;
                }
                let discipline = payload[i];
                let exp = read_u16_le(&payload[i + 1..i + 3]);
                masteries.push(WeaponMastery { discipline, exp });
                i += 3;
            }
        }

        let mut classes = Vec::new();
        if i < sec {
            let nc = payload[i] as usize;
            i += 1;
            let max_possible = (sec - i) / 6;
            let actual_nc = nc.min(max_possible);
            for _ in 0..actual_nc {
                let cid = read_u32_le(&payload[i..i + 4]);
                let val = payload[i + 4];
                let flg = payload[i + 5];
                classes.push(UnitClassEntry {
                    class_id: cid,
                    value: val,
                    flags: flg,
                });
                i += 6;
            }
        }

        // Parse sections: Section 0 is items, Section 1..N are skill lists
        let mut items = Vec::new();
        let mut item_section_range = None;
        let mut skill_lists = Vec::new();
        let mut skill_list_ranges = Vec::new();
        let mut cur = sec + 8;
        let mut sec_idx = 0;

        while cur + 4 <= end && sec_idx < 16 {
            let nxt_raw = read_u32_le(&payload[cur..cur + 4]);
            let nxt = match crate::infra::pointer::decode_ptr_usize(nxt_raw) {
                Some(p) if p > cur && p <= end => p,
                _ => break,
            };

            let mut j = cur + 4;
            if sec_idx == 0 {
                item_section_range = Some((cur + 4, nxt));
                // Carried items
                while j < nxt {
                    if let Some((item, consumed)) = CarriedItem::try_parse(&payload[j..nxt]) {
                        items.push(item);
                        j += consumed;
                    } else {
                        j += 1;
                    }
                }
            } else {
                // Skills / Arts. Each entry is a tagged record; the slot offsets are kept so a
                // value can be replaced in place without moving any other byte.
                let body_start = cur + 4;
                let mut skills = Vec::new();
                let mut offsets = Vec::new();
                while j + 5 <= nxt {
                    let b = payload[j];
                    if b == 0x43 || b == 0x41 {
                        let id = read_u32_le(&payload[j + 1..j + 5]);
                        offsets.push(j);
                        skills.push(id);
                        j += 5;
                    } else if b == 0x61 && j + 13 <= nxt {
                        let id = read_u32_le(&payload[j + 1..j + 5]);
                        offsets.push(j);
                        skills.push(id);
                        j += 13;
                    } else {
                        j += 1;
                    }
                }
                skill_lists.push(skills);
                skill_list_ranges.push((body_start, nxt, offsets));
            }

            cur = nxt;
            sec_idx += 1;
        }

        Ok(Self {
            start: at,
            end,
            flags,
            person_id,
            active_class,
            progress,
            stats,
            level,
            exp,
            hp,
            max_hp,
            masteries,
            classes,
            items,
            item_section_range,
            skill_lists,
            skill_list_ranges,
        })
    }

    /// Mutate gained stats in-place inside the raw payload buffer.
    pub fn write_stats_in_place(&self, payload: &mut [u8], stats: UnitStats) {
        let arr = stats.to_array();
        for (i, &val) in arr.iter().enumerate() {
            let off = self.start + 37 + i * 2;
            if off + 2 <= payload.len() {
                write_i16_le(&mut payload[off..off + 2], val);
            }
        }
    }

    /// Mutate level and EXP in-place.
    /// The save format stores level as u8 at +59 and cumulative total EXP
    /// `(level - 1) * 100 + exp` as u16 LE at +60..+62.
    pub fn write_level_exp_in_place(&self, payload: &mut [u8], level: u8, exp: u8) {
        if self.start + 62 <= payload.len() {
            payload[self.start + 59] = level;
            let effective_lvl = level.max(1) as u16;
            let total_exp = (effective_lvl - 1) * 100 + (exp as u16 % 100);
            write_u16_le(&mut payload[self.start + 60..self.start + 62], total_exp);
        }
    }

    /// Mutate Max HP in-place.
    pub fn write_hp_in_place(&self, payload: &mut [u8], hp: u32, max_hp: u32) {
        if self.start + 68 <= payload.len() {
            write_u16_le(
                &mut payload[self.start + 64..self.start + 66],
                (hp & 0xFFFF) as u16,
            );
            write_u16_le(
                &mut payload[self.start + 66..self.start + 68],
                (max_hp & 0xFFFF) as u16,
            );
        }
    }

    /// Mutate person ID (PID) hash in-place.
    pub fn write_person_id_in_place(&self, payload: &mut [u8], pid: u32) {
        if self.start + 14 <= payload.len() {
            write_u32_le(&mut payload[self.start + 10..self.start + 14], pid);
        }
    }

    /// Mutate active class JID hash in-place.
    pub fn write_active_class_in_place(&self, payload: &mut [u8], jid: u32) {
        if self.start + 18 <= payload.len() {
            write_u32_le(&mut payload[self.start + 14..self.start + 18], jid);
        }
    }

    /// Mutate weapon mastery EXP in-place.
    pub fn write_mastery_exp_in_place(&self, payload: &mut [u8], entry_idx: usize, exp: u16) {
        let off = self.start + 77 + entry_idx * 3 + 1;
        if off + 2 <= payload.len() {
            write_u16_le(&mut payload[off..off + 2], exp);
        }
    }

    /// Mutate unlocked class value in-place.
    pub fn write_class_value_in_place(&self, payload: &mut [u8], entry_idx: usize, value: u8) {
        let off = self.start + 77 + self.masteries.len() * 3 + 1 + entry_idx * 6 + 4;
        if off < payload.len() {
            payload[off] = value;
        }
    }

    /// Replaces one skill list entry's id in place, keeping the entry's tag and size.
    ///
    /// The write is rejected when the slot does not exist or its recorded entry offsets are
    /// stale relative to the current payload, because a wrong target would silently attribute a
    /// different combat art or passive skill to the record.
    ///
    /// # Errors
    ///
    /// Returns [`SaveError::Corrupted`] for an unknown list index, an unknown entry index, or
    /// entry offsets outside the record's own section range.
    pub fn write_skill_in_place(
        &self,
        payload: &mut [u8],
        list_idx: usize,
        entry_idx: usize,
        skill_id: u32,
    ) -> Result<()> {
        let (body_start, body_end, offsets) =
            self.skill_list_ranges.get(list_idx).ok_or_else(|| {
                SaveError::Corrupted(format!(
                    "skill list {list_idx} is outside this record's {} lists",
                    self.skill_list_ranges.len()
                ))
            })?;
        let offset = *offsets.get(entry_idx).ok_or_else(|| {
            SaveError::Corrupted(format!(
                "skill entry {entry_idx} is outside list {list_idx}'s {} entries",
                offsets.len()
            ))
        })?;
        if offset < *body_start || offset + 5 > *body_end {
            return Err(SaveError::Corrupted(format!(
                "skill entry {entry_idx} of list {list_idx} lies outside its section body"
            )));
        }
        if offset + 5 > payload.len() {
            return Err(SaveError::Corrupted(
                "skill entry lies outside the payload".to_string(),
            ));
        }
        // Only id-tagged entries are writable: their size is fixed, so no byte moves.
        let tag = payload[offset];
        if tag != 0x43 && tag != 0x41 {
            return Err(SaveError::Corrupted(format!(
                "skill entry {entry_idx} of list {list_idx} has an unsupported tag 0x{tag:02X}"
            )));
        }
        write_u32_le(&mut payload[offset + 1..offset + 5], skill_id);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_unit_stats_and_items() {
        let stats = UnitStats {
            str: 10,
            mag: 15,
            dex: 20,
            spd: 25,
            lck: 30,
            def: 35,
            res: 40,
            cha: 45,
            hp_gained: 50,
        };
        let arr = stats.to_array();
        assert_eq!(stats, UnitStats::from_slice(&arr));

        let normal = CarriedItem::normal(0x1234);
        let normal_bytes = normal.serialize();
        assert_eq!(normal_bytes.len(), 5);
        assert_eq!(read_u32_le(&normal_bytes[1..5]), 0x1234);
    }
}
