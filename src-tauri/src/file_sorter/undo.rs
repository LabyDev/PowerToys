//! Undo for the sorter: an in memory stack of sorted batches, mirrored to
//! `sort_undo.json` in the app data folder so undo survives a restart.
//!
//! Undo is best effort: each file is restored on its own, and any file that
//! cannot be restored is pushed back onto the stack so a later undo can retry it.

use super::crawl::crawl_directory;
use super::execute::move_without_replace;
use super::log::emit_log;
use crate::models::{FileSorterState, MoveRecord, SortHistoryRecord};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use tauri::{AppHandle, Manager};

/// One entry per sort run, newest last. Always locked after the sorter state.
pub struct UndoStack(pub Mutex<Vec<SortHistoryRecord>>);

// ---- Persistence ----

fn undo_file(app: &AppHandle) -> Option<PathBuf> {
    app.path()
        .app_data_dir()
        .ok()
        .map(|d| d.join("sort_undo.json"))
}

/// Writes the undo stack to the app data dir. Called on every push/pop.
pub fn persist_undo(app: &AppHandle, stack: &[SortHistoryRecord]) {
    let Some(path) = undo_file(app) else { return };
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }

    let result = serde_json::to_string_pretty(stack)
        .map_err(|e| e.to_string())
        .and_then(|json| std::fs::write(&path, json).map_err(|e| e.to_string()));

    if let Err(e) = result {
        emit_log(app, &format!("Could not save undo history: {}", e));
    }
}

/// Loads the persisted undo stack at startup and syncs `has_restore_point`.
pub fn load_undo_stack(app: &AppHandle) {
    let records = undo_file(app)
        .and_then(|p| std::fs::read_to_string(p).ok())
        .and_then(|c| serde_json::from_str::<Vec<SortHistoryRecord>>(&c).ok())
        .unwrap_or_default();

    app.state::<Mutex<FileSorterState>>()
        .lock()
        .unwrap()
        .has_restore_point = !records.is_empty();
    *app.state::<UndoStack>().0.lock().unwrap() = records;
}

// ---- Restoring ----

/// Undoes the newest sort batch.
///
/// Why best effort: the batch is popped first, then every file is restored
/// independently. One locked or missing file must not strand the others, so
/// failures are collected and pushed back as a smaller batch for a later retry.
/// Lock order: sorter state first, then undo stack (see `execute::run_sort`).
pub fn run_restore(app: &AppHandle) -> Result<(), String> {
    let state = app.state::<Mutex<FileSorterState>>();
    let undo_stack = app.state::<UndoStack>();
    let mut data = state.lock().unwrap();
    let mut stack = undo_stack.0.lock().unwrap();

    let Some(record) = stack.pop() else {
        return Ok(());
    };
    let last_moves = record.moves.clone();

    emit_log(app, "Restoring last sort");

    // ---- Move files back ----
    let mut affected_dirs = HashSet::new();
    let mut failed: Vec<MoveRecord> = Vec::new();
    let mut errors: Vec<String> = Vec::new();

    for MoveRecord {
        from: original,
        to: current,
    } in &last_moves
    {
        if let Some(parent) = Path::new(current).parent() {
            affected_dirs.insert(parent.to_path_buf());
        }

        match move_without_replace(current, original) {
            Ok(dest) => emit_log(
                app,
                &format!("Restored {} -> {}", current, dest.to_string_lossy()),
            ),
            Err(e) => {
                emit_log(app, &format!("Restore failed for {}: {}", current, e));
                errors.push(format!("{}: {}", current, e));
                failed.push(MoveRecord {
                    from: original.clone(),
                    to: current.clone(),
                });
            }
        }
    }

    // ---- Remove folders the sort left empty ----
    // Deepest folders first, so a parent that only held an empty child goes too.
    let mut dirs: Vec<_> = affected_dirs.into_iter().collect();
    dirs.sort_by_key(|d| std::cmp::Reverse(d.components().count()));

    for dir in dirs {
        if dir
            .read_dir()
            .map(|mut i| i.next().is_none())
            .unwrap_or(false)
            && std::fs::remove_dir(&dir).is_ok()
        {
            emit_log(
                app,
                &format!("Removed empty folder {}", dir.to_string_lossy()),
            );
        }
    }

    // ---- Keep what failed, then refresh ----
    if !failed.is_empty() {
        stack.push(SortHistoryRecord {
            moves: failed,
            ..record
        });
    }
    persist_undo(app, &stack);

    data.has_restore_point = !stack.is_empty();

    if let Some(root) = &data.current_path {
        data.files = crawl_directory(root, app)?;
    }

    if !errors.is_empty() {
        return Err(format!("Restore failed: {}", errors.join("; ")));
    }

    Ok(())
}
