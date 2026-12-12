use crate::models::common::hash_from_meta;
use chrono::DateTime;
use ignore::WalkBuilder;
use notify::event::{ModifyKind, RemoveKind, RenameMode};
use notify::{Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::Emitter;
use tauri::Manager;
use tauri_plugin_opener::OpenerExt;

/// Owns a process handle (raw value). Closed exactly once, when the last Arc is dropped,
/// so a handle held by an Arc can never be closed or reused underneath its holder.
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub struct ProcHandle(usize);

#[cfg(target_os = "windows")]
impl ProcHandle {
    fn terminate(&self) {
        use windows::Win32::Foundation::HANDLE;
        use windows::Win32::System::Threading::TerminateProcess;
        unsafe {
            let _ = TerminateProcess(HANDLE(self.0 as *mut std::ffi::c_void), 1);
        }
    }
}

#[cfg(target_os = "windows")]
impl Drop for ProcHandle {
    fn drop(&mut self) {
        use windows::Win32::Foundation::{CloseHandle, HANDLE};
        unsafe {
            let _ = CloseHandle(HANDLE(self.0 as *mut std::ffi::c_void));
        }
    }
}

pub struct TrackedProcessMap(pub Mutex<HashMap<String, Arc<ProcHandle>>>);
pub struct WatcherState(pub Mutex<Option<RecommendedWatcher>>);

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct RenamedPayload {
    from_path: String,
    to_path: String,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct RemovedPayload {
    path: String,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct AuditFileEntry {
    pub id: u64,
    pub name: String,
    pub path: String,
    pub hash: String,
    pub size: u64,
    pub modified_at: Option<String>,
}

#[tauri::command]
pub async fn pick_audit_folder(app: tauri::AppHandle) -> Result<Option<String>, String> {
    use tauri_plugin_dialog::DialogExt;
    let folder =
        tauri::async_runtime::spawn_blocking(move || app.dialog().file().blocking_pick_folder())
            .await
            .map_err(|e| e.to_string())?;

    match folder.and_then(|f| f.as_path().map(|p| p.to_string_lossy().to_string())) {
        Some(path) => open_audit_folder(path).map(Some),
        None => Ok(None),
    }
}

#[tauri::command]
pub fn open_audit_folder(path: String) -> Result<String, String> {
    if !std::path::Path::new(&path).is_dir() {
        return Err("path_not_found".to_string());
    }
    Ok(path)
}

fn is_system_file(path: &std::path::Path) -> bool {
    if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
        if name.starts_with('.') {
            return true;
        }
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if let Ok(meta) = path.metadata() {
            const FILE_ATTRIBUTE_HIDDEN: u32 = 0x2;
            if meta.file_attributes() & FILE_ATTRIBUTE_HIDDEN != 0 {
                return true;
            }
        }
    }
    false
}

#[tauri::command]
pub async fn audit_list_files(path: String) -> Result<Vec<AuditFileEntry>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let mut results = Vec::new();
        let walker = WalkBuilder::new(&path)
            .hidden(false)
            .follow_links(false)
            .filter_entry(|e| !is_system_file(e.path()))
            .build();

        for (id, entry) in walker.flatten().enumerate() {
            let meta = match entry.metadata() {
                Ok(m) => m,
                Err(_) => continue,
            };
            if !meta.is_file() {
                continue;
            }
            let path_str = entry.path().to_string_lossy().to_string();
            let name = entry
                .path()
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("")
                .to_string();
            let hash_str = format!("{:x}", hash_from_meta(&meta));
            let modified_at = meta.modified().ok().map(|t| {
                let dt: DateTime<chrono::Utc> = t.into();
                dt.to_rfc3339()
            });

            results.push(AuditFileEntry {
                id: id as u64,
                name,
                path: path_str,
                hash: hash_str,
                size: meta.len(),
                modified_at,
            });
        }

        results.sort_by_key(|a| a.name.to_lowercase());
        results
    })
    .await
    .map_err(|e| e.to_string())
}

/// Watch the audited folder so external renames/deletes (e.g. a viewer
/// correcting a mismatched extension) are reflected without the user
/// having to hit a stale path first.
#[tauri::command]
pub fn watch_audit_folder(app: tauri::AppHandle, path: String) -> Result<(), String> {
    let state = app.state::<WatcherState>();
    *state.0.lock().unwrap() = None;

    let app_handle = app.clone();
    let pending_rename: Arc<Mutex<Option<(String, Instant)>>> = Arc::new(Mutex::new(None));

    let mut watcher = notify::recommended_watcher(move |res: notify::Result<Event>| {
        let event = match res {
            Ok(e) => e,
            Err(_) => return,
        };
        match event.kind {
            EventKind::Modify(ModifyKind::Name(RenameMode::Both)) if event.paths.len() == 2 => {
                let from_path = event.paths[0].to_string_lossy().to_string();
                let to_path = event.paths[1].to_string_lossy().to_string();
                let _ =
                    app_handle.emit("audit-file-renamed", RenamedPayload { from_path, to_path });
            }
            EventKind::Modify(ModifyKind::Name(RenameMode::From)) => {
                if let Some(p) = event.paths.first() {
                    *pending_rename.lock().unwrap() =
                        Some((p.to_string_lossy().to_string(), Instant::now()));
                }
            }
            EventKind::Modify(ModifyKind::Name(RenameMode::To)) => {
                if let Some(p) = event.paths.first() {
                    let to_path = p.to_string_lossy().to_string();
                    let mut pending = pending_rename.lock().unwrap();
                    if let Some((from_path, at)) = pending.take() {
                        if at.elapsed() < Duration::from_secs(2) {
                            let _ = app_handle
                                .emit("audit-file-renamed", RenamedPayload { from_path, to_path });
                        }
                    }
                }
            }
            EventKind::Remove(RemoveKind::File) | EventKind::Remove(RemoveKind::Any) => {
                for p in &event.paths {
                    let _ = app_handle.emit(
                        "audit-file-removed",
                        RemovedPayload {
                            path: p.to_string_lossy().to_string(),
                        },
                    );
                }
            }
            _ => {}
        }
    })
    .map_err(|e| e.to_string())?;

    watcher
        .watch(std::path::Path::new(&path), RecursiveMode::Recursive)
        .map_err(|e| e.to_string())?;

    *state.0.lock().unwrap() = Some(watcher);
    Ok(())
}

