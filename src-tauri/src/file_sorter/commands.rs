//! Tauri commands for the File Sorter. Each one locks the shared state, calls
//! into the logic modules and returns; algorithms and file I/O live elsewhere.
//!
//! Registered in `lib.rs`; the frontend wrappers are in `src/core/api/fileSorterApi.ts`.

use super::crawl::crawl_directory;
use super::execute::run_sort;
use super::log::emit_log;
use super::preview::compute_preview;
use super::undo::run_restore;
use crate::models::FileSorterState;
use crate::setting_commands::get_app_settings;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use tauri::{AppHandle, Manager, State};

// ---- State and directory ----

#[tauri::command]
pub fn get_sorter_state(state: State<'_, Mutex<FileSorterState>>) -> FileSorterState {
    state.lock().unwrap().clone()
}

#[tauri::command]
pub async fn select_sort_directory(
    app: AppHandle,
    state: State<'_, Mutex<FileSorterState>>,
) -> Result<Option<String>, String> {
    use tauri_plugin_dialog::DialogExt;

    let app_for_dialog = app.clone();

    // The folder dialog blocks, so it runs off the async runtime's threads.
    let picked = tauri::async_runtime::spawn_blocking(move || {
        app_for_dialog.dialog().file().blocking_pick_folder()
    })
    .await
    .map_err(|e| e.to_string())?;

    let Some(folder) = picked else {
        return Ok(None); // user cancelled
    };

    let path_str = folder.to_string();

    apply_sort_directory(&app, &state, &path_str);
    Ok(Some(path_str))
}

fn apply_sort_directory(app: &AppHandle, state: &Mutex<FileSorterState>, path: &str) {
    let mut data = state.lock().unwrap();
    data.current_path = Some(path.to_string());

    emit_log(app, &format!("Directory selected: {}", path));
}

#[tauri::command]
pub fn set_sort_directory(
    app: AppHandle,
    state: State<'_, Mutex<FileSorterState>>,
    path: String,
) -> Result<(), String> {
    if !Path::new(&path).is_dir() {
        return Err("path_not_found".to_string());
    }
    apply_sort_directory(&app, &state, &path);
    Ok(())
}

// ---- Preview, sort and undo ----

#[tauri::command]
pub fn get_sort_preview(
    state: State<'_, Mutex<FileSorterState>>,
    app: AppHandle,
) -> Result<FileSorterState, String> {
    let mut data = state.lock().unwrap();

    let root = match &data.current_path {
        Some(p) => p.clone(),
        None => return Err("No folder selected".into()),
    };

    data.files = crawl_directory(&root, &app)?;
    compute_preview(&mut data, &root, &app)?;

    Ok(data.clone())
}

/// Rebuilds the sort plan without re-crawling the filesystem. Use for UI
/// changes that don't affect the file listing (manual groups, noise
/// patterns, case sensitivity, similarity threshold, exclude/force-target).
#[tauri::command]
pub async fn replan_sort(app: AppHandle) -> Result<FileSorterState, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<Mutex<FileSorterState>>();
        let mut data = state.lock().unwrap();

        let root = match &data.current_path {
            Some(p) => p.clone(),
            None => return Err("No folder selected".into()),
        };

        compute_preview(&mut data, &root, &app)?;

        Ok(data.clone())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn sort_files(app: AppHandle) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || run_sort(&app))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
pub fn restore_last_sort(app: AppHandle) -> Result<(), String> {
    run_restore(&app)
}

// ---- Plan settings ----

#[tauri::command]
pub fn set_similarity_threshold(state: State<'_, Mutex<FileSorterState>>, threshold: u8) {
    let mut data = state.lock().unwrap();
    data.similarity_threshold = threshold;
}

#[tauri::command]
pub fn exclude_path(state: State<'_, Mutex<FileSorterState>>, path: String) -> Result<(), String> {
    let mut data = state.lock().unwrap();
    data.excluded_paths.insert(path);
    Ok(())
}

#[tauri::command]
pub fn include_path(state: State<'_, Mutex<FileSorterState>>, path: String) -> Result<(), String> {
    let mut data = state.lock().unwrap();
    data.excluded_paths.remove(&path);
    Ok(())
}

// ---- Manual groups ----

#[tauri::command]
pub fn add_manual_group(
    state: State<'_, Mutex<FileSorterState>>,
    name: String,
) -> Result<(), String> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err("Group name cannot be empty".into());
    }
    let mut data = state.lock().unwrap();
    if !data.manual_group_names.iter().any(|n| n == trimmed) {
        data.manual_group_names.push(trimmed.to_string());
    }
    Ok(())
}

