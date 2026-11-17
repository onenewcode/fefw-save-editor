//! Block table parsing and SaveTree object graph representation.

use std::collections::HashMap;

use super::endian::{read_u16_le, read_u32_le};
use super::hash::fnv1_32;
use super::pointer::{decode_ptr_usize, ptr_top_byte};
use crate::error::{Result, SaveError};

pub const BLOCK_NAMES: [&str; 20] = [
    "Header",
    "GameSound",
    "GameSchedule",
    "GameUserData",
    "HubData",
    "GmapSpotMgr",
    "GmapTroopMgr",
    "GameGmapData",
    "GameRestartData",
    "SubquestData",
    "SideStoryData",
    "Calendar",
    "RecommendData",
    "Random",
    "UnitPool",
    "RidePool",
    "LegionPool",
    "Transporter",
    "HubSeq",
    "Data",
];

/// Known block name FNV-1 32 hashes precomputed at compile-time.
pub const KNOWN_BLOCK_HASHES: [(u32, &str); 20] = [
    (fnv1_32(b"Header"), "Header"),
    (fnv1_32(b"GameSound"), "GameSound"),
    (fnv1_32(b"GameSchedule"), "GameSchedule"),
    (fnv1_32(b"GameUserData"), "GameUserData"),
    (fnv1_32(b"HubData"), "HubData"),
    (fnv1_32(b"GmapSpotMgr"), "GmapSpotMgr"),
    (fnv1_32(b"GmapTroopMgr"), "GmapTroopMgr"),
    (fnv1_32(b"GameGmapData"), "GameGmapData"),
    (fnv1_32(b"GameRestartData"), "GameRestartData"),
    (fnv1_32(b"SubquestData"), "SubquestData"),
    (fnv1_32(b"SideStoryData"), "SideStoryData"),
    (fnv1_32(b"Calendar"), "Calendar"),
    (fnv1_32(b"RecommendData"), "RecommendData"),
    (fnv1_32(b"Random"), "Random"),
    (fnv1_32(b"UnitPool"), "UnitPool"),
    (fnv1_32(b"RidePool"), "RidePool"),
    (fnv1_32(b"LegionPool"), "LegionPool"),
    (fnv1_32(b"Transporter"), "Transporter"),
    (fnv1_32(b"HubSeq"), "HubSeq"),
    (fnv1_32(b"Data"), "Data"),
];

/// Look up a known block name from its FNV-1 32 hash without any heap allocation.
#[inline]
pub fn lookup_block_name(hash: u32) -> Option<&'static str> {
    for &(h, name) in &KNOWN_BLOCK_HASHES {
        if h == hash {
            return Some(name);
        }
    }
    None
}

/// A major top-level block inside the decompressed payload.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Block {
    pub name: String,
    pub hash: u32,
    /// Byte offset where the (hash, ptr) entry resides in the block table.
    pub at: usize,
    /// Start byte offset of the block data.
    pub start: usize,
    /// End byte offset of the block data.
    pub end: usize,
}

/// The block table extracted from the root of the save payload.
#[derive(Debug, Clone)]
pub struct BlockTable {
    pub version: u8,
    pub table_offset: usize,
    pub blocks: Vec<Block>,
}

impl BlockTable {
    /// Parse the block table from a decompressed save payload.
    pub fn parse(payload: &[u8]) -> Result<Self> {
        if payload.len() < 12 {
            return Err(SaveError::PayloadTooShort(payload.len(), 12));
        }

        let ver_word = read_u32_le(&payload[0..4]);
        let version = ptr_top_byte(ver_word);
        let table_offset = match decode_ptr_usize(ver_word) {
            Some(p) if p > 0 && p < payload.len() => p,
            _ => {
                return Err(SaveError::Corrupted(
                    "Invalid root block table pointer".to_string(),
                ));
            }
        };

        let mut blocks = Vec::new();
        let mut i = table_offset;

        while i + 8 <= payload.len() {
            let nh = read_u32_le(&payload[i..i + 4]);
            let start_raw = read_u32_le(&payload[i + 4..i + 8]);
            let start = match decode_ptr_usize(start_raw) {
                Some(s) if s >= 4 && s < payload.len().saturating_sub(4) => s,
                _ => {
                    i += 8;
                    continue;
                }
            };

            let end_raw = read_u32_le(&payload[start..start + 4]);
            let end = match decode_ptr_usize(end_raw) {
                Some(e) if e > start && e <= payload.len() => e,
                _ => {
                    i += 8;
                    continue;
                }
            };

            let name = match lookup_block_name(nh) {
                Some(n) => n.to_string(),
                None => format!("#{:08X}", nh),
            };

            blocks.push(Block {
                name,
                hash: nh,
                at: i,
                start,
                end,
            });

            i += 8;
        }

        if blocks.is_empty() {
            return Err(SaveError::Corrupted("Block table is empty".to_string()));
        }

        blocks.sort_by_key(|b| b.start);

        Ok(Self {
            version,
            table_offset,
            blocks,
        })
    }

