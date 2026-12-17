//! File Randomiser backend: crawls folders, picks files by weight and opens them.
//!
//! Layout (one responsibility per file):
//! - `commands`  thin `#[tauri::command]` handlers, registered in `lib.rs`
//! - `crawl`     walks folders and builds the file list, restores persisted stats
//! - `filter`    include / exclude rules
//! - `folder_group` folder grouping, streak penalty and balance boost
//! - `folder_dialog` Windows multi folder picker that also shows files
//! - `bookmarks` bookmark lookup and in memory updates
//! - `picker`    the weighting maths (read its docs for how a pick is decided)
//! - `pick`      the weighted draw, state updates and diagnostics
//! - `paths`     path helpers and per folder weights
//! - `opener`    opening files per OS and process tracking
//! - `presets`   preset files on disk and launch target resolution
//! - `stats`     persisted history, pick counts and recency list

mod bookmarks;
pub mod commands;
mod crawl;
mod filter;
#[cfg(windows)]
mod focus;
#[cfg(windows)]
mod folder_dialog;
mod folder_group;
mod opener;
mod paths;
mod pick;
mod picker;
mod presets;
mod stats;

#[cfg(test)]
mod tests;

pub use stats::{prune_history, PathPickCounts};
