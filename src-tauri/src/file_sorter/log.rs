//! Progress logging for the File Sorter console panel in the UI.

use tauri::{AppHandle, Emitter};

/// Sends one line to the frontend, which shows it in the console panel.
/// Failures are ignored on purpose: a missing listener must never break a sort.
pub fn emit_log(app: &AppHandle, message: &str) {
    let _ = app.emit("file_sorter_log", message.to_string());
}
