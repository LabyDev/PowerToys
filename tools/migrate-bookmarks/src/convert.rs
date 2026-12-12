//! Conversion logic: build an old id to new id map from real files, then rewrite
//! the `hash` of every bookmark in a JSON document.
//!
//! Only bookmark `hash` values are touched; every other field is kept as is.

use crate::ids::{len_and_mtime, new_id, old_id, to_hex};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::Path;

/// Counts reported per file.
#[derive(Debug, Default, PartialEq, Eq, Clone, Copy)]
pub struct Counts {
    /// Old ids that were rewritten.
    pub converted: usize,
    /// Ids that already are a valid 4.0.0 id of a known file.
    pub already_new: usize,
    /// Ids matching no known file, left untouched.
    pub not_found: usize,
}

/// Ids of all files seen so far, in both formats.
#[derive(Default)]
pub struct IdMap {
    old_to_new: HashMap<String, String>,
    new_ids: HashSet<String>,
}

impl IdMap {
    /// Registers one file. Unreadable files are skipped.
    pub fn add_file(&mut self, path: &Path) {
        let Ok(meta) = fs::metadata(path) else { return };
        if !meta.is_file() {
            return;
        }
        let (len, modified) = len_and_mtime(&meta);
        let new = to_hex(new_id(len, modified));
        self.old_to_new
            .insert(to_hex(old_id(len, modified)), new.clone());
        self.new_ids.insert(new);
    }

    /// Registers every file below `dir`, recursively (std only, no symlink following).
    pub fn add_dir(&mut self, dir: &Path) {
        let Ok(entries) = fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            if kind.is_dir() {
                self.add_dir(&entry.path());
            } else if kind.is_file() {
                self.add_file(&entry.path());
            }
        }
    }

    /// Registers a path that is either a file or a folder.
    pub fn add_path(&mut self, path: &Path) {
        if path.is_dir() {
            self.add_dir(path);
        } else {
            self.add_file(path);
        }
    }
}

/// Rewrites the `hash` of each bookmark in `bookmarks` (a JSON array of objects).
///
/// An id that is already a known 4.0.0 id wins over an old match, so running the
/// tool twice never changes anything the second time.
///
/// Bookmarks from the oldest versions have no `hash` at all, only a `path`. Those get
/// their 4.0.0 id straight from the file they point to, when it exists.
pub fn convert_bookmarks(bookmarks: &mut [Value], map: &IdMap) -> Counts {
    let mut counts = Counts::default();
    for bookmark in bookmarks {
        let Some(hash) = bookmark.get("hash").and_then(Value::as_str) else {
            match id_from_path(bookmark) {
                Some(new) => {
                    bookmark["hash"] = Value::String(new);
                    counts.converted += 1;
                }
                None => counts.not_found += 1,
            }
            continue;
        };
        let key = hash.to_lowercase();
        if map.new_ids.contains(&key) {
            counts.already_new += 1;
        } else if let Some(new) = map.old_to_new.get(&key) {
            bookmark["hash"] = Value::String(new.clone());
            counts.converted += 1;
        } else {
            counts.not_found += 1;
        }
    }
    counts
}

/// The 4.0.0 id of the file a bookmark's `path` points to, or None if it is missing.
fn id_from_path(bookmark: &Value) -> Option<String> {
    let path = bookmark.get("path").and_then(Value::as_str)?;
    let meta = fs::metadata(path).ok().filter(|m| m.is_file())?;
    let (len, modified) = len_and_mtime(&meta);
    Some(to_hex(new_id(len, modified)))
}

/// Paths (`paths[].path`) of a preset document.
pub fn preset_paths(doc: &Value) -> Vec<String> {
    string_field(doc.get("paths"), "path")
}

/// Stored file paths of a bookmark list, used directly instead of scanning.
pub fn bookmark_paths(bookmarks: &[Value]) -> Vec<String> {
    string_field(Some(&Value::Array(bookmarks.to_vec())), "path")
}

fn string_field(array: Option<&Value>, field: &str) -> Vec<String> {
    array
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(|item| item.get(field).and_then(Value::as_str))
                .map(String::from)
                .collect()
        })
        .unwrap_or_default()
}
