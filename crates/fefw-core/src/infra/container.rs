//! Save container parsing, header verification, zstd compression/decompression, and atomic persistence.
//!
//! FEFW Save Container binary layout:
//! - 0x000: u32 Magic (0xCDEFBCDD)
//! - 0x004: u32 FNV Window Length (typically 0xE0)
//! - 0x008: u32 FNV-1a32 over raw[0x1F .. 0x1F + window]
//! - 0x100: u32 len(file) - 0x104
//! - 0x104: u32 Magic (0xCDEFBCDD)
//! - 0x108: u32 Zstd Frame Length
//! - 0x10C: u32 FNV-1 32 over decompressed payload
//! - 0x110: u32 Format Version / Flag (3)
//! - 0x124: Zstandard frame to EOF (0x28, 0xB5, 0x2F, 0xFD)

use std::fs;
use std::path::{Path, PathBuf};

use tracing::{debug, info, trace};

use super::endian::{read_u32_le, write_u32_le};

use super::hash::{fnv1_32, fnv1a_32};
use crate::error::{Result, SaveError};

pub const MAGIC: u32 = 0xCDEF_BCDD;
pub const HDR_FNV_START: usize = 0x1F;
pub const HDR_FNV_LEN: usize = 0xE0;
pub const MIN_CONTAINER_SIZE: usize = 0x124;
pub const ZSTD_MAGIC: [u8; 4] = [0x28, 0xB5, 0x2F, 0xFD];
const HDR_FNV_END_MAX: usize = 0x100;

/// In-memory representation of a save container.
#[derive(Clone)]
pub struct SaveContainer {
    /// Full original binary file bytes.
    pub raw: Vec<u8>,
    /// Byte offset where the zstd frame begins (usually 0x124).
    pub zstd_offset: usize,
    /// Decompressed payload byte buffer.
    pub payload: Vec<u8>,
    /// File path if loaded from disk.
    pub path: Option<PathBuf>,
}

impl std::fmt::Debug for SaveContainer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SaveContainer")
            .field("raw_len", &self.raw.len())
            .field("zstd_offset", &self.zstd_offset)
            .field("payload_len", &self.payload.len())
            .field("path", &self.path)
            .finish()
    }
}

impl SaveContainer {
    /// Parse and decompress a save container from memory.
    pub fn from_bytes(raw: Vec<u8>, path: Option<PathBuf>) -> Result<Self> {
        if raw.len() < MIN_CONTAINER_SIZE {
            return Err(SaveError::PayloadTooShort(raw.len(), MIN_CONTAINER_SIZE));
        }

        let magic = read_u32_le(&raw[0..4]);
        if magic != MAGIC {
            return Err(SaveError::InvalidMagic {
                expected: MAGIC,
                found: magic,
            });
        }

        let zstd_offset = match find_zstd_magic(&raw[MIN_CONTAINER_SIZE..]) {
            Some(offset) => MIN_CONTAINER_SIZE + offset,
            None => {
                return Err(SaveError::DecompressionError(
                    "No Zstandard magic frame header (0x28B52FFD) found".to_string(),
                ));
            }
        };

        // Decompress payload
        let payload = zstd::decode_all(&raw[zstd_offset..])
            .map_err(|e| SaveError::DecompressionError(e.to_string()))?;

        debug!(
            zstd_offset,
            payload_len = payload.len(),
            "successfully decompressed save container payload"
        );

        let container = Self {
            raw,
            zstd_offset,
            payload,
            path,
        };

        Ok(container)
    }

    /// Load and parse a save slot from a filesystem path.
    pub fn from_file(path: impl AsRef<Path>) -> Result<Self> {
        let path_buf = path.as_ref().to_path_buf();
        let bytes = fs::read(&path_buf)?;
        Self::from_bytes(bytes, Some(path_buf))
    }