#[tauri::command]
pub fn add_manual_groups(
    state: State<'_, Mutex<FileSorterState>>,
    names: Vec<String>,
) -> Result<(), String> {
    let mut data = state.lock().unwrap();
    for name in names {
        let trimmed = name.trim().to_string();
        if trimmed.is_empty() {
            continue;
        }
        if !data.manual_group_names.iter().any(|n| n == &trimmed) {
            data.manual_group_names.push(trimmed);
        }
    }
    Ok(())
}

#[tauri::command]
pub fn remove_manual_group(
    state: State<'_, Mutex<FileSorterState>>,
    name: String,
) -> Result<(), String> {
    let mut data = state.lock().unwrap();
    data.manual_group_names.retain(|n| n != &name);
    Ok(())
}

// ---- Forced targets ----

#[tauri::command]
pub fn set_forced_target(
    state: State<'_, Mutex<FileSorterState>>,
    path: String,
    destination: String,
) -> Result<(), String> {
    let mut data = state.lock().unwrap();
    data.forced_targets.insert(path, destination);
    Ok(())
}

#[tauri::command]
pub fn rename_target_folder(
    app: AppHandle,
    state: State<'_, Mutex<FileSorterState>>,
    old_path: String,
    new_name: String,
) -> Result<(), String> {
    let trimmed = new_name.trim();
    if trimmed.is_empty() {
        return Err("Folder name cannot be empty".into());
    }

    let old = PathBuf::from(&old_path);
    let parent = old.parent().ok_or("Invalid folder path")?;
    let new_path = parent.join(trimmed).to_string_lossy().to_string();

    // Only let the new name attract other similar files if self-learning is
    // explicitly enabled, otherwise a rename should affect only the files
    // that were already in this folder.
    let auto_group_similar = get_app_settings(app)
        .map(|s| s.file_sorter.auto_group_similar)
        .unwrap_or(false);

    let mut data = state.lock().unwrap();

    let affected: Vec<String> = data
        .preview
        .iter()
        .filter(|op| op.destination_folder == old_path)
        .map(|op| op.source_path.clone())
        .collect();

    for src in affected {
        data.forced_targets.insert(src, new_path.clone());
    }

    if auto_group_similar && !data.manual_group_names.iter().any(|n| n == trimmed) {
        data.manual_group_names.push(trimmed.to_string());
    }

    Ok(())
}

#[tauri::command]
pub async fn force_target(
    app: AppHandle,
    state: State<'_, Mutex<FileSorterState>>,
    path: String,
) -> Result<Option<String>, String> {
    use tauri_plugin_dialog::DialogExt;

    {
        let mut data = state.lock().unwrap();
        if data.forced_targets.contains_key(&path) {
            data.forced_targets.remove(&path);
            emit_log(&app, &format!("Forced target reset for: {}", path));
            return Ok(Some(String::new()));
        }
    } // mutex released before blocking dialog

    let app_for_dialog = app.clone();

    let picked = tauri::async_runtime::spawn_blocking(move || {
        app_for_dialog.dialog().file().blocking_pick_folder()
    })
    .await
    .map_err(|e| e.to_string())?;

    let Some(folder) = picked else {
        return Ok(None); // user cancelled
    };

    let path_str = folder.to_string();

    let mut data = state.lock().unwrap();
    data.forced_targets.insert(path.clone(), path_str.clone());

    emit_log(
        &app,
        &format!("Forced target set for {}: {}", path, path_str),
    );

    Ok(Some(path_str))
}

// ---- Reveal in file manager ----

/// Opens the system file manager with `path` selected (or its folder on Linux,
/// where file managers have no common "select this file" option).
#[tauri::command]
pub fn reveal_in_explorer(path: String) -> Result<(), String> {
    let path = std::path::Path::new(&path);

    if !path.exists() {
        return Err("File does not exist".into());
    }

    // Explorer: `/select,` highlights the file inside its folder.
    #[cfg(target_os = "windows")]
    {
        std::process::Command::new("explorer")
            .arg("/select,")
            .arg(path)
            .spawn()
            .map_err(|e| e.to_string())?;
    }

    // Finder: `-R` reveals the file in its folder.
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .arg("-R")
            .arg(path)
            .spawn()
            .map_err(|e| e.to_string())?;
    }

    // Try the common file managers in order; the first that starts wins.
    #[cfg(target_os = "linux")]
    {
        let parent = path.parent().ok_or("Cannot get parent folder")?;
        let fm_commands = ["xdg-open", "nautilus", "dolphin", "thunar"];
        let mut opened = false;
        for cmd in fm_commands {
            if std::process::Command::new(cmd).arg(parent).spawn().is_ok() {
                opened = true;
                break;
            }
        }
        if !opened {
            return Err("No file manager found to reveal file".into());
        }
    }

    Ok(())
}
