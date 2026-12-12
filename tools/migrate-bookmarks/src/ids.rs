//! Bookmark id algorithms: the 3.x one (SipHash) and the 4.0.0 one (FNV-1a).
//!
//! A bookmark does not point at a path, it points at an id derived from the
//! file's size in bytes and its modified time (whole seconds since the Unix
//! epoch). That way a bookmark survives renaming or moving a file, but it is
//! lost when the file is edited (size or mtime changes) and ids can collide
//! for two files with the same size and mtime.
//!
//! 3.x fed (size, mtime) into std's `DefaultHasher`, which is SipHash-1-3 with
//! zero keys. Its output is not guaranteed stable across Rust versions, which
//! is why 4.0.0 switched to FNV-1a: a tiny, fixed algorithm we can write down
//! and never worry about again. Both are rendered as lowercase hex without
//! padding (`format!("{:x}")`), exactly like the app stores them.

use std::collections::hash_map::DefaultHasher;
use std::fs::Metadata;
use std::hash::{Hash, Hasher};
use std::time::{SystemTime, UNIX_EPOCH};

/// Size in bytes and modified time in whole seconds, the two inputs of both ids.
pub fn len_and_mtime(meta: &Metadata) -> (u64, u64) {
    let modified = meta
        .modified()
        .unwrap_or(SystemTime::UNIX_EPOCH)
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    (meta.len(), modified)
}

/// The exact 3.x algorithm: `DefaultHasher` over `len` then `modified`.
pub fn old_id(len: u64, modified: u64) -> u64 {
    let mut hasher = DefaultHasher::new();
    len.hash(&mut hasher);
    modified.hash(&mut hasher);
    hasher.finish()
}

/// 64 bit FNV-1a: for each byte, XOR it in, then multiply by the FNV prime.
fn fnv1a_64(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf29ce484222325, |h, b| {
        (h ^ *b as u64).wrapping_mul(0x100000001b3)
    })
}

/// The 4.0.0 algorithm: FNV-1a over `len` and `modified` as little endian bytes.
pub fn new_id(len: u64, modified: u64) -> u64 {
    let mut bytes = [0u8; 16];
    bytes[..8].copy_from_slice(&len.to_le_bytes());
    bytes[8..].copy_from_slice(&modified.to_le_bytes());
    fnv1a_64(&bytes)
}

/// Id as stored in the JSON files (lowercase hex, no padding).
pub fn to_hex(id: u64) -> String {
    format!("{:x}", id)
}