    /// Checks if the container header FNV-1a32 checksum matches.
    pub fn header_ok(&self) -> bool {
        if self.raw.len() < HDR_FNV_START + 4 {
            return false;
        }
        let Some(end) = header_hash_end(&self.raw) else {
            return false;
        };

        let expected = read_u32_le(&self.raw[8..12]);
        let computed = fnv1a_32(&self.raw[HDR_FNV_START..end]);
        expected == computed
    }

    /// Checks if the decompressed payload FNV-1 32 checksum matches.
    pub fn payload_ok(&self) -> bool {
        if self.raw.len() < 0x110 {
            return false;
        }
        let expected = read_u32_le(&self.raw[0x10C..0x110]);
        let computed = fnv1_32(&self.payload);
        expected == computed
    }

    /// Full checksum verification report.
    pub fn verify(&self) -> Vec<String> {
        let mut issues = Vec::new();
        if !self.header_ok() {
            issues.push("Header FNV-1a32 checksum mismatch".to_string());
        }
        if !self.payload_ok() {
            issues.push("Payload FNV-1 32 checksum mismatch".to_string());
        }
        issues
    }

    /// Recomputes checksums for all nested sub-saves inside the decompressed payload.
    pub fn fix_embedded_hashes(&mut self) {
        fix_embedded_hashes(&mut self.payload);
    }

    /// Serializes and re-compresses the save container to raw binary bytes.
    ///
    /// Automatically performs:
    /// 1. `fix_embedded_hashes` across any nested sub-saves.
    /// 2. Zstandard compression with specified compression level (default 19).
    /// 3. Updates header & container length fields.
    /// 4. Recomputes payload FNV-1 32 checksum.
    /// 5. Recomputes header FNV-1a32 window checksum.
    pub fn to_bytes(&self, level: i32) -> Result<Vec<u8>> {
        if self.raw.len() < self.zstd_offset {
            return Err(SaveError::PayloadTooShort(self.raw.len(), self.zstd_offset));
        }

        let mut repaired_payload = None;
        if has_embedded_subsave(&self.payload) {
            let mut copy = self.payload.clone();
            fix_embedded_hashes(&mut copy);
            repaired_payload = Some(copy);
        }
        let payload = repaired_payload.as_deref().unwrap_or(&self.payload);

        // 1. Compress payload with zstd
        let compressed_frame = zstd::encode_all(payload, level)
            .map_err(|e| SaveError::CompressionError(e.to_string()))?;

        // 2. Assemble container output buffer
        let mut out = Vec::with_capacity(self.zstd_offset + compressed_frame.len());
        out.extend_from_slice(&self.raw[..self.zstd_offset]);
        out.extend_from_slice(&compressed_frame);

        // Ensure container has at least header area
        if out.len() < 0x124 {
            out.resize(0x124, 0);
        }

        // 3. Sync cached difficulty and mode into container header (load-screen summary at 38..40)
        // Python fefw_save.py:259: if st and out[36] == 15: out[38] = st[1]; out[39] = st[2]
        if out.len() > 39
            && out[36] == 15
            && let Some((diff, mode)) = extract_loadscreen_settings_summary(payload)
        {
            out[38] = diff;
            out[39] = mode;
        }

        // 4. Update container length and magic fields
        let total_minus_104 = u32::try_from(out.len() - 0x104).map_err(|_| {
            SaveError::Corrupted("serialized container length exceeds u32".to_string())
        })?;
        write_u32_le(&mut out[0x100..0x104], total_minus_104);
        write_u32_le(&mut out[0x104..0x108], MAGIC);

        let frame_len = u32::try_from(out.len() - self.zstd_offset)
            .map_err(|_| SaveError::Corrupted("compressed frame length exceeds u32".to_string()))?;
        write_u32_le(&mut out[0x108..0x10C], frame_len);

        // 5. Recalculate decompressed payload FNV-1 32
        let payload_hash = fnv1_32(payload);
        write_u32_le(&mut out[0x10C..0x110], payload_hash);
        write_u32_le(&mut out[0x110..0x114], 3);

        // 6. Recalculate header FNV-1a32 window. A malformed window (e.g. 0xffffffff)
        //    must abort serialization instead of silently skipping the header update,
        //    otherwise `save_atomic` would overwrite the target with a container whose
        //    header checksum can never validate.
        let end = header_hash_end(&out)
            .ok_or_else(|| SaveError::Corrupted("invalid header checksum window".to_string()))?;
        let header_hash = fnv1a_32(&out[HDR_FNV_START..end]);
        write_u32_le(&mut out[8..12], header_hash);

        debug!(
            raw_len = payload.len(),
            compressed_len = compressed_frame.len(),
            payload_hash = format_args!("{payload_hash:#010x}"),
            "serialized and compressed save container"
        );

        Ok(out)
    }

