//! Preset files on disk. A preset (paths + filter rules + bookmarks + path weights)
//! is one JSON file in `<app data>/presets/`.
//!
//! Called from `commands.rs`.

use crate::models::{Bookmark, FilterRule, RandomiserPreset, SavedPath};
use std::collections::HashMap;
use std::path::PathBuf;
use tauri::Manager;
use tauri_plugin_dialog::FilePath;

/// The presets folder, created if it does not exist yet.
pub(super) fn presets_dir(app: &tauri::AppHandle) -> Result<PathBuf, String> {
    let dir = app
        .path()
        .app_data_dir()
        .map_err(|e| e.to_string())?
        .join("presets");

    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;

    Ok(dir)
}

/// Reads every valid preset. Files that fail to parse are skipped, not fatal.
pub(super) fn load_presets(app: &tauri::AppHandle) -> Result<Vec<RandomiserPreset>, String> {
    let dir = presets_dir(app)?;
    let mut presets = Vec::new();

    for entry in std::fs::read_dir(&dir).map_err(|e| e.to_string())? {
        let entry = entry.map_err(|e| e.to_string())?;
        let path = entry.path();

        // Only process .json files
        if path.extension().and_then(|s| s.to_str()) == Some("json") {
            let file_content = std::fs::read_to_string(&path).map_err(|e| e.to_string())?;

            // Try to deserialize; skip invalid files
            if let Ok(preset) = serde_json::from_str::<RandomiserPreset>(&file_content) {
                presets.push(preset);
            } else {
                eprintln!("Skipping invalid preset file: {:?}", path);
            }
        }
    }

    Ok(presets)
}

/// Writes a preset as `<name>.json`, replacing characters that are unsafe in file
/// names with `_`. Saving under an existing name overwrites it.
pub(super) fn write_preset(
    app: &tauri::AppHandle,
    preset: &RandomiserPreset,
) -> Result<(), String> {
    let dir = presets_dir(app)?;

    // Sanitize name for file system (basic)
    let safe_name = preset
        .name
        .replace(|c: char| !c.is_alphanumeric() && c != '-' && c != '_', "_");

    let file_path = dir.join(format!("{}.json", safe_name));
    let json_data = serde_json::to_string_pretty(preset).map_err(|e| e.to_string())?;

    std::fs::write(file_path, json_data).map_err(|e| e.to_string())
}

/// Everything `randomiser_launch` needs to set up the state before crawling.
pub(super) struct LaunchTarget {
    pub paths: Vec<SavedPath>,
    pub filter_rules: Vec<FilterRule>,
    pub path_weights: HashMap<String, f64>,
    pub local_bookmarks: Vec<Bookmark>,
    /// The preset that was loaded, if the launch named one (returned to the frontend).
    pub preset: Option<RandomiserPreset>,
}

/// Resolves a quick launch request: either a preset by name (case insensitive) or a
/// single folder. Errors are stable codes the frontend translates:
/// `preset_not_found` and `path_not_found`.
pub(super) fn resolve_launch_target(
    app: &tauri::AppHandle,
    path: Option<String>,
    preset: Option<String>,
) -> Result<LaunchTarget, String> {
    if let Some(name) = preset {
        let wanted = name.trim().to_lowercase();
        let found = load_presets(app)?
            .into_iter()
            .find(|p| p.name.trim().to_lowercase() == wanted)
            .ok_or_else(|| "preset_not_found".to_string())?;

        return Ok(LaunchTarget {
            paths: found.paths.clone(),
            filter_rules: found.filter_rules.clone(),
            path_weights: found.path_weights.clone(),
            local_bookmarks: found.bookmarks.clone(),
            preset: Some(found),
        });
    }

    if let Some(dir) = path {
        let dir = PathBuf::from(dir);
        if !dir.is_dir() {
            return Err("path_not_found".to_string());
        }

        let name = dir
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("unknown")
            .to_string();
        let saved = SavedPath {
            id: 1,
            name,
            path: FilePath::Path(dir),
        };

        return Ok(LaunchTarget {
            paths: vec![saved],
            filter_rules: Vec::new(),
            path_weights: HashMap::new(),
            local_bookmarks: Vec::new(),
            preset: None,
        });
    }

    Err("path_not_found".to_string())
}