    /// Lookup block by name.
    pub fn get(&self, name: &str) -> Option<&Block> {
        self.blocks.iter().find(|b| b.name == name)
    }
}

/// An object node in the save hierarchy.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Node {
    pub start: usize,
    pub end: usize,
    pub is_struct: bool,
    pub parent: isize,
    pub leaf: bool,
}

/// A pointer reference between objects in the save hierarchy.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ref {
    pub at: usize,
    pub target: usize,
    pub is_end: bool,
    pub owner: usize,
}

/// Structural AST representing all nested objects and pointers in the payload.
#[derive(Debug, Clone)]
pub struct SaveTree {
    pub nodes: Vec<Node>,
    pub refs: Vec<Ref>,
    pub u_starts: Vec<usize>,
    pub u_ends: Vec<usize>,
}

impl SaveTree {
    /// Walk and build the complete AST graph from the payload.
    pub fn read(payload: &[u8]) -> Result<Self> {
        if payload.len() < 4 {
            return Err(SaveError::PayloadTooShort(payload.len(), 4));
        }

        let n = payload.len();
        let mut u_starts = Vec::new();
        let mut u_ends = Vec::new();

        if n >= 84 {
            for i in (0..=n - 84).step_by(4) {
                let v = read_u32_le(&payload[i..i + 4]);
                if (v >> 24) != 0 {
                    continue;
                }
                if let Some(p) = decode_ptr_usize(v)
                    .filter(|&p| p <= n && (p & 3) == 0 && is_unit(payload, i, p))
                {
                    u_starts.push(i);
                    u_ends.push(p);
                }
            }
        }

        let mut tree = Self {
            nodes: Vec::new(),
            refs: Vec::new(),
            u_starts,
            u_ends,
        };

        let end = tree.walk(payload, 0, n, -1, false)?;
        if end != n {
            return Err(SaveError::Corrupted(format!(
                "Save objects end at 0x{:X}, not payload end 0x{:X}",
                end, n
            )));
        }

        Ok(tree)
    }

    /// Find node index with exact start offset.
    pub fn node_at(&self, start: usize) -> Option<usize> {
        self.nodes.iter().position(|n| n.start == start)
    }

    /// Find innermost enclosing node for range `[from..to]`.
    pub fn innermost(&self, from: usize, to: usize) -> Option<usize> {
        self.nodes
            .iter()
            .enumerate()
            .filter(|(_, n)| n.start < from && to <= n.end)
            .max_by_key(|(_, n)| n.start)
            .map(|(i, _)| i)
    }

    /// Check if `node` is ancestor or self of `of`.
    pub fn is_ancestor_or_self(&self, node: usize, of: usize) -> bool {
        let mut cur = of as isize;
        let mut depth = 0;
        let max_depth = self.nodes.len();
        while cur >= 0 && depth < max_depth {
            let idx = cur as usize;
            if idx >= self.nodes.len() {
                break;
            }
            if idx == node {
                return true;
            }
            cur = self.nodes[idx].parent;
            depth += 1;
        }
        false
    }

    fn crosses_unit(&self, start: usize, end: usize) -> bool {
        let Some(start_plus_one) = start.checked_add(1) else {
            return false;
        };
        let i = match self.u_starts.binary_search(&start_plus_one) {
            Ok(idx) => idx,
            Err(idx) => idx,
        };
        let mut k = i;
        while k < self.u_starts.len() && self.u_starts[k] < end {
            if self.u_ends[k] > end {
                return true;
            }
            k += 1;
        }
        if i > 0 {
            let limit = i.saturating_sub(64);
            let mut j = (i - 1) as isize;
            while j >= limit as isize {
                let idx = j as usize;
                if self.u_starts[idx] < start && start < self.u_ends[idx] && self.u_ends[idx] < end
                {
                    return true;
                }
                j -= 1;
            }
        }
        false
    }

