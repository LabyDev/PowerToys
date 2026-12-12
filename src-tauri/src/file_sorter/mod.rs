//! File Sorter backend: groups similarly named files into folders, moves them
//! and can undo the last sort.
//!
//! Flow: `crawl` lists the folder, `preview` turns that into a plan using
//! `plan` (which scores names with `similarity`), `execute` moves the files
//! and `undo` remembers each batch so it can be reversed.
//!
//! Layout (one responsibility per file):
//! - `commands`   thin `#[tauri::command]` handlers, registered in `lib.rs`
//! - `crawl`      lists the files and folders under the chosen directory
//! - `similarity` name normalising, noise stripping and the Dice score
//! - `plan`       decides the destination folder for every file
//! - `preview`    rebuilds the plan and its statistics for the UI
//! - `execute`    moves files without ever replacing one, per file errors
//! - `undo`       undo stack, best effort restore, `sort_undo.json`
//! - `log`        sends progress lines to the console panel in the UI

pub mod commands;
mod crawl;
mod execute;
mod log;
mod plan;
mod preview;
mod similarity;
mod undo;

#[cfg(test)]
mod tests;

pub use undo::{load_undo_stack, UndoStack};
