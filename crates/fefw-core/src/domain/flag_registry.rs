//! Dynamic Flags and FlagMap domain aggregate.
//!
//! FEFW saves hold lists of flags inside GameUserData:
//! - Container: tag 0x00, n: u16 count, followed by entries:
//!   - Narrow flag (5 bytes): u32 hash + u8 value (kind != 0xFF)
//!   - Wide flag (9 bytes): u32 hash + 0xFF + i32 value (LE)

use crate::infra::endian::{
    read_i32_le, read_u16_le, read_u32_le, write_i32_le, write_u16_le, write_u32_le,
};

use crate::error::{Result, SaveError};

/// A single flag entry in the save's dynamic flag maps.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FlagEntry {
    pub map_index: usize,
    pub hash: u32,
    pub is_wide: bool,
    pub value: i32,
    pub val_offset: usize,
}

/// A contiguous map of flags inside GameUserData.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FlagMap {
    pub map_index: usize,
    pub start: usize,
    pub flags: Vec<FlagEntry>,
}

impl FlagMap {
    /// Serialize this flag map into its tag + count + entries body.
    ///
    /// # Errors
    ///
    /// Returns [`SaveError::Corrupted`] when the map contains more than
    /// `u16::MAX` entries.
    pub fn serialize_body(&self) -> Result<Vec<u8>> {
        let count = u16::try_from(self.flags.len()).map_err(|_| {
            SaveError::Corrupted(format!(
                "Flag map has {} entries, exceeding u16::MAX",
                self.flags.len()
            ))
        })?;
        let body_len = 3 + self
            .flags
            .iter()
            .map(|fl| if fl.is_wide { 9 } else { 5 })
            .sum::<usize>();
        let mut out = Vec::with_capacity(body_len);
        // Tag 0 + u16 count
        out.push(0);
        let mut count_bytes = [0u8; 2];
        write_u16_le(&mut count_bytes, count);
        out.extend_from_slice(&count_bytes);

        for fl in &self.flags {
            let mut h_bytes = [0u8; 4];
            write_u32_le(&mut h_bytes, fl.hash);
            out.extend_from_slice(&h_bytes);

            if fl.is_wide {
                out.push(0xFF);
                let mut val_bytes = [0u8; 4];
                write_i32_le(&mut val_bytes, fl.value);
                out.extend_from_slice(&val_bytes);
            } else {
                out.push((fl.value & 0xFF) as u8);
            }
        }

        Ok(out)
    }

    /// Add a flag entry to this map.
    pub fn add_flag(&mut self, hash: u32, value: i32) {
        let is_wide = !(0..=254).contains(&value);
        self.flags.push(FlagEntry {
            map_index: self.map_index,
            hash,
            is_wide,
            value,
            val_offset: 0,
        });
    }

    /// Remove a flag entry by hash.
    pub fn remove_flag(&mut self, hash: u32) -> bool {
        if let Some(pos) = self.flags.iter().position(|f| f.hash == hash) {
            self.flags.remove(pos);
            true
        } else {
            false
        }
    }
}

/// Domain aggregate managing all dynamic flag collections.
#[derive(Debug, Clone, Default)]
pub struct FlagRegistryAggregate {
    pub maps: Vec<FlagMap>,
}

impl FlagRegistryAggregate {
    /// Scan all flag maps inside GameUserData block.
    pub fn scan(payload: &[u8], blk_start: usize, blk_end: usize) -> Self {
        let mut maps = Vec::new();
        let mut i = blk_start;

        while i + 7 <= blk_end.min(payload.len()) {
            if payload[i + 4] != 0 {
                i += 1;
                continue;
            }

            let end_raw = read_u32_le(&payload[i..i + 4]);
            let end = match crate::infra::pointer::decode_ptr_usize(end_raw) {
                Some(e) if e > i && e <= blk_end.min(payload.len()) => e,
                _ => {
                    i += 1;
                    continue;
                }
            };

            let n = read_u16_le(&payload[i + 5..i + 7]) as usize;
            if n == 0 {
                i += 1;
                continue;
            }

            let mut at = i + 7;
            let mut flags = Vec::with_capacity(n);
            let mut ok = true;

            for _ in 0..n {
                if at + 5 > end {
                    ok = false;
                    break;
                }

                let h = read_u32_le(&payload[at..at + 4]);
                let kind = payload[at + 4];

                if kind == 0xFF {
                    if at + 9 > end {
                        ok = false;
                        break;
                    }
                    let val = read_i32_le(&payload[at + 5..at + 9]);
                    flags.push(FlagEntry {
                        map_index: maps.len(),
                        hash: h,
                        is_wide: true,
                        value: val,
                        val_offset: at + 5,
                    });
                    at += 9;
                } else {
                    flags.push(FlagEntry {
                        map_index: maps.len(),
                        hash: h,
                        is_wide: false,
                        value: kind as i32,
                        val_offset: at + 4,
                    });
                    at += 5;
                }
            }

            if ok && end.saturating_sub(at) <= 4 {
                maps.push(FlagMap {
                    map_index: maps.len(),
                    start: i,
                    flags,
                });
                i = at;
            } else {
                i += 1;
            }
        }

        Self { maps }
    }

    /// Set an existing flag's value in-place if width matches.
    pub fn set_value_in_place(
        &mut self,
        payload: &mut [u8],
        hash: u32,
        new_val: i32,
    ) -> Result<bool> {
        for map in &mut self.maps {
            for fl in &mut map.flags {
                if fl.hash == hash {
                    let needs_wide = !(0..=254).contains(&new_val);
                    if fl.is_wide == needs_wide {
                        fl.value = new_val;
                        if fl.val_offset + 4 <= payload.len() {
                            if fl.is_wide {
                                write_i32_le(
                                    &mut payload[fl.val_offset..fl.val_offset + 4],
                                    new_val,
                                );
                            } else {
                                payload[fl.val_offset] = new_val as u8;
                            }
                            return Ok(true);
                        }
                    }
                    return Ok(false);
                }
            }
        }
        Ok(false)
    }

    pub fn find(&self, hash: u32) -> Option<(usize, usize)> {
        self.maps.iter().enumerate().find_map(|(map_index, map)| {
            map.flags
                .iter()
                .position(|flag| flag.hash == hash)
                .map(|flag_index| (map_index, flag_index))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_flag_map_serialization() {
        let map = FlagMap {
            map_index: 0,
            start: 0,
            flags: vec![
                FlagEntry {
                    map_index: 0,
                    hash: 0xAAAA,
                    is_wide: false,
                    value: 1,
                    val_offset: 4,
                },
                FlagEntry {
                    map_index: 0,
                    hash: 0xBBBB,
                    is_wide: true,
                    value: 100_000,
                    val_offset: 10,
                },
            ],
        };

        let body = map.serialize_body().expect("serialize flag map");
        assert_eq!(body[0], 0); // tag
        assert_eq!(read_u16_le(&body[1..3]), 2); // 2 flags

        // Flag 1 (narrow: 5B)
        assert_eq!(read_u32_le(&body[3..7]), 0xAAAA);
        assert_eq!(body[7], 1);

        // Flag 2 (wide: 9B)
        assert_eq!(read_u32_le(&body[8..12]), 0xBBBB);
        assert_eq!(body[12], 0xFF);
        assert_eq!(read_i32_le(&body[13..17]), 100_000);
    }
}