    fn is_struct(&self, payload: &[u8], at: usize, limit: usize) -> bool {
        let v = read_u32_le(&payload[at..at + 4]);
        let cnt = (v >> 24) as usize;
        let base = match decode_ptr_usize(v) {
            Some(b) => b,
            None => return false,
        };
        let Some(member_end) = base.checked_add(8 * cnt) else {
            return false;
        };
        if !(1..64).contains(&cnt) || base <= at || (base & 3) != 0 || member_end > limit {
            return false;
        }
        for i in 0..cnt {
            let entry_at = base + 8 * i;
            let m = read_u32_le(&payload[entry_at + 4..entry_at + 8]);
            let t = match decode_ptr_usize(m) {
                Some(p) => p,
                None => return false,
            };
            if (m >> 24) != 0 || t <= at || t >= base || (t & 3) != 0 {
                return false;
            }
        }
        true
    }

    fn scan(
        &mut self,
        payload: &[u8],
        mut at: usize,
        end: usize,
        parent: usize,
        members: Option<&HashMap<usize, u32>>,
    ) -> Result<usize> {
        let leaf_subquest = fnv1_32(b"SubquestData");
        let leaf_header = fnv1_32(b"Header");

        while at + 4 <= end {
            let v = read_u32_le(&payload[at..at + 4]);
            let t = decode_ptr_usize(v);

            if let Some(&name_hash) = members.and_then(|m| m.get(&at)) {
                let is_leaf_blk =
                    (name_hash == leaf_header || name_hash == leaf_subquest) && parent == 0;
                at = self.walk(payload, at, end, parent as isize, is_leaf_blk)?;
                continue;
            }

            let bad = match t {
                None => true,
                Some(target) => {
                    (v >> 24) != 0
                        || target < at + 4
                        || target > end
                        || (target & 3) != 0
                        || self.crosses_unit(at, target)
                }
            };

            if bad && ((v >> 24) == 0 || !self.is_struct(payload, at, end)) {
                at += 4;
            } else {
                at = self.walk(payload, at, end, parent as isize, false)?;
            }
        }
        Ok(at)
    }

    fn walk_unit(&mut self, payload: &[u8], at: usize, end: usize, index: usize) {
        let Some(section_at) = at.checked_add(72) else {
            return;
        };
        if section_at.checked_add(4).is_none_or(|stop| stop > end) {
            return;
        }
        let p = read_u32_le(&payload[section_at..section_at + 4]);
        let q = match decode_ptr_usize(p) {
            Some(v) => v,
            None => return,
        };
        if q < section_at || q + 8 > end {
            return;
        }

        self.nodes.push(Node {
            start: section_at,
            end: q,
            is_struct: false,
            parent: index as isize,
            leaf: true,
        });
        self.refs.push(Ref {
            at: section_at,
            target: q,
            is_end: true,
            owner: self.nodes.len() - 1,
        });

        let mut cur = q + 8;
        while cur + 4 <= end {
            let v = read_u32_le(&payload[cur..cur + 4]);
            if let Some(t) = decode_ptr_usize(v)
                .filter(|&t| (v >> 24) == 0 && cur + 4 <= t && t <= end && (t & 3) == 0)
            {
                self.nodes.push(Node {
                    start: cur,
                    end: t,
                    is_struct: false,
                    parent: index as isize,
                    leaf: true,
                });
                self.refs.push(Ref {
                    at: cur,
                    target: t,
                    is_end: true,
                    owner: self.nodes.len() - 1,
                });
                cur = t;
                continue;
            }
            break;
        }
    }

