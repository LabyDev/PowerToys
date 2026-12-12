//! Lists everything under the chosen folder for the sorter.
//!
//! Called by `preview` (every fresh preview) and `execute`/`undo` (to refresh
//! the file list after files moved).

use super::log::emit_log;
use crate::models::SorterFileEntry;
use ignore::WalkBuilder;
use std::path::Path;
use tauri::AppHandle;

/// Walks `path` recursively and returns every entry below it (not the root).
///
/// All of the `ignore` crate's filters are switched off: the sorter must see
/// hidden files and files a `.gitignore` would normally hide, because the user
/// expects every file in the folder to be sorted.
pub fn crawl_directory(path: &str, app: &AppHandle) -> Result<Vec<SorterFileEntry>, String> {
    emit_log(app, &format!("Crawling directory: {}", path));

    let mut entries = Vec::new();
    let walker = WalkBuilder::new(path)
        .hidden(false)
        .git_ignore(false)
        .git_global(false)
        .git_exclude(false)
        .ignore(false)
        .parents(false)
        .build();

    for entry in walker {
        let entry = entry.map_err(|e| e.to_string())?;
        let p = entry.path();

        // The walker yields the root itself first; it is not a sortable entry.
        if p == Path::new(path) {
            continue;
        }

        let size = entry.metadata().map(|m| m.len()).unwrap_or(0);
        entries.push(SorterFileEntry {
            path: p.to_string_lossy().to_string(),
            name: p
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default(),
            is_dir: p.is_dir(),
            size,
            noise_ranges: Vec::new(),
        });

        if entries.len().is_multiple_of(500) {
            emit_log(app, &format!("Crawled {} entries...", entries.len()));
        }
    }

    emit_log(app, &format!("Found {} entries", entries.len()));
    Ok(entries)
}
