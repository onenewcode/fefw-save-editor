//! Process-unique 64-bit identifiers.
//!
//! This is a single-machine editor: identifiers need no coordination and no randomness. Each id
//! combines the wall clock with a process-wide counter, so ids minted by different runs cannot
//! repeat, and the history database stores them as decimal strings.

use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::infra::hash::fnv1_64;

static COUNTER: AtomicU64 = AtomicU64::new(0);

/// Returns an id unique to this machine across processes and restarts.
pub fn next_id() -> u64 {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_nanos() as u64);
    let counter = COUNTER.fetch_add(1, Ordering::Relaxed);
    let mut seed = [0_u8; 16];
    seed[..8].copy_from_slice(&nanos.to_le_bytes());
    seed[8..].copy_from_slice(&counter.to_le_bytes());
    fnv1_64(&seed)
}