    fn walk(
        &mut self,
        payload: &[u8],
        at: usize,
        limit: usize,
        parent: isize,
        leaf_block: bool,
    ) -> Result<usize> {
        if at.checked_add(4).is_none_or(|end| end > limit) {
            return Err(SaveError::PayloadTooShort(
                payload.len(),
                at.saturating_add(4),
            ));
        }

        if (at & 3) != 0 {
            return Err(SaveError::Corrupted(format!(
                "Unaligned object at 0x{:X}",
                at
            )));
        }

        let v = read_u32_le(&payload[at..at + 4]);
        let count = self.nodes.len();

        if (v >> 24) != 0 {
            let cnt = (v >> 24) as usize;
            let base = match decode_ptr_usize(v) {
                Some(b)
                    if b >= at + 4
                        && b.checked_add(8 * cnt)
                            .is_some_and(|member_end| member_end <= limit) =>
                {
                    b
                }
                _ => {
                    return Err(SaveError::Corrupted(format!("Bad struct at 0x{:X}", at)));
                }
            };

            self.nodes.push(Node {
                start: at,
                end: base + 8 * cnt,
                is_struct: true,
                parent,
                leaf: false,
            });
            self.refs.push(Ref {
                at,
                target: base,
                is_end: false,
                owner: count,
            });

            let mut members = HashMap::new();
            for i in 0..cnt {
                let entry_at = base + 8 * i;
                let name_hash = read_u32_le(&payload[entry_at..entry_at + 4]);
                let target_raw = read_u32_le(&payload[entry_at + 4..entry_at + 8]);
                let m = match decode_ptr_usize(target_raw) {
                    Some(p) => p,
                    None => {
                        return Err(SaveError::Corrupted(format!(
                            "Invalid struct member ptr at 0x{:X}",
                            entry_at + 4
                        )));
                    }
                };

                self.refs.push(Ref {
                    at: entry_at + 4,
                    target: m,
                    is_end: false,
                    owner: count,
                });
                members.entry(m).or_insert(name_hash);
            }

            let scanned = self.scan(payload, at + 4, base, count, Some(&members))?;
            if scanned != base {
                return Err(SaveError::Corrupted(format!(
                    "Struct at 0x{:X} runs over member table",
                    at
                )));
            }

            return Ok(base + 8 * cnt);
        }

        let q = match decode_ptr_usize(v) {
            Some(target) if target >= at + 4 && target <= limit => target,
            _ => {
                return Err(SaveError::Corrupted(format!(
                    "Bad end pointer at 0x{:X}",
                    at
                )));
            }
        };

        let unit = is_unit(payload, at, q);
        let leaf = unit
            || leaf_block
            || is_embedded(payload, at, q)
            || is_map(payload, at, q)
            || is_convoy(payload, at, q);

        self.nodes.push(Node {
            start: at,
            end: q,
            is_struct: false,
            parent,
            leaf: leaf && !unit,
        });
        self.refs.push(Ref {
            at,
            target: q,
            is_end: true,
            owner: count,
        });

        if unit {
            self.walk_unit(payload, at, q, count);
        } else if !leaf {
            self.scan(payload, at + 4, q, count, None)?;
        }

        Ok(q)
    }
}

pub fn is_unit(p: &[u8], at: usize, end: usize) -> bool {
    if end > p.len() || end.saturating_sub(at) < 84 || at + 76 > end {
        return false;
    }
    if read_u16_le(&p[at + 4..at + 6]) != 36 {
        return false;
    }
    let v = read_u32_le(&p[at + 72..at + 76]);
    let q = match decode_ptr_usize(v) {
        Some(val) => val,
        None => return false,
    };
    (v >> 24) == 0
        && q > at + 76
        && q.checked_add(8).is_some_and(|stop| stop <= end)
        && (q & 3) == 0
        && read_u32_le(&p[q..q + 4]) == 0xFFFF_FFFF
}

pub fn is_convoy(p: &[u8], at: usize, end: usize) -> bool {
    if end > p.len() || end.saturating_sub(at) < 8 || p.get(at + 4) != Some(&1) {
        return false;
    }
    let n = read_u16_le(&p[at + 5..at + 7]) as usize;
    let mut i = at + 7;
    for _ in 0..n {
        if i + 2 > end {
            return false;
        }
        let q = read_u16_le(&p[i..i + 2]);
        i += 2;
        if q != 0 {
            if i >= end {
                return false;
            }
            let b = p[i];
            i += match b {
                65 => 5,
                97 => 13,
                _ => end - i,
            };
            if i > end {
                return false;
            }
        }
    }
    end.saturating_sub(i) < 4
}

pub fn is_embedded(p: &[u8], at: usize, end: usize) -> bool {
    if end <= p.len() && at.checked_add(12).is_some_and(|stop| stop <= end) {
        let v = read_u32_le(&p[at + 4..at + 8]);
        if v != crate::infra::container::MAGIC {
            return read_u32_le(&p[at + 8..at + 12]) == crate::infra::container::MAGIC;
        }
        return true;
    }
    false
}

