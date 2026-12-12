//! Persisted randomiser statistics: open history, pick counts and the recency list.
//!
//! These live in `randomiser_stats.json` in the app data folder so they survive a
//! restart. File ids change on every crawl, so pick counts and the recency list are
//! stored by path and mapped back to ids by `crawl.rs`.
//!
//! `PathPickCounts` and `prune_history` are also used from `lib.rs` at startup.

use super::paths::file_path_string;
use crate::models::{AppStateData, HistoryEntry, PersistedStats};
use crate::setting_commands::get_app_settings;
use chrono::Utc;
use std::collections::HashMap;
use std::sync::Mutex;
use tauri::Manager;

/// Pick counts loaded from disk at startup, keyed by file path.
/// Held in Tauri managed state until the next crawl turns them back into ids.
pub struct PathPickCounts(pub Mutex<HashMap<String, u32>>);

/// Where the stats file lives, or `None` if the app data folder is unavailable.
pub(super) fn stats_file_path(app: &tauri::AppHandle) -> Option<std::path::PathBuf> {
    app.path()
        .app_data_dir()
        .ok()
        .map(|d| d.join("randomiser_stats.json"))
}

/// Drops history entries older than `retention_days`. 0 means keep everything.
pub fn prune_history(history: &mut Vec<HistoryEntry>, retention_days: u32) {
    if retention_days == 0 {
        return;
    }

    let cutoff = Utc::now() - chrono::Duration::days(retention_days as i64);
    history.retain(|h| h.opened_at >= cutoff);
}

/// Writes history, pick counts and (optionally) the recency list to disk.
///
/// Called after every open so a crash loses at most the last pick. Errors are
/// ignored on purpose: failing to save stats must never stop a file opening.
pub(super) fn save_persisted_stats(app: &tauri::AppHandle, data: &AppStateData) {
    let Some(path) = stats_file_path(app) else {
        return;
    };

    // ---- Settings that control what is saved ----
    let settings = get_app_settings(app.clone()).ok();
    let retention_days = settings
        .as_ref()
        .map(|s| s.file_randomiser.history_retention_days)
        .unwrap_or(180);
    let persist_recency = settings
        .as_ref()
        .map(|s| s.file_randomiser.persist_recency)
        .unwrap_or(false);

    // ---- History ----
    let mut history = data.history.clone();
    prune_history(&mut history, retention_days);

    // ---- Pick counts, converted from ids to paths ----
    let path_pick_counts: HashMap<String, u32> = data
        .files
        .iter()
        .filter_map(|f| {
            let count = *data.pick_counts.get(&f.id)?;
            if count == 0 {
                return None;
            }
            Some((file_path_string(&f.path), count))
        })
        .collect();

    // ---- Recency list, converted from ids to paths ----
    let recency_list_paths: Vec<String> = if persist_recency {
        data.recency_list
            .iter()
            .filter_map(|id| data.files.iter().find(|f| f.id == *id))
            .map(|f| file_path_string(&f.path))
            .collect()
    } else {
        vec![]
    };

    let stats = PersistedStats {
        history,
        path_pick_counts,
        recency_list_paths,
        picks_since_decay: data.picks_since_decay,
    };

    if let Ok(json) = serde_json::to_string_pretty(&stats) {
        let _ = std::fs::write(path, json);
    }
}
