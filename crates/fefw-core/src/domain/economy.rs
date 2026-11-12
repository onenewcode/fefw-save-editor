//! Player economy (Gold, Renown, Karma Shards) and Game Settings domain aggregates.

use crate::infra::endian::{read_u32_le, write_u32_le};

use crate::error::{Result, SaveError};

/// Game playthrough mode and difficulty settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GameSettings {
    pub playthrough: u8, // 周回数
    pub difficulty: u8,  // 0=Normal, 1=Hard, 2=Maddening
    pub mode: u8,        // 0=Casual, 1=Classic
}

impl GameSettings {
    pub const DIFFICULTY_NAMES: [&'static str; 3] = ["Normal", "Hard", "Maddening"];
    pub const MODE_NAMES: [&'static str; 2] = ["Casual", "Classic"];

    pub fn difficulty_name(&self) -> &'static str {
        match self.difficulty {
            0 => "Normal",
            1 => "Hard",
            2 => "Maddening",
            _ => "Unknown",
        }
    }

    pub fn mode_name(&self) -> &'static str {
        match self.mode {
            0 => "Casual",
            1 => "Classic",
            _ => "Unknown",
        }
    }

    /// Read settings from Header payload slice.
    pub fn parse_from_header(header_slice: &[u8]) -> Option<Self> {
        if header_slice.len() <= 16 || header_slice.get(12) != Some(&15) {
            return None;
        }
        Some(Self {
            playthrough: header_slice[13],
            difficulty: header_slice[14],
            mode: header_slice[15],
        })
    }

    /// Write settings in-place to Header slice.
    pub fn write_to_header(&self, header_slice: &mut [u8]) {
        if header_slice.len() > 16 && header_slice[12] == 15 {
            header_slice[13] = self.playthrough;
            header_slice[14] = self.difficulty;
            header_slice[15] = self.mode;
        }
    }
}

/// Economy and player currencies stored inside `GameUserData`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct EconomyAggregate {
    pub gold: u32,
    pub renown: u32,
    pub karma_shards: u32,
    pub user_data_start: usize,
}

impl EconomyAggregate {
    pub fn parse(payload: &[u8], user_data_start: usize) -> Result<Self> {
        if user_data_start + 19 > payload.len() {
            return Err(SaveError::PayloadTooShort(
                payload.len(),
                user_data_start + 19,
            ));
        }

        let gold = read_u32_le(&payload[user_data_start + 6..user_data_start + 10]);
        let renown = read_u32_le(&payload[user_data_start + 10..user_data_start + 14]);
        let karma_shards = read_u32_le(&payload[user_data_start + 15..user_data_start + 19]);

        Ok(Self {
            gold,
            renown,
            karma_shards,
            user_data_start,
        })
    }

    /// Mutate gold in-place in the payload buffer.
    pub fn write_gold_in_place(&mut self, payload: &mut [u8], new_gold: u32) {
        self.gold = new_gold;
        if self.user_data_start + 10 <= payload.len() {
            write_u32_le(
                &mut payload[self.user_data_start + 6..self.user_data_start + 10],
                new_gold,
            );
        }
    }

    /// Mutate renown and karma shards in-place.
    pub fn write_currencies_in_place(&mut self, payload: &mut [u8], renown: u32, karma: u32) {
        self.renown = renown;
        self.karma_shards = karma;
        if self.user_data_start + 19 <= payload.len() {
            write_u32_le(
                &mut payload[self.user_data_start + 10..self.user_data_start + 14],
                renown,
            );
            write_u32_le(
                &mut payload[self.user_data_start + 15..self.user_data_start + 19],
                karma,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_game_settings_header_io() {
        let mut header = vec![0u8; 32];
        header[12] = 15;
        let settings = GameSettings {
            playthrough: 2,
            difficulty: 1, // Hard
            mode: 1,       // Classic
        };
        settings.write_to_header(&mut header);

        let parsed = GameSettings::parse_from_header(&header).expect("parse");
        assert_eq!(parsed, settings);

        let mut payload = vec![0u8; 64];
        let mut eco = EconomyAggregate::parse(&payload, 10).expect("parse");
        eco.write_gold_in_place(&mut payload, 999_999);
        eco.write_currencies_in_place(&mut payload, 50_000, 1_000);

        let re_parsed = EconomyAggregate::parse(&payload, 10).expect("re-parse");
        assert_eq!(re_parsed.gold, 999_999);
        assert_eq!(re_parsed.renown, 50_000);
        assert_eq!(re_parsed.karma_shards, 1_000);
    }
}