#[tauri::command]
pub fn stop_watching_folder(app: tauri::AppHandle) -> Result<(), String> {
    let state = app.state::<WatcherState>();
    *state.0.lock().unwrap() = None;
    Ok(())
}

#[tauri::command]
#[cfg_attr(not(target_os = "windows"), allow(unused_variables))]
pub fn open_audit_file(app: tauri::AppHandle, path: String, track: bool) -> Result<(), String> {
    if !std::path::Path::new(&path).exists() {
        return Err("file_not_found".to_string());
    }

    #[cfg(target_os = "windows")]
    if track {
        use windows::core::PCWSTR;
        use windows::Win32::Foundation::HANDLE;
        use windows::Win32::System::Threading::{WaitForSingleObject, INFINITE};
        use windows::Win32::UI::Shell::{
            ShellExecuteExW, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW,
        };

        let file_wide: Vec<u16> = path.encode_utf16().chain(std::iter::once(0)).collect();
        let mut sei: SHELLEXECUTEINFOW = unsafe { std::mem::zeroed() };
        sei.cbSize = std::mem::size_of::<SHELLEXECUTEINFOW>() as u32;
        sei.fMask = SEE_MASK_NOCLOSEPROCESS;
        sei.lpFile = PCWSTR(file_wide.as_ptr());
        sei.nShow = 1; // SW_SHOWNORMAL

        let launched = unsafe { ShellExecuteExW(&mut sei).is_ok() && !sei.hProcess.0.is_null() };

        if launched {
            let handle = Arc::new(ProcHandle(sei.hProcess.0 as usize));
            let map = app.state::<TrackedProcessMap>();
            map.0
                .lock()
                .unwrap()
                .insert(path.clone(), Arc::clone(&handle));

            let app_clone = app.clone();
            std::thread::spawn(move || {
                unsafe {
                    WaitForSingleObject(HANDLE(handle.0 as *mut std::ffi::c_void), INFINITE);
                }
                // Clean up the map entry (under whatever path it was renamed to) if the
                // viewer was closed naturally. The handle closes when the last Arc drops.
                let map = app_clone.state::<TrackedProcessMap>();
                map.0
                    .lock()
                    .unwrap()
                    .retain(|_, h| !Arc::ptr_eq(h, &handle));
            });
            return Ok(());
        }
        // Fall through to non-tracked open if ShellExecuteEx didn't give a handle
        // (e.g. file opened in an existing app instance)
    }

    app.opener()
        .open_path(&path, None::<String>)
        .map_err(|e| e.to_string())
}

/// Remove a path from the tracking map without killing the process.
/// Used when stopping the audit — viewer stays open.
#[tauri::command]
pub fn forget_tracked_file(app: tauri::AppHandle, path: String) -> Result<(), String> {
    let map = app.state::<TrackedProcessMap>();
    map.0.lock().unwrap().remove(&path);
    Ok(())
}

/// Re-key a tracked process entry after an external rename, so a later
/// close/kill lookup by the new path still finds the tracked handle.
#[tauri::command]
pub fn rename_tracked_file(
    app: tauri::AppHandle,
    from_path: String,
    to_path: String,
) -> Result<(), String> {
    let map = app.state::<TrackedProcessMap>();
    let mut map = map.0.lock().unwrap();
    if let Some(handle_raw) = map.remove(&from_path) {
        map.insert(to_path, handle_raw);
    }
    Ok(())
}

/// Remove from map and kill the viewer process.
/// Used when navigating — close current file before opening the next.
#[tauri::command]
pub fn close_tracked_file(app: tauri::AppHandle, path: String) -> Result<(), String> {
    let map = app.state::<TrackedProcessMap>();
    // Removed from the map first; the Arc keeps the handle open until we are done with it.
    let handle = map.0.lock().unwrap().remove(&path);
    #[cfg(target_os = "windows")]
    if let Some(handle) = handle {
        handle.terminate();
    }
    #[cfg(not(target_os = "windows"))]
    let _ = handle;
    Ok(())
}

#[tauri::command]
pub async fn delete_to_trash(app: tauri::AppHandle, path: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        if !std::path::Path::new(&path).exists() {
            return Err("file_not_found".to_string());
        }

        #[cfg(target_os = "windows")]
        {
            let map = app.state::<TrackedProcessMap>();
            let handle = map.0.lock().unwrap().remove(&path);
            if let Some(handle) = handle {
                handle.terminate();
                // Wait for file locks to be released after process termination
                std::thread::sleep(std::time::Duration::from_millis(300));
            }
        }
        #[cfg(not(target_os = "windows"))]
        let _ = &app;
        trash::delete(&path).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[cfg(all(test, windows))]
#[path = "fileauditorcommands_tests.rs"]
mod watcher_tests;
