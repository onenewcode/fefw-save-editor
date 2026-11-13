//! Domain entities for RidePool (Mounts) and LegionPool (Battalions).

use crate::error::{Result, SaveError};
use crate::infra::endian::{read_u64_le, write_u16_le, write_u32_le, write_u64_le};

pub const RIDE_CAPACITY: usize = 200;
pub const LEGION_CAPACITY: usize = 300;
const RIDE_CAPACITY_U16: u16 = 200;
const LEGION_CAPACITY_U16: u16 = 300;

/// A battalion (Legion) entry (17 bytes, tag 0x01).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Legion {
    pub row: u8,
    pub owner: u8,
    pub id: u64,
}

impl Legion {
    pub fn serialize(&self) -> [u8; 17] {
        let mut b = [0u8; 17];
        b[0] = 1;
        b[1] = self.row;
        b[2] = self.owner;
        write_u64_le(&mut b[9..17], self.id);
        b
    }

    pub fn parse(p: &[u8]) -> Option<Self> {
        if p.len() < 17 || p[0] != 1 {
            return None;
        }
        Some(Self {
            row: p[1],
            owner: p[2],
            id: read_u64_le(&p[9..17]),
        })
    }
}

/// A mount (Ride) entry (tag 0x06).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ride {
    pub id: u64,
    pub owner: u8,
    pub serial: u8,
    pub flag: u8,
    pub date: u32,
    pub name: String,
    pub allies: Vec<u8>,
    pub last: u16,
}

impl Ride {
    /// Serialize this ride into its wire representation.
    ///
    /// # Errors
    ///
    /// Returns [`SaveError::Corrupted`] when the name or ally list exceeds its
    /// wire-format length field.
    pub fn serialize(&self) -> Result<Vec<u8>> {
        let mut b = Vec::with_capacity(32 + self.name.len() + self.allies.len());
        self.write_to(&mut b)?;
        Ok(b)
    }

    /// Append this ride to `b`.
    ///
    /// # Errors
    ///
    /// Returns [`SaveError::Corrupted`] when the name or ally list exceeds its
    /// wire-format length field.
    pub fn write_to(&self, b: &mut Vec<u8>) -> Result<()> {
        b.push(6); // tag 6
        let mut id_bytes = [0u8; 8];
        write_u64_le(&mut id_bytes, self.id);
        b.extend_from_slice(&id_bytes);

        b.extend_from_slice(&[self.owner, self.serial, 0, 0, self.flag]);

        let mut date_bytes = [0u8; 4];
        write_u32_le(&mut date_bytes, self.date);
        b.extend_from_slice(&date_bytes);

        let name_bytes = self.name.as_bytes();
        if name_bytes.is_empty() {
            b.extend_from_slice(&[0, 0]);
        } else {
            let mut len_bytes = [0u8; 2];
            let name_len = u16::try_from(name_bytes.len() + 2)
                .map_err(|_| SaveError::Corrupted("Ride name exceeds u16 length".to_string()))?;
            write_u16_le(&mut len_bytes, name_len);
            b.extend_from_slice(&len_bytes);
            b.push(7); // tag 7
            b.extend_from_slice(name_bytes);
            b.push(0); // null terminator
        }

        if !self.allies.len().is_multiple_of(3) {
            return Err(SaveError::Corrupted(
                "Ride ally list length must be a multiple of 3".to_string(),
            ));
        }
        let ally_count = u8::try_from(self.allies.len() / 3)
            .map_err(|_| SaveError::Corrupted("Ride ally list exceeds u8 count".to_string()))?;
        b.push(ally_count);
        b.extend_from_slice(&self.allies);

        let mut last_bytes = [0u8; 2];
        write_u16_le(&mut last_bytes, self.last);
        b.extend_from_slice(&last_bytes);
        Ok(())
    }
}

/// Domain aggregate for RidePool (200 Mounts capacity, AC-MUT-25).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RidePool {
    pub rides: Vec<Ride>,
}

impl RidePool {
    pub fn new(rides: Vec<Ride>) -> Self {
        Self { rides }
    }

