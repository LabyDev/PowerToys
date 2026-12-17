//! Tauri command handlers for the File Randomiser. The frontend calls these by
//! name through `src/core/api/fileRandomiserApi.ts`.
//!
//! Each handler stays thin: unpack arguments, call into the logic modules
//! (`crawl`, `pick`, `presets`, `bookmarks`, `opener`), return. Command names are
//! registered in `lib.rs` and must not change, the frontend invokes them by name.

use super::bookmarks::apply_bookmark;
use super::crawl::crawl_paths_blocking;
use super::opener::open_file_entry;
use super::pick::pick_and_open;
use super::picker::compute_candidate_factors;
use super::presets::{load_presets, presets_dir, resolve_launch_target, write_preset};
use super::stats::PathPickCounts;
use crate::models::{AppStateData, Bookmark, FileEntry, FileScore, RandomiserPreset, SavedPath};
use crate::setting_commands::get_app_settings;
use std::collections::{HashMap, HashSet};
use std::sync::Mutex;
use tauri::{Manager, State};
use tauri_plugin_dialog::{DialogExt, FilePath};
use tauri_plugin_opener::OpenerExt;

// ---- Export ----

/// Asks where to save, then writes `content` as a CSV file. Cancelling is not an error.
#[tauri::command]
pub async fn save_csv(
    app: tauri::AppHandle,
    filename: String,
    content: String,
) -> Result<(), String> {
    // The save dialog blocks, so it runs on a blocking thread.
    tauri::async_runtime::spawn_blocking(move || {
        let path = app
            .dialog()
            .file()
            .add_filter("CSV", &["csv"])
            .set_file_name(&filename)
            .blocking_save_file();
        match path {
            Some(FilePath::Path(p)) => std::fs::write(p, content).map_err(|e| e.to_string()),
            Some(FilePath::Url(_)) => Err("URL paths not supported for CSV export".to_string()),
            None => Ok(()), // user cancelled
        }
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Asks where to save, then writes the bookmarks as pretty JSON. Cancelling is not an error.
#[tauri::command]
pub fn export_bookmarks(
    app: tauri::AppHandle,
    bookmarks: Vec<Bookmark>,
    filename: String,
) -> Result<(), String> {
    let path = app
        .dialog()
        .file()
        .add_filter("JSON", &["json"])
        .set_file_name(&filename)
        .blocking_save_file();
    match path {
        Some(FilePath::Path(p)) => {
            let json = serde_json::to_string_pretty(&bookmarks).map_err(|e| e.to_string())?;
            std::fs::write(p, json).map_err(|e| e.to_string())
        }
        Some(FilePath::Url(_)) => Err("URL paths not supported for JSON export".to_string()),
        None => Ok(()), // user cancelled
    }
}

// ---- App state and saved folders ----

#[tauri::command]
pub fn get_app_state(state: State<'_, Mutex<AppStateData>>) -> AppStateData {
    state.lock().unwrap().clone()
}

#[tauri::command]
pub fn update_app_state(app_data: State<'_, Mutex<AppStateData>>, new_data: AppStateData) {
    let mut data = app_data.lock().unwrap();
    *data = new_data;
}

/// Windows: our own dialog (shows files, multi select, no E_UNEXPECTED). `label` is the
/// translated text of its "add" button, also used as the dialog title.
#[cfg(windows)]
fn pick_folders(app: &tauri::AppHandle, label: String) -> Option<Vec<FilePath>> {
    // The owner window makes the dialog modal and keeps it on top of the app.
    let owner = app
        .get_webview_window("main")
        .and_then(|w| w.hwnd().ok())
        .map(|h| h.0 as isize)
        .unwrap_or(0);

    let paths = super::folder_dialog::pick_folders(owner, label.clone(), label)?;
    Some(paths.into_iter().map(FilePath::Path).collect())
}

/// Other platforms keep the plugin's folder picker; `label` is unused.
#[cfg(not(windows))]
fn pick_folders(app: &tauri::AppHandle, _label: String) -> Option<Vec<FilePath>> {
    app.dialog().file().blocking_pick_folders()
}

#[tauri::command]
pub async fn add_path_via_dialog(
    app: tauri::AppHandle,
    app_data: State<'_, Mutex<AppStateData>>,
    label: String,
) -> Result<Vec<SavedPath>, String> {
    // Pick multiple folders (blocking UI call on a blocking thread)
    let folders = tauri::async_runtime::spawn_blocking(move || pick_folders(&app, label))
        .await
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "Dialog cancelled".to_string())?;

    let mut data = app_data.lock().unwrap();
    let mut added = Vec::new();

    for folder in folders {
        let name = folder
            .as_path()
            .and_then(|p| p.file_name())
            .and_then(|s| s.to_str())
            .unwrap_or("unknown")
            .to_string();

        let new_path = SavedPath {
            id: data.paths.iter().map(|p| p.id).max().unwrap_or(0) + 1,
            name,
            path: folder,
        };

        data.paths.push(new_path.clone());
        added.push(new_path);
    }

    Ok(added)
}

#[tauri::command]
pub fn remove_path(app_data: State<'_, Mutex<AppStateData>>, id: u64) -> bool {
    let mut data = app_data.lock().unwrap();

    // Retain only the paths whose id does NOT match the one we want to remove
    let original_len = data.paths.len();
    data.paths.retain(|p| p.id != id);

    // Return true if something was removed
    original_len != data.paths.len()
}

#[tauri::command]
pub fn set_preset_path_weights(
    app_data: State<'_, Mutex<AppStateData>>,
    weights: HashMap<String, f64>,
) {
    app_data.lock().unwrap().preset_path_weights = weights;
}

// ---- Crawling, picking, opening ----

#[tauri::command]
pub async fn crawl_paths(
    app: tauri::AppHandle,
    global_bookmarks: Vec<Bookmark>,
    local_bookmarks: Vec<Bookmark>,
) -> Result<Vec<FileEntry>, String> {
    // Walking the disk is slow, so it must not run on the async runtime.
    tauri::async_runtime::spawn_blocking(move || {
        let app_data = app.state::<Mutex<AppStateData>>();
        let path_pick_counts = app.state::<PathPickCounts>();
        crawl_paths_blocking(
            &app,
            &app_data,
            &path_pick_counts,
            global_bookmarks,
            local_bookmarks,
        )
    })
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn pick_random_file(
    app: tauri::AppHandle,
    app_data: State<'_, Mutex<AppStateData>>,
) -> Option<FileEntry> {
    pick_and_open(app, &app_data)
}

#[tauri::command]
pub fn open_file_by_id(
    app: tauri::AppHandle,
    app_data: State<'_, Mutex<AppStateData>>,
    id: u64,
    force: Option<bool>,
) -> Option<FileEntry> {
    let data = app_data.lock().unwrap();
    let file = data.files.iter().find(|f| f.id == id)?.clone();
    drop(data);

    open_file_entry(&app, &file, None, force.unwrap_or(false));

    Some(file)
}

/// Quick launch entry point: load a preset or folder, crawl it and optionally pick.
#[tauri::command]
pub async fn randomiser_launch(
    app: tauri::AppHandle,
    path: Option<String>,
    preset: Option<String>,
    pick: bool,
) -> Result<Option<RandomiserPreset>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let target = resolve_launch_target(&app, path, preset)?;

        let app_data = app.state::<Mutex<AppStateData>>();
        {
            let mut data = app_data.lock().unwrap();
            data.paths = target.paths;
            data.filter_rules = target.filter_rules;
            data.preset_path_weights = target.path_weights;
        }

        let global_bookmarks = get_app_settings(app.clone())?
            .file_randomiser
            .global_bookmarks;
        let path_pick_counts = app.state::<PathPickCounts>();
        crawl_paths_blocking(
            &app,
            &app_data,
            &path_pick_counts,
            global_bookmarks,
            target.local_bookmarks,
        );

        if pick {
            pick_and_open(app.clone(), &app_data);
        }

        Ok(target.preset)
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Opens a folder in the system file manager. URLs are rejected.
#[tauri::command]
pub fn open_path(app: tauri::AppHandle, path: FilePath) -> Result<(), String> {
    let folder_path = match path {
        FilePath::Path(p) => p,
        FilePath::Url(u) => {
            return Err(format!("Cannot open URL: {}", u));
        }
    };

    app.opener()
        .open_path(folder_path.to_string_lossy(), None::<String>)
        .map_err(|e| e.to_string())?;

    Ok(())
}

// ---- Presets ----

#[tauri::command]
pub fn open_presets_folder(app: tauri::AppHandle) -> Result<(), String> {
    let dir = presets_dir(&app)?;

    app.opener()
        .open_path(dir.to_string_lossy(), None::<String>)
        .map_err(|e| e.to_string())?;

    Ok(())
}

#[tauri::command]
pub fn get_presets(app: tauri::AppHandle) -> Result<Vec<RandomiserPreset>, String> {
    load_presets(&app)
}

#[tauri::command]
pub fn save_preset(app: tauri::AppHandle, preset: RandomiserPreset) -> Result<(), String> {
    write_preset(&app, &preset)
}

// ---- Scores and bookmarks ----

/// The current weight of every candidate, for the stats window.
#[tauri::command]
pub fn get_file_scores(
    app: tauri::AppHandle,
    app_data: State<'_, Mutex<AppStateData>>,
) -> Result<Vec<FileScore>, String> {
    let settings = get_app_settings(app.clone())?;
    let randomness_level = settings.file_randomiser.randomness_level;
    let r = (randomness_level as f64 / 100.0).clamp(0.0, 1.0);

    let data = app_data.lock().unwrap();

    let candidates: Vec<(usize, &FileEntry)> = data
        .files
        .iter()
        .enumerate()
        .filter(|(_, f)| !f.excluded)
        .collect();

    if candidates.is_empty() {
        return Ok(vec![]);
    }

    let factors = compute_candidate_factors(&data, &candidates, &settings, r);

    let scores: Vec<FileScore> = candidates
        .iter()
        .enumerate()
        .map(|(i, (_, file))| FileScore {
            id: file.id,
            name: file.name.clone(),
            is_excluded: file.excluded,
            order_score: factors.order_scores[i],
            memory_factor: factors.memory_factors[i],
            bookmark_factor: factors.bookmark_factors[i],
            coverage_factor: factors.coverage_factors[i],
            total_weight: factors.weights[i],
        })
        .collect();

    Ok(scores)
}

#[tauri::command]
pub fn update_file_bookmark(
    app_data: State<'_, Mutex<AppStateData>>,
    hash: String,
    color: Option<String>,
    is_global: bool,
) -> Result<(), String> {
    let mut data = app_data.lock().unwrap();
    let hashes = HashSet::from([hash.as_str()]);
    apply_bookmark(&mut data.files, &hashes, &color, is_global);
    Ok(())
}

#[tauri::command]
pub fn update_file_bookmarks_bulk(
    app_data: State<'_, Mutex<AppStateData>>,
    hashes: Vec<String>,
    color: Option<String>,
    is_global: bool,
) -> Result<(), String> {
    let mut data = app_data.lock().unwrap();
    let hash_set: HashSet<&str> = hashes.iter().map(|h| h.as_str()).collect();
    apply_bookmark(&mut data.files, &hash_set, &color, is_global);
    Ok(())
}
