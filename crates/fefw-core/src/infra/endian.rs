//! Zero-dependency endian utility for reading and writing Little-Endian primitives
//! using the Rust standard library (`from_le_bytes` / `to_le_bytes`).
//!
//! Replaces legacy external crates (such as `byteorder`) with zero-overhead,
//! fully-inlined standard library calls.

#[inline(always)]
pub fn read_u16_le(slice: &[u8]) -> u16 {
    u16::from_le_bytes(slice[..2].try_into().expect("slice too short for u16"))
}

#[inline(always)]
pub fn write_u16_le(slice: &mut [u8], val: u16) {
    slice[..2].copy_from_slice(&val.to_le_bytes());
}

#[inline(always)]
pub fn read_i16_le(slice: &[u8]) -> i16 {
    i16::from_le_bytes(slice[..2].try_into().expect("slice too short for i16"))
}

#[inline(always)]
pub fn write_i16_le(slice: &mut [u8], val: i16) {
    slice[..2].copy_from_slice(&val.to_le_bytes());
}

#[inline(always)]
pub fn read_u32_le(slice: &[u8]) -> u32 {
    u32::from_le_bytes(slice[..4].try_into().expect("slice too short for u32"))
}

#[inline(always)]
pub fn write_u32_le(slice: &mut [u8], val: u32) {
    slice[..4].copy_from_slice(&val.to_le_bytes());
}

#[inline(always)]
pub fn read_i32_le(slice: &[u8]) -> i32 {
    i32::from_le_bytes(slice[..4].try_into().expect("slice too short for i32"))
}

#[inline(always)]
pub fn write_i32_le(slice: &mut [u8], val: i32) {
    slice[..4].copy_from_slice(&val.to_le_bytes());
}

#[inline(always)]
pub fn read_u64_le(slice: &[u8]) -> u64 {
    u64::from_le_bytes(slice[..8].try_into().expect("slice too short for u64"))
}

#[inline(always)]
pub fn write_u64_le(slice: &mut [u8], val: u64) {
    slice[..8].copy_from_slice(&val.to_le_bytes());
}
