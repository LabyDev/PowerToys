//! Rebuilds the sort preview and its statistics for the UI.
//!
//! Called by `get_sort_preview` (after a crawl) and `replan_sort` (no crawl).

use super::plan::{build_sort_plan, PlanInput};
use super::similarity::{build_noise_regex, detect_noise_ranges};
use crate::models::{FileSorterState, SortStats};
use crate::setting_commands::get_app_settings;
use std::collections::HashSet;
use tauri::AppHandle;

/// Rebuilds `data.preview`/`data.stats` from `data.files` as-is (no crawl).
pub fn compute_preview(
    data: &mut FileSorterState,
    root: &str,
    app: &AppHandle,
) -> Result<(), String> {
    let settings = get_app_settings(app.clone())?;
    let noise_regex = build_noise_regex(&settings.file_sorter.noise_patterns);
    let case_sensitive = settings.file_sorter.case_sensitive;

    // ---- Noise highlighting ----
    // Detect noise ranges per file for subtle highlighting in the UI.
    for file in data.files.iter_mut().filter(|f| !f.is_dir) {
        file.noise_ranges = detect_noise_ranges(&file.name, &noise_regex);
    }

    // ---- Plan ----
    let input = PlanInput {
        root,
        files: &data.files,
        similarity_threshold: data.similarity_threshold,
        excluded_paths: &data.excluded_paths,
        forced_targets: &data.forced_targets,
        manual_group_names: &data.manual_group_names,
        noise_regex: &noise_regex,
        case_sensitive,
        auto_group_similar: settings.file_sorter.auto_group_similar,
        substring_match: settings.file_sorter.substring_match,
    };
    data.preview = build_sort_plan(&input, Some(app));

    // ---- Statistics ----
    let folders_to_create = data
        .preview
        .iter()
        .filter(|op| op.is_new_folder)
        .map(|op| &op.destination_folder)
        .collect::<HashSet<_>>()
        .len();

    // Total size to move: sum of all files in the preview.
    let total_size_to_move: u64 = data
        .preview
        .iter()
        .map(|op| {
            data.files
                .iter()
                .find(|f| f.path == op.source_path)
                .map(|f| f.size)
                .unwrap_or(0)
        })
        .sum();

    // Total folders affected: unique target folders in preview.
    let total_folders_affected = data
        .preview
        .iter()
        .map(|op| op.destination_folder.clone())
        .collect::<HashSet<_>>()
        .len();

    data.stats = SortStats {
        files_to_move: data.preview.len(),
        folders_to_create,
        total_size_to_move,
        total_folders_affected,
    };

    Ok(())
}
