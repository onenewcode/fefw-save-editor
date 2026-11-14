//! FNV Hashing implementations (FNV-1 32, FNV-1a 32, FNV-1 64).
//!
//! FEFW save formats use both variants:
//! - Container header checksum uses FNV-1a 32 (xor-then-multiply)
//! - Decompressed payload checksum and block table name hashes use FNV-1 32 (multiply-then-xor)
//! - Unit Person ID (PID) hashing uses low 32 bits of FNV-1 64

pub const FNV1_32_BASIS: u32 = 0x811C_9DC5;
pub const FNV1_32_PRIME: u32 = 0x0100_0193;

pub const FNV1_64_BASIS: u64 = 0xCBF2_9CE4_8422_2325;
pub const FNV1_64_PRIME: u64 = 0x0000_0100_0000_01B3;

/// FNV-1a 32-bit (xor-then-multiply).
/// Used by container header verification at offset 0x08.
#[inline]
pub const fn fnv1a_32(data: &[u8]) -> u32 {
    fnv1a_32_with_basis(data, FNV1_32_BASIS)
}

/// FNV-1a 32-bit with custom basis.
#[inline]
pub const fn fnv1a_32_with_basis(data: &[u8], basis: u32) -> u32 {
    let mut h = basis;
    let mut i = 0;
    while i < data.len() {
        h = (h ^ (data[i] as u32)).wrapping_mul(FNV1_32_PRIME);
        i += 1;
    }
    h
}

/// FNV-1 32-bit (multiply-then-xor).
/// Used by payload checksum at 0x10C and Block Table name hashing.
#[inline]
pub const fn fnv1_32(data: &[u8]) -> u32 {
    fnv1_32_with_basis(data, FNV1_32_BASIS)
}

/// FNV-1 32-bit with custom basis.
#[inline]
pub const fn fnv1_32_with_basis(data: &[u8], basis: u32) -> u32 {
    let mut h = basis;
    let mut i = 0;
    while i < data.len() {
        h = h.wrapping_mul(FNV1_32_PRIME) ^ (data[i] as u32);
        i += 1;
    }
    h
}

/// FNV-1 64-bit (multiply-then-xor).
/// Used for unit identifier hashing.
#[inline]
pub const fn fnv1_64(data: &[u8]) -> u64 {
    fnv1_64_with_basis(data, FNV1_64_BASIS)
}

/// FNV-1 64-bit with custom basis.
#[inline]
pub const fn fnv1_64_with_basis(data: &[u8], basis: u64) -> u64 {
    let mut h = basis;
    let mut i = 0;
    while i < data.len() {
        h = h.wrapping_mul(FNV1_64_PRIME) ^ (data[i] as u64);
        i += 1;
    }
    h
}

/// Unit Identifier Hash: low 32 bits of FNV-1 64 over UTF-8 Person ID string.
/// Example: "PID_イシュマール" -> 0x99408C08
#[inline]
pub fn id_hash(key: &str) -> u32 {
    (fnv1_64(key.as_bytes()) & 0xFFFF_FFFF) as u32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_fnv_hashes() {
        assert_eq!(fnv1_32(b"Header"), 0x624F70B2);
        assert_eq!(fnv1a_32(b"Header"), 0x114F9980);
        assert_eq!(id_hash("PID_イシュマール"), 0x99408C08);
        assert_eq!(fnv1_32(b""), FNV1_32_BASIS);
    }
}
