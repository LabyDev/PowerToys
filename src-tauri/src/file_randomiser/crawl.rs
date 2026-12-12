//! Crawling: walks the saved folders, builds the `FileEntry` list and restores the
//! persisted pick counts and recency list onto the new file ids.
//!
//! Called from `commands.rs` (`crawl_paths`) and the launch flow (`randomiser_launch`).
//! Holds the app state lock for the whole crawl, so callers run it on a blocking thread.

use super::bookmarks::resolve_bookmark;
use super::filter::{should_exclude, should_include};
use super::paths::file_path_string;
use super::picker::recency_window_for;
use super::stats::{stats_file_path, PathPickCounts};
use crate::models::common::hash_from_meta;
use crate::models::{AppStateData, Bookmark, FileEntry, PersistedStats};
use crate::setting_commands::get_app_settings;
use ignore::WalkBuilder;
use rayon::prelude::*;
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use tauri_plugin_dialog::FilePath;

/// Hidden files are skipped: dot files everywhere, plus the hidden attribute on Windows.
fn is_system_file(path: &std::path::Path) -> bool {
    if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
        // Unix hidden files
        if name.starts_with('.') {
            return true;
        }
    }

    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if let Ok(meta) = path.metadata() {
            const FILE_ATTRIBUTE_HIDDEN: u32 = 0x2;
            if meta.file_attributes() & FILE_ATTRIBUTE_HIDDEN != 0 {
                return true;
            }
        }
    }

    false
}

/// Walks every saved folder in parallel and returns `(path, bookmark hash)` pairs.
/// The hash is computed here from the metadata we already have, so each file's
/// metadata is only read once.
fn collect_files(paths: &[crate::models::SavedPath]) -> Vec<(std::path::PathBuf, u64)> {
    let all_files: Arc<Mutex<Vec<(std::path::PathBuf, u64)>>> = Arc::new(Mutex::new(Vec::new()));

    for saved_path in paths {
        if let Some(p) = saved_path.path.as_path() {
            if p.is_dir() {
                let collected = Arc::clone(&all_files);
                WalkBuilder::new(p)
                    .hidden(false)
                    .filter_entry(|e| !is_system_file(e.path()))
                    .build_parallel()
                    .run(|| {
                        let collected = Arc::clone(&collected);
                        Box::new(move |entry| {
                            use ignore::WalkState;
                            if let Ok(e) = entry {
                                if let Ok(meta) = e.metadata() {
                                    if meta.is_file() {
                                        collected
                                            .lock()
                                            .unwrap()
                                            .push((e.path().to_path_buf(), hash_from_meta(&meta)));
                                    }
                                }
                            }
                            WalkState::Continue
                        })
                    });
            }
        }
    }

    Arc::try_unwrap(all_files).unwrap().into_inner().unwrap()
}

/// Rebuilds `data.files` from disk and restores persisted stats onto the new ids.
///
/// File ids are handed out fresh on every crawl, so anything saved from an earlier
/// run (pick counts, recency list) is keyed by path and remapped here.
pub(super) fn crawl_paths_blocking(
    app: &tauri::AppHandle,
    app_data: &Mutex<AppStateData>,
    path_pick_counts: &PathPickCounts,
    global_bookmarks: Vec<Bookmark>,
    local_bookmarks: Vec<Bookmark>,
) -> Vec<FileEntry> {
    let mut data = app_data.lock().unwrap();
    data.files.clear();

    let paths = data.paths.clone();
    let filter_rules = data.filter_rules.clone();
    let next_id = AtomicU64::new(1);

    // ---- Walk the folders ----
    let all_files = collect_files(&paths);

    // ---- Build entries (parallel): filter rules and bookmark lookup per file ----
    let file_entries: Vec<FileEntry> = all_files
        .into_par_iter()
        .map(|(path, hash_val)| {
            let id = next_id.fetch_add(1, Ordering::SeqCst);
            let name = path
                .file_name()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or("unknown".to_string());

            let included = should_include(
                &path,
                hash_val,
                &filter_rules,
                &global_bookmarks,
                &local_bookmarks,
            );
            let excluded = if included {
                false
            } else {
                should_exclude(
                    &path,
                    hash_val,
                    &filter_rules,
                    &global_bookmarks,
                    &local_bookmarks,
                )
            };

            let hash_string = format!("{:x}", hash_val);
            let bookmark = resolve_bookmark(&hash_string, &global_bookmarks, &local_bookmarks);

            FileEntry {
                id,
                name,
                path: FilePath::Path(path),
                excluded,
                hash: Some(hash_string),
                bookmark,
            }
        })
        .collect();

    data.files = file_entries;

    // ---- Remap persisted path-keyed pick counts to current file ids ----
    let persisted = path_pick_counts.0.lock().unwrap();
    data.pick_counts = data
        .files
        .iter()
        .filter_map(|f| {
            persisted
                .get(&file_path_string(&f.path))
                .map(|&count| (f.id, count))
        })
        .collect();

    // ---- Remap persisted recency list (paths to ids) when persist_recency is on ----
    let persist_recency = get_app_settings(app.clone())
        .ok()
        .map(|s| s.file_randomiser.persist_recency)
        .unwrap_or(false);
    if persist_recency {
        if let Some(stats_path) = stats_file_path(app) {
            if let Ok(content) = std::fs::read_to_string(stats_path) {
                if let Ok(stats) = serde_json::from_str::<PersistedStats>(&content) {
                    if !stats.recency_list_paths.is_empty() {
                        let recency_window = recency_window_for(data.files.len());
                        let path_to_id: HashMap<String, u64> = data
                            .files
                            .iter()
                            .map(|f| (file_path_string(&f.path), f.id))
                            .collect();
                        let remapped: Vec<u64> = stats
                            .recency_list_paths
                            .iter()
                            .filter_map(|p| path_to_id.get(p).copied())
                            .collect();
                        let start = remapped.len().saturating_sub(recency_window * 2);
                        data.recency_list = remapped[start..].to_vec();
                    }
                }
            }
        }
    }

    data.files.clone()
}
