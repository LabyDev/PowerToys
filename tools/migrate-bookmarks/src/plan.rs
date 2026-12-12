//! Works out what to change in an app data folder, without writing anything.
//!
//! Two kinds of file hold bookmarks in 3.x:
//! - `presets/*.json`: the preset's own `bookmarks` array; scanned folders are its `paths`.
//! - `store.json` (tauri-plugin-store): `settings.fileRandomiser.globalBookmarks`;
//!   scanned folders are the union of every preset's paths.
//!
//! Because both ids are a function of (size, mtime) only, one shared old to new
//! map built from all folders is exactly as correct as one map per file.

use crate::convert::{bookmark_paths, convert_bookmarks, preset_paths, Counts, IdMap};
use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};

/// The result for one JSON file.
pub struct FilePlan {
    pub path: PathBuf,
    pub counts: Counts,
    /// The rewritten file content, only set when something was converted.
    pub new_text: Option<String>,
}

fn read_json(path: &Path) -> Result<Value, String> {
    let text = fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))
}

/// Mutable access to the global bookmark array inside the store document.
fn global_bookmarks(store: &mut Value) -> Option<&mut Vec<Value>> {
    store
        .pointer_mut("/settings/fileRandomiser/globalBookmarks")?
        .as_array_mut()
}

fn finish(path: PathBuf, doc: &Value, counts: Counts) -> Result<FilePlan, String> {
    let new_text = if counts.converted > 0 {
        let mut text = serde_json::to_string_pretty(doc).map_err(|e| e.to_string())?;
        text.push('\n');
        Some(text)
    } else {
        None
    };
    Ok(FilePlan {
        path,
        counts,
        new_text,
    })
}

/// Plans the conversion of every bookmark-holding file in `dir`.
pub fn plan_data_dir(dir: &Path) -> Result<Vec<FilePlan>, String> {
    // ---- Load presets ----
    let mut presets: Vec<(PathBuf, Value)> = Vec::new();
    if let Ok(entries) = fs::read_dir(dir.join("presets")) {
        let mut files: Vec<PathBuf> = entries
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|ext| ext == "json"))
            .collect();
        files.sort();
        for file in files {
            let doc = read_json(&file)?;
            presets.push((file, doc));
        }
    }

    // ---- Load the store (global bookmarks) ----
    let store_path = dir.join("store.json");
    let mut store = if store_path.is_file() {
        Some(read_json(&store_path)?)
    } else {
        None
    };

    // ---- Build the id map from every folder and bookmark path ----
    let mut map = IdMap::default();
    for (_, doc) in &presets {
        for path in preset_paths(doc) {
            map.add_path(Path::new(&path));
        }
        let own = doc.get("bookmarks").and_then(Value::as_array);
        for path in bookmark_paths(own.map(Vec::as_slice).unwrap_or(&[])) {
            map.add_path(Path::new(&path));
        }
    }
    if let Some(globals) = store.as_mut().and_then(global_bookmarks) {
        for path in bookmark_paths(globals) {
            map.add_path(Path::new(&path));
        }
    }

    // ---- Convert ----
    let mut plans = Vec::new();
    for (path, mut doc) in presets {
        let counts = match doc.get_mut("bookmarks").and_then(Value::as_array_mut) {
            Some(list) => convert_bookmarks(list, &map),
            None => Counts::default(),
        };
        plans.push(finish(path, &doc, counts)?);
    }
    if let Some(mut doc) = store {
        let counts = match global_bookmarks(&mut doc) {
            Some(list) => convert_bookmarks(list, &map),
            None => Counts::default(),
        };
        plans.push(finish(store_path, &doc, counts)?);
    }
    Ok(plans)
}
