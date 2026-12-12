//! Quick launch backend: puts the user's entries into the OS file manager menus and hotkeys.
//!
//! Called by `setting_commands.rs` (Apply, Remove all, Restart Explorer) and by `lib.rs`
//! (`sync_config` at startup). The platform code is picked at compile time: `windows/` writes
//! an Explorer shell extension plus hotkey shortcuts, `linux/` writes files for Nautilus,
//! Dolphin, Nemo and Thunar. This file holds what both sides share: the entry check, the
//! action lists and the JSON the Windows DLL reads. The long Windows explanation is in
//! `docs/quick-launch-windows.md`.
//!
//! Layout:
//! - `windows/` registry, DLL install, `.lnk` hotkeys, Explorer lookup and restart
//! - `linux/`   one file per file manager plus the shared command quoting
//! - `tests`    pure logic and temp directory round trips (never the real registry or home)

#[cfg(any(target_os = "linux", test))]
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
mod linux;
#[cfg(windows)]
mod windows;

#[cfg(all(test, windows))]
mod tests;

use crate::models::settings::{QuickLaunchApplyResult, QuickLaunchEntry};
use std::path::PathBuf;

/// Actions that open a saved preset instead of a folder.
const PRESET_ACTIONS: [&str; 2] = ["open-preset", "pick-preset"];

/// Actions that need a folder: the clicked one in a file manager, the open one for hotkeys.
const FOLDER_ACTIONS: [&str; 4] = [
    "randomise-folder",
    "pick-folder",
    "sort-folder",
    "audit-folder",
];

fn is_preset_action(action: &str) -> bool {
    PRESET_ACTIONS.contains(&action)
}

/// Rejects entries the app could not run later, so Apply fails loudly instead of writing a
/// menu item that does nothing.
fn check_entry(e: &QuickLaunchEntry) -> Result<(), String> {
    let name = if e.label.trim().is_empty() {
        &e.id
    } else {
        &e.label
    };
    if !is_preset_action(&e.action) && !FOLDER_ACTIONS.contains(&e.action.as_str()) {
        return Err(format!("\"{name}\": unknown action \"{}\"", e.action));
    }
    if is_preset_action(&e.action) && e.preset.as_deref().unwrap_or("").is_empty() {
        return Err(format!("\"{name}\": choose a preset"));
    }
    Ok(())
}

// ---------- config read by the Windows DLL ----------

/// The command line arguments the DLL passes to the app when an entry is clicked.
/// `{path}` is replaced by the DLL with the clicked folder.
#[cfg(windows)]
fn config_args(e: &QuickLaunchEntry) -> Vec<String> {
    let mut args = vec!["--action".to_string(), e.action.clone()];
    if is_preset_action(&e.action) {
        args.extend(["--preset".into(), e.preset.clone().unwrap_or_default()]);
    } else {
        args.extend(["--path".into(), "{path}".into()]);
    }
    args
}

/// The `quicklaunch.json` the shell extension reads on every right-click. Invalid entries are
/// skipped here so a half edited list can never break the menu.
#[cfg(windows)]
fn config_json(exe: &str, entries: &[QuickLaunchEntry]) -> String {
    let entries: Vec<_> = entries
        .iter()
        .filter(|e| check_entry(e).is_ok())
        .map(|e| {
            serde_json::json!({
                "label": e.label,
                "args": config_args(e),
                "showIn": e.show_in,
                "folders": e.folders,
            })
        })
        .collect();
    serde_json::json!({ "exe": exe, "entries": entries }).to_string()
}

// ---------- platform dispatch ----------

/// Writes the entries to the OS. `resource_dir` is where the bundled shell extension DLL lives
/// (Windows only). The result says whether the user must restart Explorer to see the change.
pub fn apply(
    resource_dir: Option<PathBuf>,
    entries: &[QuickLaunchEntry],
) -> Result<QuickLaunchApplyResult, String> {
    #[cfg(windows)]
    return windows::apply(resource_dir, entries);
    #[cfg(target_os = "linux")]
    {
        let _ = resource_dir;
        linux::apply(entries).map(|()| QuickLaunchApplyResult::default())
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        let _ = (resource_dir, entries);
        Ok(QuickLaunchApplyResult::default())
    }
}

/// Undoes everything `apply` wrote.
pub fn remove() -> Result<(), String> {
    #[cfg(windows)]
    return windows::remove();
    #[cfg(target_os = "linux")]
    return linux::remove();
    #[cfg(not(any(windows, target_os = "linux")))]
    Ok(())
}

/// Windows only: rewrites the DLL's config after settings change, without touching the registry.
#[cfg(windows)]
pub fn sync_config(entries: &[QuickLaunchEntry]) -> Result<(), String> {
    windows::sync_config(entries)
}

/// Windows only: the folder of the Explorer window in front (`--action from-explorer`).
#[cfg(windows)]
pub fn explorer_folder() -> Option<String> {
    windows::explorer_folder()
}

/// Windows only: restarts Explorer so it loads the newest shell extension DLL.
pub fn restart_explorer() -> Result<(), String> {
    #[cfg(windows)]
    return windows::restart_explorer();
    #[cfg(not(windows))]
    Err("Only available on Windows".into())
}

/// Linux only: the command to bind to a key in the desktop's keyboard settings.
#[cfg(target_os = "linux")]
pub fn hotkey_command(e: &QuickLaunchEntry) -> Result<String, String> {
    linux::hotkey_command(e)
}
