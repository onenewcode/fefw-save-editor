//! Support relationship matrix, points table, and conversation flags domain aggregate.
//!
//! Handles:
//! - Modulo-12 phase search for the 12-byte entry support point table in GameUserData:
//!   `[u32 pair_hash][u32 points (0..3200)][u32 extra]`
//! - In-place writing of points value while strictly preserving `extra`
//! - Mapping conversation flags `支援会話_<A>_<B>_<rank>`

use std::collections::{HashMap, HashSet};

use crate::infra::endian::{read_u32_le, write_u32_le};

pub const SUPPORT_ENTRY_SIZE: usize = 12;
pub const MAX_SUPPORT_POINTS: u32 = 3200;

/// A single support pair record in the save's sparse points table.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SupportEntry {
    pub pair_hash: u32,
    pub points: u32,
    pub extra: u32,
    pub offset: usize,
}

/// Domain aggregate for all support interactions and points.
#[derive(Debug, Clone, Default)]
pub struct SupportMatrixAggregate {
    pub entries: HashMap<u32, SupportEntry>,
}

impl SupportMatrixAggregate {
    /// Locate and parse the sparse 12-byte support points table inside `payload[start..end]`
    /// using modulo-12 residue phase detection against known pair hashes.
    pub fn scan_table(
        payload: &[u8],
        start: usize,
        end: usize,
        known_hashes: &HashSet<u32>,
    ) -> Option<Self> {
        if known_hashes.is_empty() || payload.len() < start + SUPPORT_ENTRY_SIZE {
            return None;
        }

        let stop = end
            .min(payload.len())
            .saturating_sub(SUPPORT_ENTRY_SIZE - 1);
        if stop <= start {
            return None;
        }

        let mut hits = Vec::new();
        for off in start..stop {
            let h = read_u32_le(&payload[off..off + 4]);
            if known_hashes.contains(&h) {
                hits.push(off);
            }
        }

        if hits.len() < 32 {
            return None;
        }

        // Determine dominant modulo-12 phase
        let mut phase_counts = [0usize; SUPPORT_ENTRY_SIZE];
        for &off in &hits {
            let r = (off - start) % SUPPORT_ENTRY_SIZE;
            phase_counts[r] += 1;
        }

        let mut best_phase = 0;
        let mut max_count = 0;
        for (phase, &count) in phase_counts.iter().enumerate() {
            if count > max_count {
                max_count = count;
                best_phase = phase;
            }
        }

        if max_count < 32 {
            return None;
        }

        let table_start = start + best_phase;
        let mut entries = HashMap::with_capacity(hits.len());
        let mut off = table_start;

        while off + SUPPORT_ENTRY_SIZE <= end.min(payload.len()) {
            let pair_hash = read_u32_le(&payload[off..off + 4]);
            if known_hashes.contains(&pair_hash) {
                let points = read_u32_le(&payload[off + 4..off + 8]);
                let extra = read_u32_le(&payload[off + 8..off + 12]);
                entries.insert(
                    pair_hash,
                    SupportEntry {
                        pair_hash,
                        points,
                        extra,
                        offset: off,
                    },
                );
            }
            off += SUPPORT_ENTRY_SIZE;
        }

        Some(Self { entries })
    }

    /// Mutate a pair's support points in-place inside the raw payload.
    pub fn set_points_in_place(
        &mut self,
        payload: &mut [u8],
        pair_hash: u32,
        new_points: u32,
    ) -> bool {
        if let Some(entry) = self.entries.get_mut(&pair_hash) {
            let clamped = new_points.min(MAX_SUPPORT_POINTS);
            entry.points = clamped;
            let target_off = entry.offset + 4;
            if target_off + 4 <= payload.len() {
                write_u32_le(&mut payload[target_off..target_off + 4], clamped);
                return true;
            }
        }
        false
    }

    /// Format support conversation flag identifier string (e.g. "支援会話_A_B_C").
    pub fn conversation_flag_name(char_a: &str, char_b: &str, rank: &str) -> String {
        format!("支援会話_{char_a}_{char_b}_{rank}")
    }

    /// Derive 32-bit hash for support conversation scene (AC-MUT-28, AC-MUT-29).
    pub fn conversation_flag_hash(char_a: &str, char_b: &str, rank: &str) -> u32 {
        let name = Self::conversation_flag_name(char_a, char_b, rank);
        crate::infra::hash::id_hash(&name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_support_points_scan_and_mutate() {
        let mut known = HashSet::new();
        known.insert(0x1111);
        known.insert(0x2222);
        known.insert(0x3333);

        // Create a payload with 40 entries at phase 5
        let start = 100;
        let phase = 5;
        let mut payload = vec![0u8; 1000];

        for i in 0..40 {
            let off = start + phase + i * 12;
            let hash = if i % 3 == 0 {
                0x1111
            } else if i % 3 == 1 {
                0x2222
            } else {
                0x3333
            };
            write_u32_le(&mut payload[off..off + 4], hash);
            write_u32_le(&mut payload[off + 4..off + 8], 1500); // 1500 points
            write_u32_le(&mut payload[off + 8..off + 12], 0x99); // extra
        }

        let mut matrix =
            SupportMatrixAggregate::scan_table(&payload, start, 900, &known).expect("scan success");

        assert!(matrix.entries.contains_key(&0x1111));
        assert_eq!(matrix.entries[&0x1111].points, 1500);
        assert_eq!(matrix.entries[&0x1111].extra, 0x99);

        // Mutate points
        let updated = matrix.set_points_in_place(&mut payload, 0x1111, 3200);
        assert!(updated);
        assert_eq!(matrix.entries[&0x1111].points, 3200);

        let off = matrix.entries[&0x1111].offset;
        assert_eq!(read_u32_le(&payload[off + 4..off + 8]), 3200);
        assert_eq!(read_u32_le(&payload[off + 8..off + 12]), 0x99); // extra preserved!
    }
}
