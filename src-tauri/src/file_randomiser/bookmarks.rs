//! Bookmark logic for crawled files: looking up a file's bookmark and applying a
//! colour change to files already in memory.
//!
//! A bookmark is stored by file id (hash of size and modified time), not by path,
//! so it survives a rename or move. There are two lists: global bookmarks (kept in
//! settings) and local bookmarks (kept inside a preset). Local wins over global.
//!
//! Called from `crawl.rs` and from the bookmark commands in `commands.rs`.

use crate::models::{Bookmark, BookmarkInfo, FileEntry};
use std::collections::HashSet;

/// Finds the bookmark for a file hash. A local bookmark overrides a global one.
pub(super) fn resolve_bookmark(
    hash: &str,
    global: &[Bookmark],
    local: &[Bookmark],
) -> Option<BookmarkInfo> {
    // Local overrides global
    if let Some(bm) = local.iter().find(|b| b.hash.eq_ignore_ascii_case(hash)) {
        return Some(BookmarkInfo {
            color: bm.color.clone(),
            is_global: false,
        });
    }

    if let Some(bm) = global.iter().find(|b| b.hash.eq_ignore_ascii_case(hash)) {
        return Some(BookmarkInfo {
            color: bm.color.clone(),
            is_global: true,
        });
    }

    None
}

/// Sets (or clears, when `color` is `None`) the bookmark on every file whose hash
/// is in `hashes`. Keeps the in-memory file list in step with the frontend without
/// needing a full re-crawl.
pub(super) fn apply_bookmark(
    files: &mut [FileEntry],
    hashes: &HashSet<&str>,
    color: &Option<String>,
    is_global: bool,
) {
    for file in files.iter_mut() {
        if let Some(h) = &file.hash {
            if hashes.contains(h.as_str()) {
                file.bookmark = color.as_ref().map(|c| BookmarkInfo {
                    color: Some(c.clone()),
                    is_global,
                });
            }
        }
    }
}
