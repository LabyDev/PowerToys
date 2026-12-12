//! Moves files according to a sort plan, and the move primitives undo reuses.
//!
//! Rule that shapes everything here: a move must never silently overwrite an
//! existing file. Name clashes get a `name (n).ext` suffix, and one failing
//! file is reported but does not stop the rest of the batch.

use super::crawl::crawl_directory;
use super::log::emit_log;
use super::undo::{persist_undo, UndoStack};
use crate::models::{FileSorterState, MoveRecord, SortHistoryRecord, SortOperation, SortStats};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use tauri::{AppHandle, Manager};

// ---- Running a sort ----

/// Executes the current preview, records the moves for undo and refreshes state.
///
/// Lock order everywhere: sorter state first, then undo stack. Taking them in
/// the same order in every function is what prevents a deadlock between two
/// commands that need both.
pub fn run_sort(app: &AppHandle) -> Result<(), String> {
    let state = app.state::<Mutex<FileSorterState>>();
    let undo_stack = app.state::<UndoStack>();
    let mut data = state.lock().unwrap();

    if data.preview.is_empty() {
        return Err("No sort plan available".into());
    }

    emit_log(app, "Executing sort plan");

    let (moves, error) = execute_sort_plan(&data.preview, Some(app));

    // ---- Remember the batch so it can be undone ----
    if !moves.is_empty() {
        let mut stack = undo_stack.0.lock().unwrap();
        stack.push(SortHistoryRecord {
            timestamp: chrono::Utc::now().to_rfc3339(),
            original_path: data.current_path.clone().unwrap_or_default(),
            moves: moves
                .into_iter()
                .map(|(from, to)| MoveRecord { from, to })
                .collect(),
        });
        persist_undo(app, &stack);
        data.has_restore_point = true;
    }

    // ---- Reset the view ----
    // Always re-crawl and drop the stale plan, even on failure, so a retry
    // is computed against what's actually on disk instead of re-attempting
    // files that already moved successfully before the failure.
    if let Some(root) = &data.current_path {
        data.files = crawl_directory(root, app)?;
    }

    data.preview.clear();
    data.stats = SortStats {
        files_to_move: 0,
        folders_to_create: 0,
        total_size_to_move: 0,
        total_folders_affected: 0,
    };

    if let Some(err) = error {
        return Err(err);
    }

    emit_log(app, "Sorting complete");
    Ok(())
}

// ---- Executing a plan ----

/// First free path for `file_name` inside `folder`: the plain name, or
/// `name (1).ext`, `name (2).ext`... when something already uses it.
fn free_destination(folder: &str, file_name: &str) -> PathBuf {
    let mut dest_path = PathBuf::from(folder).join(file_name);

    if dest_path.exists() {
        let stem = dest_path
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .to_string();
        let ext = dest_path
            .extension()
            .unwrap_or_default()
            .to_string_lossy()
            .to_string();
        let mut count = 1;

        while dest_path.exists() {
            let new_name = if ext.is_empty() {
                format!("{} ({})", stem, count)
            } else {
                format!("{} ({}).{}", stem, count, ext)
            };
            dest_path = PathBuf::from(folder).join(new_name);
            count += 1;
        }
    }

    dest_path
}

/// Moves every file in `plan`. Returns the (from, to) pairs that succeeded and,
/// if any file failed, one combined error message.
///
/// Per file errors are collected instead of aborting: a locked file or a
/// cross drive move must not leave the rest of the batch undone.
fn execute_sort_plan(
    plan: &[SortOperation],
    app: Option<&AppHandle>,
) -> (Vec<(String, String)>, Option<String>) {
    let mut moves = Vec::new();
    let mut failures: Vec<String> = Vec::new();

    for op in plan {
        // ---- Destination folder ----
        if let Err(e) = std::fs::create_dir_all(&op.destination_folder) {
            let msg = format!("Failed to create folder {}: {}", op.destination_folder, e);
            if let Some(app) = app {
                emit_log(app, &msg);
            }
            failures.push(msg);
            continue;
        }

        // ---- Collision free name ----
        let dest_path = free_destination(&op.destination_folder, &op.file_name);
        let dest_str = dest_path.to_string_lossy().to_string();

        if let Some(app) = app {
            emit_log(
                app,
                &format!("Moving {} -> {}...", op.source_path, dest_str),
            );
        }

        // ---- Move ----
        if let Err(e) = move_no_replace(Path::new(&op.source_path), &dest_path) {
            let msg = format!("Failed to move {}: {}", op.source_path, e);
            if let Some(app) = app {
                emit_log(app, &msg);
            }
            failures.push(msg);
            continue;
        }

        if let Some(app) = app {
            emit_log(app, &format!("Moved {} -> {}", op.source_path, dest_str));
        }

        moves.push((op.source_path.clone(), dest_str));
    }

    let error = if failures.is_empty() {
        None
    } else {
        Some(format!(
            "{} file(s) could not be moved: {}",
            failures.len(),
            failures.join("; ")
        ))
    };

    (moves, error)
}