    /// Save to disk using an atomic swap strategy:
    /// 1. Preserves untouched original as `<path>.bak` if `.bak` does not exist.
    /// 2. Writes new content to a unique sibling `<path>.<pid>.<sequence>.tmp`.
    /// 3. Flushes and atomically renames the temporary file to `<path>`.
    pub fn save_atomic(&self, path: impl AsRef<Path>, level: i32) -> Result<()> {
        let target_path = path.as_ref();
        info!(target = %target_path.display(), level, "initiating atomic save to disk");

        let bytes = self.to_bytes(level)?;

        // 1. Create virgin backup if not present
        let backup = crate::infra::snapshot::backup_once(target_path)?;
        if backup.created {
            info!(backup = %backup.path.display(), "preserved virgin .bak backup");
        }

        // 2. Atomically write and rename the new container
        crate::infra::snapshot::atomic_write(target_path, &bytes)?;

        info!(target = %target_path.display(), bytes = bytes.len(), "atomic save completed successfully");
        Ok(())
    }
}

/// Extracts cached campaign difficulty and mode from payload header if available.
pub fn extract_loadscreen_settings_summary(payload: &[u8]) -> Option<(u8, u8)> {
    if payload.len() > 15 && payload.get(12) == Some(&15) {
        Some((payload[14], payload[15]))
    } else if payload.len() > 11 && payload.get(8) == Some(&15) {
        Some((payload[10], payload[11]))
    } else {
        None
    }
}

/// Locate Zstd magic frame header (0x28, 0xB5, 0x2F, 0xFD).
pub fn find_zstd_magic(data: &[u8]) -> Option<usize> {
    data.windows(4).position(|window| window == ZSTD_MAGIC)
}

fn header_hash_end(raw: &[u8]) -> Option<usize> {
    if raw.len() < 12 {
        return None;
    }
    let window_raw = read_u32_le(&raw[4..8]) as usize;
    let window = if window_raw == 0 {
        HDR_FNV_LEN
    } else {
        window_raw
    };
    let end = HDR_FNV_START.checked_add(window)?;
    (end <= HDR_FNV_END_MAX && end <= raw.len()).then_some(end)
}

/// Returns true when the payload contains an embedded sub-save magic.
fn has_embedded_subsave(payload: &[u8]) -> bool {
    payload
        .windows(4)
        .any(|window| window == MAGIC.to_le_bytes())
}