    /// Serialize the ride pool with fixed-capacity padding.
    ///
    /// # Errors
    ///
    /// Returns [`SaveError::Corrupted`] if any ride cannot be represented in
    /// the wire format.
    pub fn serialize_body(&self) -> Result<Vec<u8>> {
        if self.rides.len() > RIDE_CAPACITY {
            return Err(SaveError::Corrupted(format!(
                "RidePool has {} entries, capacity is {}",
                self.rides.len(),
                RIDE_CAPACITY
            )));
        }
        let mut out = Vec::with_capacity(3 + RIDE_CAPACITY * 32);
        out.push(0); // tag 0
        let mut count_bytes = [0u8; 2];
        write_u16_le(&mut count_bytes, RIDE_CAPACITY_U16);
        out.extend_from_slice(&count_bytes);

        for ride in &self.rides {
            ride.write_to(&mut out)?;
        }

        // Pad unused slots with single-byte zeros (empty slot marker)
        if self.rides.len() < RIDE_CAPACITY {
            out.resize(out.len() + (RIDE_CAPACITY - self.rides.len()), 0);
        }
        Ok(out)
    }
}

/// Domain aggregate for LegionPool (300 Battalions capacity, AC-MUT-26).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct LegionPool {
    pub legions: Vec<Legion>,
}

impl LegionPool {
    pub fn new(legions: Vec<Legion>) -> Self {
        Self { legions }
    }

    /// Serialize the legion pool with fixed-capacity padding.
    ///
    /// # Errors
    ///
    /// Returns [`SaveError::Corrupted`] when the pool exceeds its fixed capacity.
    pub fn serialize_body(&self) -> Result<Vec<u8>> {
        if self.legions.len() > LEGION_CAPACITY {
            return Err(SaveError::Corrupted(format!(
                "LegionPool has {} entries, capacity is {}",
                self.legions.len(),
                LEGION_CAPACITY
            )));
        }
        let mut out = Vec::with_capacity(3 + LEGION_CAPACITY * 17);
        out.push(0); // tag 0
        let mut count_bytes = [0u8; 2];
        write_u16_le(&mut count_bytes, LEGION_CAPACITY_U16);
        out.extend_from_slice(&count_bytes);

        for legion in &self.legions {
            out.extend_from_slice(&legion.serialize());
        }

        // Pad unused slots with single-byte zeros (empty slot marker)
        if self.legions.len() < LEGION_CAPACITY {
            out.resize(out.len() + (LEGION_CAPACITY - self.legions.len()), 0);
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_legion_roundtrip() {
        let leg = Legion {
            row: 5,
            owner: 12,
            id: 0x1234_5678_9ABC_DEF0,
        };
        let bytes = leg.serialize();
        assert_eq!(bytes.len(), 17);
        assert_eq!(bytes[0], 1);
        assert_eq!(bytes[1], 5);
        assert_eq!(bytes[2], 12);
        let parsed = Legion::parse(&bytes).expect("parse legion");
        assert_eq!(parsed, leg);

        let pool = LegionPool::new(vec![leg]);
        let pool_bytes = pool.serialize_body().expect("serialize legion pool");
        assert_eq!(pool_bytes[0], 0);
        assert_eq!(crate::infra::endian::read_u16_le(&pool_bytes[1..3]), 300);
        assert_eq!(&pool_bytes[3..20], &bytes[..]);
        assert_eq!(pool_bytes.len(), 3 + 17 + 299);
        assert_eq!(pool_bytes[20], 0);

        let ride = Ride {
            id: 0x9999,
            owner: 1,
            serial: 2,
            flag: 0,
            date: 20261112,
            name: "SilverMount".to_string(),
            allies: vec![],
            last: 0,
        };
        let ride_pool = RidePool::new(vec![ride.clone()]);
        let ride_bytes = ride_pool.serialize_body().expect("serialize ride pool");
        assert_eq!(ride_bytes[0], 0);
        assert_eq!(crate::infra::endian::read_u16_le(&ride_bytes[1..3]), 200);
        assert_eq!(
            ride_bytes.len(),
            3 + ride.serialize().expect("serialize ride").len() + 199
        );
    }
}