// ---- Move primitives ----

/// `name.ext` -> `name (n).ext` (n == 0 returns the path unchanged).
pub fn numbered_path(original: &Path, n: u32) -> PathBuf {
    if n == 0 {
        return original.to_path_buf();
    }

    let stem = original
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_default();
    let name = match original.extension() {
        Some(ext) => format!("{} ({}).{}", stem, n, ext.to_string_lossy()),
        None => format!("{} ({})", stem, n),
    };

    original.with_file_name(name)
}

/// Moves a file without ever replacing an existing one.
///
/// Windows: `MoveFileExW` replaces an existing target only when the
/// `MOVEFILE_REPLACE_EXISTING` flag is passed. We leave it out, so a clash
/// fails with "already exists" instead of silently destroying the other file.
/// `MOVEFILE_COPY_ALLOWED` lets the move cross drives (it copies, then deletes).
/// <https://learn.microsoft.com/windows/win32/api/winbase/nf-winbase-movefileexw>
#[cfg(windows)]
pub fn move_no_replace(from: &Path, to: &Path) -> std::io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use windows::core::PCWSTR;
    use windows::Win32::Storage::FileSystem::{MoveFileExW, MOVEFILE_COPY_ALLOWED};

    // Win32 wants UTF-16 strings that end with a 0 terminator.
    let wide = |p: &Path| -> Vec<u16> { p.as_os_str().encode_wide().chain(Some(0)).collect() };
    let (from_w, to_w) = (wide(from), wide(to));

    // SAFETY: both pointers come from `Vec<u16>` values that are zero terminated
    // and stay alive until the call returns; MoveFileExW only reads them.
    unsafe {
        MoveFileExW(
            PCWSTR(from_w.as_ptr()),
            PCWSTR(to_w.as_ptr()),
            MOVEFILE_COPY_ALLOWED,
        )
    }
    .map_err(|_| std::io::Error::last_os_error())
}

/// Moves a file without ever replacing an existing one.
///
/// Unlike Windows there is no single "do not replace" flag for `rename`, so we
/// check first. There is a tiny window between the check and the rename; that is
/// acceptable for a single user desktop tool.
#[cfg(not(windows))]
pub fn move_no_replace(from: &Path, to: &Path) -> std::io::Result<()> {
    if to.exists() {
        return Err(std::io::ErrorKind::AlreadyExists.into());
    }

    match std::fs::rename(from, to) {
        // Cross-device move: copy then remove the source
        Err(e) if e.kind() == std::io::ErrorKind::CrossesDevices => {
            std::fs::copy(from, to)?;
            if let Err(e) = std::fs::remove_file(from) {
                let _ = std::fs::remove_file(to);
                return Err(e);
            }
            Ok(())
        }
        other => other,
    }
}

/// Restores `current` to `original`, or to `name (n).ext` with the lowest free n
/// if the original name is taken. Returns the final destination.
pub fn move_without_replace(current: &str, original: &str) -> std::io::Result<PathBuf> {
    let original = Path::new(original);

    for n in 0..10_000 {
        let dest = numbered_path(original, n);
        match move_no_replace(Path::new(current), &dest) {
            Ok(()) => return Ok(dest),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    }

    Err(std::io::ErrorKind::AlreadyExists.into())
}
