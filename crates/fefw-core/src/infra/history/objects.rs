//! Content-addressed immutable object store backed by filesystem SHA-256 paths.

use sha2::{Digest, Sha256};
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

use crate::error::{Result, SaveError};

pub struct ObjectStore {
    objects_dir: PathBuf,
    staging_dir: PathBuf,
    gc_dir: PathBuf,
}

impl ObjectStore {
    pub fn new(history_dir: impl AsRef<Path>) -> Result<Self> {
        let root = history_dir.as_ref();
        let objects_dir = root.join("objects").join("sha256");
        let staging_dir = root.join("staging");
        let gc_dir = root.join("gc");

        fs::create_dir_all(&objects_dir)?;
        fs::create_dir_all(&staging_dir)?;
        fs::create_dir_all(&gc_dir)?;

        Ok(Self {
            objects_dir,
            staging_dir,
            gc_dir,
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
        let mut hasher = Sha256::new();
        hasher.update(bytes);
        let sha256: [u8; 32] = hasher.finalize().into();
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
            .join(format!("obj_stage_{}.tmp", uuid::Uuid::new_v4()));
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

        let mut hasher = Sha256::new();
        hasher.update(&bytes);
        let actual_hash: [u8; 32] = hasher.finalize().into();

        if &actual_hash != sha256 {
            return Err(SaveError::Corrupted(format!(
                "Object corrupted: expected SHA-256 {}, got {}",
                hex_digest(sha256),
                hex_digest(&actual_hash)
            )));
        }

        Ok(bytes)
    }

    /// Move object to GC holding area.
    pub fn move_to_gc(&self, sha256: &[u8; 32], gc_token: &str) -> Result<()> {
        let dest = self.gc_object_path(sha256, gc_token)?;
        let src = self.object_path(sha256);
        if !src.is_file() {
            return Ok(());
        }

        fs::create_dir_all(
            dest.parent()
                .ok_or_else(|| SaveError::Corrupted("GC object path has no parent".to_string()))?,
        )?;
        fs::rename(src, dest)?;
        Ok(())
    }

    /// Physically delete object from GC holding area.
    pub fn delete_gc_object(&self, sha256: &[u8; 32], gc_token: &str) -> Result<()> {
        let dest = self.gc_object_path(sha256, gc_token)?;
        if dest.is_file() {
            fs::remove_file(dest)?;
        }
        Ok(())
    }

    fn gc_object_path(&self, sha256: &[u8; 32], gc_token: &str) -> Result<PathBuf> {
        let id = gc_token
            .strip_prefix("gc_token_")
            .and_then(|value| uuid::Uuid::parse_str(value).ok())
            .ok_or_else(|| SaveError::Corrupted("Invalid GC ownership token".to_string()))?;
        if gc_token != format!("gc_token_{id}") {
            return Err(SaveError::Corrupted(
                "Noncanonical GC ownership token".to_string(),
            ));
        }
        Ok(self.gc_dir.join(gc_token).join(hex_digest(sha256)))
    }
}

fn hex_digest(bytes: &[u8; 32]) -> String {
    let mut s = String::with_capacity(64);
    for b in bytes {
        use std::fmt::Write;
        let _ = write!(s, "{:02x}", b);
    }
    s
}
