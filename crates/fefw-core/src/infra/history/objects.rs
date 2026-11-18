//! Content-addressed immutable object store backed by filesystem SHA-256 paths.

use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

use crate::error::{Result, SaveError};
use crate::infra::hash::content_sha256;
use crate::infra::id::next_id;

pub struct ObjectStore {
    objects_dir: PathBuf,
    staging_dir: PathBuf,
}

impl ObjectStore {
    pub fn new(history_dir: impl AsRef<Path>) -> Result<Self> {
        let root = history_dir.as_ref();
        let objects_dir = root.join("objects").join("sha256");
        let staging_dir = root.join("staging");

        fs::create_dir_all(&objects_dir)?;
        fs::create_dir_all(&staging_dir)?;

        Ok(Self {
            objects_dir,
            staging_dir,
        })
    }

    fn object_rel_path(sha256: &[u8; 32]) -> (String, String) {
        let hex = hex_digest(sha256);
        let prefix = hex[..2].to_string();
        let suffix = hex[2..].to_string();
        (prefix, suffix)
    }

    pub fn object_path(&self, sha256: &[u8; 32]) -> PathBuf {
        let (prefix, suffix) = Self::object_rel_path(sha256);
        self.objects_dir.join(prefix).join(suffix)
    }

    pub fn has_object(&self, sha256: &[u8; 32]) -> bool {
        self.object_path(sha256).is_file()
    }

    /// Stores raw bytes into the object store immutably.
    /// If an object with the same hash already exists, validates size and reuses.
    pub fn store_object(&self, bytes: &[u8]) -> Result<([u8; 32], u64)> {
        let sha256 = content_sha256(bytes);
        let byte_len = bytes.len() as u64;

        let target_path = self.object_path(&sha256);
        if target_path.is_file() {
            let meta = fs::metadata(&target_path)?;
            if meta.len() == byte_len {
                return Ok((sha256, byte_len));
            } else {
                return Err(SaveError::Corrupted(format!(
                    "Object collision with mismatched size: expected {}, found on disk {}",
                    byte_len,
                    meta.len()
                )));
            }
        }

        // Write to staging first
        let stage_file = self
            .staging_dir
            .join(format!("obj_stage_{}.tmp", next_id()));
        {
            let mut f = File::create(&stage_file)?;
            f.write_all(bytes)?;
            f.sync_all()?;
        }

        // Create parent prefix directory
        if let Some(parent) = target_path.parent() {
            fs::create_dir_all(parent)?;
        }

        // Atomic rename into final location
        fs::rename(&stage_file, &target_path)?;

        Ok((sha256, byte_len))
    }

    /// Read raw bytes for an object and verify SHA-256 integrity.
    pub fn read_object(&self, sha256: &[u8; 32]) -> Result<Vec<u8>> {
        let path = self.object_path(sha256);
        if !path.is_file() {
            return Err(SaveError::Io(io::Error::new(
                io::ErrorKind::NotFound,
                format!("Object {:?} not found in object store", hex_digest(sha256)),
            )));
        }

        let mut f = File::open(&path)?;
        let mut bytes = Vec::new();
        f.read_to_end(&mut bytes)?;

        let actual_hash = content_sha256(&bytes);

        if &actual_hash != sha256 {
            return Err(SaveError::Corrupted(format!(
                "Object corrupted: expected SHA-256 {}, got {}",
                hex_digest(sha256),
                hex_digest(&actual_hash)
            )));
        }

        Ok(bytes)
    }

    /// Deletes an object file. Missing objects are ignored.
    pub fn delete_object(&self, sha256: &[u8; 32]) -> Result<()> {
        let path = self.object_path(sha256);
        if path.is_file() {
            fs::remove_file(&path)?;
        }
        Ok(())
    }

    /// Lists every object currently stored, for reference-counted collection.
    pub fn list_objects(&self) -> Result<Vec<[u8; 32]>> {
        let mut hashes = Vec::new();
        for prefix in fs::read_dir(&self.objects_dir)? {
            let prefix = prefix?;
            if !prefix.file_type()?.is_dir() {
                continue;
            }
            let prefix_name = prefix.file_name().to_string_lossy().to_string();
            for entry in fs::read_dir(prefix.path())? {
                let entry = entry?;
                if !entry.file_type()?.is_file() {
                    continue;
                }
                let suffix = entry.file_name().to_string_lossy().to_string();
                if let Some(hash) = parse_hex_digest(&(prefix_name.clone() + &suffix)) {
                    hashes.push(hash);
                }
            }
        }
        Ok(hashes)
    }
}

fn parse_hex_digest(hex: &str) -> Option<[u8; 32]> {
    if hex.len() != 64 {
        return None;
    }
    let mut bytes = [0_u8; 32];
    for (index, byte) in bytes.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&hex[index * 2..index * 2 + 2], 16).ok()?;
    }
    Some(bytes)
}

fn hex_digest(bytes: &[u8; 32]) -> String {
    let mut s = String::with_capacity(64);
    for b in bytes {
        use std::fmt::Write;
        let _ = write!(s, "{:02x}", b);
    }
    s
}
