//! Command line launch requests: what the app was asked to do when started.
//!
//! Sources are the Explorer context menu entries and Quick Launch shortcuts,
//! which start `app --action <action> ...`. `lib.rs` parses the arguments twice:
//! at cold start (stored in `LaunchState` until the frontend asks via
//! `get_launch_request`) and in the single instance callback (emitted as a
//! `launch-request` event to the already running window).

use serde::Serialize;
use std::sync::Mutex;

/// Actions the frontend knows how to handle. Anything else is ignored.
const ACTIONS: [&str; 6] = [
    "randomise-folder",
    "pick-folder",
    "open-preset",
    "pick-preset",
    "sort-folder",
    "audit-folder",
];

/// A parsed launch request, sent to the frontend as camelCase JSON.
#[derive(Debug, Serialize, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct LaunchRequest {
    pub action: String,
    pub path: Option<String>,
    pub preset: Option<String>,
}

/// Holds a cold-start request until the frontend fetches it.
pub struct LaunchState(pub Mutex<Option<LaunchRequest>>);

/// Parses `--action <action> [--path <dir>] [--preset <name>] [--then <action>]`.
/// Returns None for anything unknown or invalid so the app just starts normally.
///
/// Called from `lib.rs` for both a cold start and a second launch that the
/// single instance plugin forwards to the running copy. With single instance
/// forwarding, the second process exits and passes its argv to the first, which
/// is why the same parser serves both paths.
pub fn parse_launch_args(args: &[String]) -> Option<LaunchRequest> {
    parse_with(args, explorer_folder)
}

/// Folder of the Explorer window in front. Only meaningful before our own window takes focus.
fn explorer_folder() -> Option<String> {
    #[cfg(windows)]
    return crate::quick_launch::explorer_folder();
    #[cfg(not(windows))]
    None
}

/// The parser itself, with the Explorer lookup injected so tests can fake it.
///
/// `from-explorer` is the context menu on empty folder background: Explorer does
/// not pass the folder, so we ask the foreground Explorer window for it and
/// run the action named by `--then`.
fn parse_with(args: &[String], explorer: impl FnOnce() -> Option<String>) -> Option<LaunchRequest> {
    // ---- Read the flags ----
    // Each flag takes the next argument as its value; unknown flags are skipped.
    let (mut action, mut path, mut preset, mut then) = (None, None, None, None);
    let mut it = args.iter().skip(1); // argv[0] is the executable
    while let Some(arg) = it.next() {
        let slot = match arg.as_str() {
            "--action" => &mut action,
            "--path" => &mut path,
            "--preset" => &mut preset,
            "--then" => &mut then,
            _ => continue,
        };
        *slot = it.next().cloned();
    }

    // ---- Fix the drive root quirk ----
    // Explorer passes a drive root as `"C:\"`. Windows argv parsing treats `\"`
    // as an escaped quote, so the app receives `C:"` instead. Strip the stray
    // quote and put the backslash back so the path is `C:\`.
    let mut path = path.map(|p| {
        let p = p.trim_end_matches('"');
        if p.ends_with(':') {
            format!("{p}\\")
        } else {
            p.to_string()
        }
    });

    // ---- Resolve from-explorer ----
    let mut action = action?;
    if action == "from-explorer" {
        action = then?;
        path = None;
        // Preset actions have no folder, so they skip the Explorer lookup.
        if ACTIONS.contains(&action.as_str()) && !action.ends_with("preset") {
            path = explorer();
        }
    }

    // ---- Validate ----
    if !ACTIONS.contains(&action.as_str()) {
        return None;
    }
    Some(LaunchRequest {
        action,
        path: path.filter(|p| !p.is_empty()),
        preset: preset.filter(|p| !p.is_empty()),
    })
}

/// Hands the cold-start request to the frontend once. `take()` empties the
/// slot so a page reload does not replay the same action.
#[tauri::command]
pub fn get_launch_request(state: tauri::State<'_, LaunchState>) -> Option<LaunchRequest> {
    state.0.lock().unwrap().take()
}

#[cfg(test)]
mod tests;