/// Scans the decompressed payload for embedded sub-saves (which start with 0xCDEFBCDD),
/// verifying their sub-headers (at + 12 == 1) and recalculating their FNV-1 32 checksums
/// over `payload[at + 32 .. at + 32 + size]`.
pub fn fix_embedded_hashes(payload: &mut [u8]) {
    let magic_bytes = MAGIC.to_le_bytes();
    let mut spots = Vec::new();

    // Collect all magic positions
    let mut offset = 0;
    while offset + 4 <= payload.len() {
        if let Some(pos) = payload[offset..].windows(4).position(|w| w == magic_bytes) {
            let abs_pos = offset + pos;
            spots.push(abs_pos);
            offset = abs_pos + 4;
        } else {
            break;
        }
    }

    // Process from deepest to outermost
    spots.sort_unstable_by(|a, b| b.cmp(a));
    trace!(
        count = spots.len(),
        "scanning embedded sub-saves for checksum healing"
    );

    for at in spots {
        if at.checked_add(16).is_none_or(|end| end > payload.len()) {
            continue;
        }
        let size = read_u32_le(&payload[at + 4..at + 8]) as usize;
        let version = read_u32_le(&payload[at + 12..at + 16]);

        let Some(body_start) = at.checked_add(32) else {
            continue;
        };
        let Some(body_end) = body_start.checked_add(size) else {
            continue;
        };
        if version == 1 && body_end <= payload.len() {
            let hash = fnv1_32(&payload[body_start..body_end]);
            trace!(
                offset = at,
                size,
                hash = format_args!("{hash:#010x}"),
                "healed embedded sub-save checksum"
            );
            write_u32_le(&mut payload[at + 8..at + 12], hash);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn create_synthetic_container(payload_data: &[u8]) -> Vec<u8> {
        let mut raw = vec![0u8; 0x124];
        write_u32_le(&mut raw[0x000..0x004], MAGIC);
        write_u32_le(&mut raw[0x004..0x008], HDR_FNV_LEN as u32);

        // Put some dummy data in header FNV window
        for i in 0..HDR_FNV_LEN {
            raw[HDR_FNV_START + i] = (i & 0xFF) as u8;
        }
        let hdr_hash = fnv1a_32(&raw[HDR_FNV_START..HDR_FNV_START + HDR_FNV_LEN]);
        write_u32_le(&mut raw[0x008..0x00C], hdr_hash);

        // Compress payload with zstd
        let compressed = zstd::encode_all(payload_data, 3).expect("zstd compress");
        raw.extend_from_slice(&compressed);

        let total_minus_104 = (raw.len() - 0x104) as u32;
        write_u32_le(&mut raw[0x100..0x104], total_minus_104);
        write_u32_le(&mut raw[0x104..0x108], MAGIC);
        write_u32_le(&mut raw[0x108..0x10C], compressed.len() as u32);
        write_u32_le(&mut raw[0x10C..0x110], fnv1_32(payload_data));
        write_u32_le(&mut raw[0x110..0x114], 3);

        raw
    }

    #[test]
    fn test_container_roundtrip_fidelity() {
        let payload = b"Roundtrip Invariant Test String with multiple 1234567890 bytes!";
        let raw = create_synthetic_container(payload);

        let container = SaveContainer::from_bytes(raw, None).expect("parse");
        let reencoded = container.to_bytes(3).expect("to_bytes");

        let re_parsed = SaveContainer::from_bytes(reencoded, None).expect("re-parse");
        assert_eq!(re_parsed.payload, payload);
        assert!(re_parsed.header_ok());
        assert!(re_parsed.payload_ok());
        assert!(re_parsed.verify().is_empty());
    }

    #[test]
    fn test_embedded_sub_save_checksum_healing() {
        let mut payload = vec![0u8; 128];
        let sub_at = 16;
        let sub_size = 40;

        // Construct embedded sub-save header
        write_u32_le(&mut payload[sub_at..sub_at + 4], MAGIC);
        write_u32_le(&mut payload[sub_at + 4..sub_at + 8], sub_size as u32);
        write_u32_le(&mut payload[sub_at + 8..sub_at + 12], 0xDEADBEEF); // Outdated checksum
        write_u32_le(&mut payload[sub_at + 12..sub_at + 16], 1); // Version = 1

        // Put some data in sub-save body
        for i in 0..sub_size {
            payload[sub_at + 32 + i] = (i * 3) as u8;
        }

        let expected_hash = fnv1_32(&payload[sub_at + 32..sub_at + 32 + sub_size]);

        // Heal embedded hashes
        fix_embedded_hashes(&mut payload);

        let written_hash = read_u32_le(&payload[sub_at + 8..sub_at + 12]);
        assert_eq!(written_hash, expected_hash);
    }

    #[test]
    fn test_to_bytes_heals_embedded_sub_save() {
        let mut payload = vec![0u8; 128];
        let sub_at = 16;
        let sub_size = 40;
        write_u32_le(&mut payload[sub_at..sub_at + 4], MAGIC);
        write_u32_le(&mut payload[sub_at + 4..sub_at + 8], sub_size as u32);
        write_u32_le(&mut payload[sub_at + 8..sub_at + 12], 0xDEAD_BEEF);
        write_u32_le(&mut payload[sub_at + 12..sub_at + 16], 1);
        for i in 0..sub_size {
            payload[sub_at + 32 + i] = (i * 3) as u8;
        }
        let expected_hash = fnv1_32(&payload[sub_at + 32..sub_at + 32 + sub_size]);

        let raw = create_synthetic_container(&payload);
        let container = SaveContainer::from_bytes(raw, None).expect("parse");
        let reencoded = container.to_bytes(3).expect("to_bytes");
        let reparsed = SaveContainer::from_bytes(reencoded, None).expect("reparse");

        assert_eq!(
            read_u32_le(&reparsed.payload[sub_at + 8..sub_at + 12]),
            expected_hash
        );
    }

    #[test]
    fn test_container_syncs_cached_settings_into_header() {
        let mut payload = vec![0u8; 64];
        payload[12] = 15; // valid settings marker
        payload[13] = 2; // playthrough
        payload[14] = 3; // difficulty = Maddening
        payload[15] = 1; // mode = Classic

        let mut raw = create_synthetic_container(&payload);
        raw[36] = 15; // load-screen summary marker in raw header
        raw[38] = 0; // old difficulty
        raw[39] = 0; // old mode

        let container = SaveContainer::from_bytes(raw, None).expect("parse");
        let reencoded = container.to_bytes(3).expect("to_bytes");

        assert_eq!(reencoded[38], 3); // difficulty synced
        assert_eq!(reencoded[39], 1); // mode synced

        let reparsed = SaveContainer::from_bytes(reencoded, None).expect("reparse");
        assert!(reparsed.header_ok()); // header checksum valid with updated 38, 39
    }

    #[test]
    fn test_header_checksum_ignores_payload_bytes() {
        let mut raw = create_synthetic_container(b"payload");
        let window = u32::MAX;
        write_u32_le(&mut raw[4..8], window);
        let container = SaveContainer {
            raw,
            zstd_offset: MIN_CONTAINER_SIZE,
            payload: Vec::new(),
            path: None,
        };
        assert!(!container.header_ok());
    }

    #[test]
    fn test_embedded_sub_save_with_overflowing_size_is_ignored() {
        let mut payload = vec![0u8; 64];
        write_u32_le(&mut payload[0..4], MAGIC);
        write_u32_le(&mut payload[4..8], u32::MAX);
        write_u32_le(&mut payload[12..16], 1);
        fix_embedded_hashes(&mut payload);
        assert_eq!(read_u32_le(&payload[8..12]), 0);
    }

    #[test]
    fn test_to_bytes_rejects_invalid_header_window() {
        // A container whose header window is out of bounds must fail serialization so
        // that `save_atomic` never replaces a target with an unverifiable header.
        let mut raw = create_synthetic_container(b"payload");
        write_u32_le(&mut raw[4..8], u32::MAX);
        let container = SaveContainer {
            raw,
            zstd_offset: MIN_CONTAINER_SIZE,
            payload: b"payload".to_vec(),
            path: None,
        };
        assert!(matches!(
            container.to_bytes(3),
            Err(SaveError::Corrupted(_))
        ));
    }
}