pub fn is_map(p: &[u8], at: usize, end: usize) -> bool {
    if end > p.len() || end.saturating_sub(at) < 12 || p.get(at + 4) != Some(&0) {
        return false;
    }
    let n = read_u16_le(&p[at + 5..at + 7]) as usize;
    let mut i = at + 7;
    for _ in 0..n {
        i += 4;
        if i >= end {
            return false;
        }
        i += if p[i] == 0xFF { 5 } else { 1 };
    }
    if n > 5 {
        return end.saturating_sub(i) <= 4;
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::infra::endian::write_u32_le;
    use crate::infra::pointer::encode_ptr;

    #[test]
    fn test_synthetic_tree_structure() {
        assert!(BlockTable::parse(&[0u8; 8]).is_err());

        // Construct a minimal synthetic valid payload:
        // Offset 0: pointer to block table (at 64), 1 struct member
        // Total length = 64 + 8 = 72 bytes
        let mut payload = vec![0u8; 72];
        let table_offset = 64;
        let v = encode_ptr(table_offset, 1);
        write_u32_le(&mut payload[0..4], v);

        // Put block table entry at table_offset (64)
        // struct table: 1 entry pointing to member at 4
        write_u32_le(&mut payload[table_offset..table_offset + 4], 0x1234); // Name hash
        write_u32_le(
            &mut payload[table_offset + 4..table_offset + 8],
            encode_ptr(4, 0),
        );

        // Member at 4: simple leaf ending at table_offset (64)
        write_u32_le(&mut payload[4..8], encode_ptr(table_offset, 0));

        let tree = SaveTree::read(&payload).expect("read tree");
        assert!(!tree.nodes.is_empty());
        assert_eq!(tree.nodes[0].start, 0);
        assert_eq!(tree.nodes[0].end, 72); // table_offset + 8 * 1
    }

    #[test]
    fn test_ancestor_cycle_safety() {
        let tree = SaveTree {
            nodes: vec![
                Node {
                    start: 0,
                    end: 10,
                    is_struct: false,
                    parent: 1, // Cycle: 0 -> 1 -> 0
                    leaf: false,
                },
                Node {
                    start: 10,
                    end: 20,
                    is_struct: false,
                    parent: 0, // Cycle: 1 -> 0
                    leaf: false,
                },
            ],
            refs: vec![],
            u_starts: vec![],
            u_ends: vec![],
        };
        // Must terminate safely and return false without hanging in infinite loop
        assert!(!tree.is_ancestor_or_self(99, 0));
        assert!(tree.is_ancestor_or_self(1, 0));
    }

    #[test]
    fn test_save_tree_rejects_short_payload() {
        for len in 0..4 {
            let payload = vec![0u8; len];
            assert!(
                SaveTree::read(&payload).is_err(),
                "expected an error for {len}-byte payload"
            );
        }
    }

    #[test]
    fn test_save_tree_does_not_panic_on_arbitrary_bytes() {
        let mut state = 0x1234_5678_9ABC_DEF0u64;
        for _ in 0..1_000 {
            let len = (state as usize % 512) + 12;
            let mut payload = vec![0u8; len];
            for byte in &mut payload {
                state ^= state << 13;
                state ^= state >> 7;
                state ^= state << 17;
                *byte = state as u8;
            }
            let _ = SaveTree::read(&payload);
        }
    }

    #[test]
    fn test_tree_helpers_reject_overflowing_offsets() {
        let tree = SaveTree {
            nodes: vec![],
            refs: vec![],
            u_starts: vec![usize::MAX],
            u_ends: vec![usize::MAX],
        };
        assert!(!tree.crosses_unit(usize::MAX, usize::MAX));

        let mut payload = vec![0u8; 84];
        write_u32_le(&mut payload[0..4], u32::MAX);
        assert!(!is_embedded(&payload, usize::MAX, usize::MAX));
    }

    #[test]
    fn test_tree_helpers_reject_end_beyond_slice_len() {
        let payload = vec![0u8; 32];
        assert!(!is_unit(&payload, 0, 100));
        assert!(!is_convoy(&payload, 0, 100));
        assert!(!is_embedded(&payload, 0, 100));
        assert!(!is_map(&payload, 0, 100));
    }
}
