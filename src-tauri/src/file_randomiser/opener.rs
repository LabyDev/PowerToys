//! Opening files in the system default app, optionally waiting until the app closes.
//!
//! Used by `pick.rs` (after a pick) and `commands.rs` (open by id). Waiting is what
//! powers "process tracking": when the viewer closes, the frontend gets a
//! `file-closed` event and can auto-advance to the next file.
//!
//! Each OS has its own `open_and_wait`. Linux cannot wait, so tracking is off there.

use super::paths::file_path_string;
use super::stats::save_persisted_stats;
use crate::models::{AppStateData, FileEntry, HistoryEntry, PickDiagnostics};
use crate::setting_commands::get_app_settings;
use chrono::Utc;
use std::sync::Mutex;
use tauri::{Emitter, Manager};
use tauri_plugin_dialog::FilePath;

/// Opens `path` with the default app on Windows and, if `wait` is set, blocks until
/// that app's process exits.
///
/// This replaces `cmd /C start /WAIT "" path`. That command ends up calling the same
/// `ShellExecuteEx` + wait internally, but it flashed a console window and ran the
/// path through cmd's parser (so `&`, `^` and `%` in names broke it). Calling the
/// Shell API directly avoids both.
///
/// `ShellExecuteEx` asks the Windows Shell to do what double clicking the file in
/// Explorer would do: look up the file type's default program and start it.
/// Docs: https://learn.microsoft.com/windows/win32/api/shellapi/nf-shellapi-shellexecuteexw
///
/// Caveat: `hProcess` is null when the Shell hands the file to an app that is
/// already running (single instance players, the UWP Photos app, browsers). There
/// is then no process to wait for, so tracking ends immediately, same as before.
#[cfg(target_os = "windows")]
fn open_and_wait(path: &str, wait: bool, focus: bool) -> std::io::Result<()> {
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Com::{
        CoInitializeEx, CoUninitialize, COINIT, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE,
    };
    use windows::Win32::System::Threading::{WaitForSingleObject, INFINITE};
    use windows::Win32::UI::Shell::{
        ShellExecuteExW, SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW,
    };

    // ---- Initialise COM on this thread ----
    // COM is Windows' object system. Some shell file handlers (the "verbs" behind
    // opening a file) are COM objects, so the Shell docs require the calling thread
    // to have COM initialised before ShellExecuteEx. Our worker thread is brand new
    // and has not done that. We only call CoUninitialize if init succeeded, because
    // every successful CoInitializeEx must be paired with one CoUninitialize.
    // SAFETY: called with no reserved pointer and valid flags, on a thread we own.
    let com_ready = unsafe {
        CoInitializeEx(
            None,
            COINIT(COINIT_APARTMENTTHREADED.0 | COINIT_DISABLE_OLE1DDE.0),
        )
    }
    .is_ok();

    // ---- Describe what to open ----
    // The Shell wants a NUL terminated UTF-16 string.
    let file_wide: Vec<u16> = path.encode_utf16().chain(std::iter::once(0)).collect();

    // SAFETY: SHELLEXECUTEINFOW is a plain C struct for which all zero bytes is a
    // valid "empty" value; we fill in the fields we need right below.
    let mut sei: SHELLEXECUTEINFOW = unsafe { std::mem::zeroed() };
    sei.cbSize = std::mem::size_of::<SHELLEXECUTEINFOW>() as u32;
    // NOCLOSEPROCESS: give us the process handle so we can wait on it.
    // NOASYNC: finish the launch before returning. Without it the Shell may finish
    // on a helper thread, which breaks if this short lived thread exits first.
    sei.fMask = SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC;
    sei.lpFile = PCWSTR(file_wide.as_ptr());
    sei.nShow = 1; // SW_SHOWNORMAL

    // ---- Launch ----
    // SAFETY: `sei` is fully initialised, and `file_wide` outlives the call.
    let launched = unsafe { ShellExecuteExW(&mut sei) }
        .map_err(|e| std::io::Error::from_raw_os_error(e.code().0 & 0xFFFF));

    // ---- Undo the COM init ----
    // Done before waiting: a single threaded (STA) COM thread is expected to keep
    // processing messages, and the wait below can block for hours. COM is only
    // needed for the launch itself, so we leave it first.
    if com_ready {
        // SAFETY: pairs with the successful CoInitializeEx above on this same thread.
        unsafe { CoUninitialize() };
    }

    // ---- Move the new app's window to the front ----
    // Done before the long wait, only when the setting is on. Does nothing when
    // there is no process handle.
    if focus && launched.is_ok() {
        super::focus::focus_launched_app(sei.hProcess);
    }

    // ---- Wait for the app to close, then release the handle ----
    if launched.is_ok() && !sei.hProcess.0.is_null() {
        // SAFETY: hProcess is a valid process handle returned by the Shell above,
        // and we close it exactly once.
        unsafe {
            if wait {
                WaitForSingleObject(sei.hProcess, INFINITE);
            }
            let _ = CloseHandle(sei.hProcess);
        }
    }

    launched
}

