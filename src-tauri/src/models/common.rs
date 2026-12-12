//! Types shared by every tool (saved paths, file entries, bookmarks) and the
//! bookmark hash. Mirrors `src/types/common.ts`.

use serde::{Deserialize, Serialize};
use tauri_plugin_dialog::FilePath;

fn meta_len_and_mtime(meta: &std::fs::Metadata) -> (u64, u64) {
    let modified = meta
        .modified()
        .unwrap_or(std::time::SystemTime::UNIX_EPOCH)
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    (meta.len(), modified)
}

fn fnv1a_64(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf29ce484222325, |h, b| {
        (h ^ *b as u64).wrapping_mul(0x100000001b3)
    })
}

/// Stable bookmark id: FNV-1a 64 over (size, mtime seconds), little endian.
pub fn hash_from_meta(meta: &std::fs::Metadata) -> u64 {
    let (len, modified) = meta_len_and_mtime(meta);
    let mut bytes = [0u8; 16];
    bytes[..8].copy_from_slice(&len.to_le_bytes());
    bytes[8..].copy_from_slice(&modified.to_le_bytes());
    fnv1a_64(&bytes)
}

#[derive(Debug, Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct SavedPath {
    pub id: u64,
    pub name: String,
    pub path: FilePath,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct FileEntryBase {
    pub id: u64,
    pub name: String,
    pub path: FilePath,
    pub is_dir: bool,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Bookmark {
    pub hash: String,
    pub path: FilePath, // absolute path (primary key)
    #[serde(default)]
    pub color: Option<String>,
}

#[cfg(test)]
#[path = "common_tests.rs"]
mod tests;
