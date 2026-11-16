//! 24-bit biased pointer arithmetic for FEFW save format.
//!
//! Pointers in the decompressed payload use 24 bits with a 32-byte bias:
//! `target = (raw & 0x00FFFFFF) - 32`
//! The upper 8 bits (`raw >> 24`) are either 0 (leaf/plain node) or struct member counts.

/// Decode a 32-bit word into an absolute payload byte offset.
#[inline]
pub fn decode_ptr(v: u32) -> isize {
    ((v & 0x00FF_FFFF) as isize) - 32
}

/// Safely decode pointer into usize, returning None if negative.
#[inline]
pub fn decode_ptr_usize(v: u32) -> Option<usize> {
    let p = decode_ptr(v);
    if p >= 0 { Some(p as usize) } else { None }
}

/// Encode an absolute payload byte offset back into a biased 24-bit pointer,
/// preserving the provided top 8 bits.
#[inline]
pub fn encode_ptr(target: usize, top_byte: u8) -> u32 {
    let raw_ptr = target.wrapping_add(32) as u32;
    ((top_byte as u32) << 24) | (raw_ptr & 0x00FF_FFFF)
}

/// Extract the upper 8-bit count / flags from a raw 32-bit pointer word.
#[inline]
pub fn ptr_top_byte(v: u32) -> u8 {
    (v >> 24) as u8
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_pointer_roundtrip_and_bias() {
        assert_eq!(decode_ptr(32), 0);
        assert_eq!(decode_ptr_usize(32), Some(0));
        assert_eq!(decode_ptr_usize(0), None);
        assert_eq!(decode_ptr_usize(encode_ptr(0x1200, 5)), Some(0x1200));
        assert_eq!(ptr_top_byte(encode_ptr(0x1200, 5)), 5);
        assert_eq!(encode_ptr(usize::MAX, 0), 31);
    }
}