/// macOS: `open -W` waits for the app to quit.
#[cfg(target_os = "macos")]
fn open_and_wait(path: &str, wait: bool, _focus: bool) -> std::io::Result<()> {
    if wait {
        std::process::Command::new("open")
            .args(["-W", path])
            .status()
            .map(|_| ())
    } else {
        std::process::Command::new("open")
            .arg(path)
            .spawn()
            .map(|_| ())
    }
}

/// Linux: `gio open` uses the desktop's default app. It cannot wait for it.
#[cfg(target_os = "linux")]
fn open_and_wait(path: &str, _wait: bool, _focus: bool) -> std::io::Result<()> {
    std::process::Command::new("gio")
        .args(["open", path])
        .spawn()
        .map(|_| ())
}

/// Extensions that run code when opened; the frontend must confirm these first.
fn is_risky_extension(path: &str) -> bool {
    const RISKY: [&str; 9] = [
        "exe", "bat", "cmd", "msi", "lnk", "ps1", "vbs", "scr", "com",
    ];
    std::path::Path::new(path)
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| RISKY.contains(&e.to_lowercase().as_str()))
        .unwrap_or(false)
}

/// Opens a file, records it in the history and (when process tracking is on) emits
/// `file-closed` once the app closes.
///
/// Returns `Err("confirm_required")` for risky extensions unless `force` is set, so
/// the frontend can ask the user first. The open itself runs on its own thread
/// because waiting for the app can take hours.
pub(super) fn open_file_tracked(
    app: tauri::AppHandle,
    path: String,
    id: Option<u64>,
    name: Option<String>,
    diagnostics: Option<PickDiagnostics>,
    force: bool,
) -> Result<(), String> {
    if !force && is_risky_extension(&path) {
        return Err("confirm_required".to_string());
    }

    let _settings = get_app_settings(app.clone())?;
    #[cfg(any(target_os = "windows", target_os = "macos"))]
    let allow_tracking = _settings.file_randomiser.allow_process_tracking;
    #[cfg(target_os = "linux")]
    let allow_tracking = false;
    let focus_opened_app = _settings.file_randomiser.focus_opened_app;

    // ---- Record in history ----
    if let (Some(id), Some(name)) = (id, name) {
        let app_data_lock = app.state::<Mutex<AppStateData>>();
        let mut state = app_data_lock.lock().unwrap();
        state.history.push(HistoryEntry {
            id,
            name,
            path: FilePath::Path(path.clone().into()),
            opened_at: Utc::now(),
            diagnostics,
        });
        save_persisted_stats(&app, &state);
    }

    // ---- Open on a separate thread ----
    let app_clone = app.clone();
    std::thread::spawn(move || {
        let _ = open_and_wait(&path, allow_tracking, focus_opened_app);
        if allow_tracking {
            let _ = app_clone.emit("file-closed", ());
        }
    });

    Ok(())
}

/// Opens a crawled file and tells the frontend about it.
///
/// Emits `file-picked` first so the UI updates straight away, then opens. If the
/// file needs confirmation (risky extension) it emits `open-confirm-required`
/// instead, and the frontend retries with `force` after the user agrees.
pub(super) fn open_file_entry(
    app: &tauri::AppHandle,
    file: &FileEntry,
    diagnostics: Option<PickDiagnostics>,
    force: bool,
) {
    let _ = app.emit("file-picked", ());

    if let Err(e) = open_file_tracked(
        app.clone(),
        file_path_string(&file.path),
        Some(file.id),
        Some(file.name.clone()),
        diagnostics,
        force,
    ) {
        if e == "confirm_required" {
            let _ = app.emit("open-confirm-required", (file.id, file.name.clone()));
        }
    }
}
