//! Reads the quick launch settings file written by the PowerToys app.
//!
//! Called by `menu.rs` on every right click. The file is read fresh each time (no caching)
//! so changes made in the app show up in Explorer immediately, with no restart of Explorer.
//! The file is small, so the cost is negligible.

use std::path::PathBuf;

use crate::matching::Config;

/// Location of `%APPDATA%\eu.laby.powertoys\quicklaunch.json`, the same folder the Tauri
/// app uses for its data. `None` if `APPDATA` is not set.
fn config_path() -> Option<PathBuf> {
    let appdata = std::env::var_os("APPDATA")?;
    Some(
        PathBuf::from(appdata)
            .join("eu.laby.powertoys")
            .join("quicklaunch.json"),
    )
}

/// Loads and parses the config. Returns `None` if the file is missing or invalid, in which
/// case the caller simply shows no menu.
///
/// Some Windows tools write JSON with a UTF-8 byte order mark (U+FEFF) at the start, which
/// `serde_json` rejects, so it is trimmed first.
pub fn read_config() -> Option<Config> {
    let text = std::fs::read_to_string(config_path()?).ok()?;
    serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()
}
