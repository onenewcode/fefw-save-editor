//! Zero-dependency endian utility for reading and writing Little-Endian primitives
//! using the Rust standard library (`from_le_bytes` / `to_le_bytes`).
//!
//! Replaces legacy external crates (such as `byteorder`) with zero-overhead,
//! fully-inlined standard library calls.
//!
//! # Panics
//!
//! Every read/write helper panics when the supplied slice is shorter than the
//! primitive width. Callers must validate bounds before using them on untrusted data.

/// Read a little-endian `u16`.
///
/// # Panics
///
/// Panics if `slice.len() < 2`.
#[inline]
pub fn read_u16_le(slice: &[u8]) -> u16 {
    u16::from_le_bytes(slice[..2].try_into().expect("slice too short for u16"))
}

/// Write a little-endian `u16`.
///
/// # Panics
///
/// Panics if `slice.len() < 2`.
#[inline]
pub fn write_u16_le(slice: &mut [u8], val: u16) {
    slice[..2].copy_from_slice(&val.to_le_bytes());
}

/// Read a little-endian `i16`.
///
/// # Panics
///
/// Panics if `slice.len() < 2`.
#[inline]
pub fn read_i16_le(slice: &[u8]) -> i16 {
    i16::from_le_bytes(slice[..2].try_into().expect("slice too short for i16"))
}

/// Write a little-endian `i16`.
///
/// # Panics
///
/// Panics if `slice.len() < 2`.
#[inline]
pub fn write_i16_le(slice: &mut [u8], val: i16) {
    slice[..2].copy_from_slice(&val.to_le_bytes());
}

/// Read a little-endian `u32`.
///
/// # Panics
///
/// Panics if `slice.len() < 4`.
#[inline]
pub fn read_u32_le(slice: &[u8]) -> u32 {
    u32::from_le_bytes(slice[..4].try_into().expect("slice too short for u32"))
}

/// Write a little-endian `u32`.
///
/// # Panics
///
/// Panics if `slice.len() < 4`.
#[inline]
pub fn write_u32_le(slice: &mut [u8], val: u32) {
    slice[..4].copy_from_slice(&val.to_le_bytes());
}

/// Read a little-endian `i32`.
///
/// # Panics
///
/// Panics if `slice.len() < 4`.
#[inline]
pub fn read_i32_le(slice: &[u8]) -> i32 {
    i32::from_le_bytes(slice[..4].try_into().expect("slice too short for i32"))
}

/// Write a little-endian `i32`.
///
/// # Panics
///
/// Panics if `slice.len() < 4`.
#[inline]
pub fn write_i32_le(slice: &mut [u8], val: i32) {
    slice[..4].copy_from_slice(&val.to_le_bytes());
}

/// Read a little-endian `u64`.
///
/// # Panics
///
/// Panics if `slice.len() < 8`.
#[inline]
pub fn read_u64_le(slice: &[u8]) -> u64 {
    u64::from_le_bytes(slice[..8].try_into().expect("slice too short for u64"))
}

/// Write a little-endian `u64`.
///
/// # Panics
///
/// Panics if `slice.len() < 8`.
#[inline]
pub fn write_u64_le(slice: &mut [u8], val: u64) {
    slice[..8].copy_from_slice(&val.to_le_bytes());
}
