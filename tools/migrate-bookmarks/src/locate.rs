//! Finds the app data folder the same way Tauri does for the identifier
//! `eu.laby.powertoys` (see `src-tauri/tauri.conf.json`).
//!
//! Windows: `%APPDATA%\eu.laby.powertoys`. Linux: `$XDG_DATA_HOME` (default
//! `~/.local/share`) for app data, `$XDG_CONFIG_HOME` (default `~/.config`) for
//! app config. Which one the store plugin used is unclear, so both are tried.

use std::env;
use std::path::PathBuf;

const IDENTIFIER: &str = "eu.laby.powertoys";

/// Candidate data folders, most likely first.
fn candidates() -> Vec<PathBuf> {
    let home = env::var_os("HOME").map(PathBuf::from);
    let mut dirs = Vec::new();
    if cfg!(windows) {
        if let Some(appdata) = env::var_os("APPDATA") {
            dirs.push(PathBuf::from(appdata).join(IDENTIFIER));
        }
    } else if cfg!(target_os = "macos") {
        if let Some(home) = home {
            dirs.push(home.join("Library/Application Support").join(IDENTIFIER));
        }
    } else {
        let data = env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .or_else(|| home.as_ref().map(|h| h.join(".local/share")));
        let config = env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .or_else(|| home.as_ref().map(|h| h.join(".config")));
        dirs.extend(data.map(|d| d.join(IDENTIFIER)));
        dirs.extend(config.map(|d| d.join(IDENTIFIER)));
    }
    dirs
}

/// The first candidate that holds `store.json` or a `presets` folder.
pub fn find_data_dir() -> Option<PathBuf> {
    candidates()
        .into_iter()
        .find(|dir| dir.join("store.json").is_file() || dir.join("presets").is_dir())
}
