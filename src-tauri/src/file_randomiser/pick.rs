//! Picking a file: runs the weighted draw from `picker.rs`, updates the state that
//! the next pick depends on, then opens the file.
//!
//! Called from `commands.rs` (`pick_random_file`) and the launch flow.

use super::opener::open_file_entry;
use super::picker::{compute_candidate_factors, register_pick, CandidateFactors};
use crate::models::settings::AppSettings;
use crate::models::{AppStateData, FileEntry, PickDiagnostics};
use crate::setting_commands::get_app_settings;
use rand::distr::weighted::WeightedIndex;
use rand::prelude::*;
use std::sync::Mutex;

/// Summarises the weights and the chosen file's factors for the stats window.
fn build_diagnostics(
    data: &AppStateData,
    candidates: &[(usize, &FileEntry)],
    settings: &AppSettings,
    factors: &CandidateFactors,
    chosen: usize,
) -> PickDiagnostics {
    let weights = &factors.weights;
    let recency_window = factors.recency_window;
    let file = candidates[chosen].1;

    let mean = |v: &[f64]| {
        if v.is_empty() {
            0.0
        } else {
            v.iter().sum::<f64>() / v.len() as f64
        }
    };

    // ---- Weight spread ----
    let mut sorted = weights.clone();
    sorted.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let median = if sorted.is_empty() {
        0.0
    } else if sorted.len().is_multiple_of(2) {
        (sorted[sorted.len() / 2 - 1] + sorted[sorted.len() / 2]) / 2.0
    } else {
        sorted[sorted.len() / 2]
    };
    let weight_min = weights.iter().cloned().fold(f64::INFINITY, f64::min);
    let weight_max = weights.iter().cloned().fold(f64::NEG_INFINITY, f64::max);

    // ---- Bookmarked vs plain files ----
    let bookmarked_weights: Vec<f64> = candidates
        .iter()
        .zip(weights.iter())
        .filter(|((_, f), _)| f.bookmark.as_ref().and_then(|b| b.color.as_ref()).is_some())
        .map(|(_, w)| *w)
        .collect();
    let unbookmarked_weights: Vec<f64> = candidates
        .iter()
        .zip(weights.iter())
        .filter(|((_, f), _)| f.bookmark.as_ref().and_then(|b| b.color.as_ref()).is_none())
        .map(|(_, w)| *w)
        .collect();

    // ---- How many files the memory penalty touched ----
    let recency_penalised = candidates
        .iter()
        .filter(|(_, f)| {
            Some(f.id) == data.last_picked_id
                || data
                    .recency_list
                    .iter()
                    .rev()
                    .position(|&id| id == f.id)
                    .map(|pos| pos < recency_window)
                    .unwrap_or(false)
        })
        .count();

    PickDiagnostics {
        randomness_level: settings.file_randomiser.randomness_level,
        candidates: candidates.len() as u32,
        bookmark_pref_enabled: settings.file_randomiser.bookmark_preference.enabled,
        recency_window: recency_window as u32,
        recency_penalised: recency_penalised as u32,
        weight_min,
        weight_max,
        weight_mean: mean(weights),
        weight_median: median,
        bookmarked_count: bookmarked_weights.len() as u32,
        bookmarked_mean: mean(&bookmarked_weights),
        unbookmarked_count: unbookmarked_weights.len() as u32,
        unbookmarked_mean: mean(&unbookmarked_weights),
        chosen_weight: weights[chosen],
        chosen_order_score: factors.order_scores[chosen],
        chosen_memory_factor: factors.memory_factors[chosen],
        chosen_color_streak_factor: factors.color_streak_factors[chosen],
        chosen_folder_streak_factor: factors.folder_streak_factors[chosen],
        chosen_folder_balance_factor: factors.folder_balance_factors[chosen],
        chosen_bookmark_color: file.bookmark.as_ref().and_then(|b| b.color.clone()),
        chosen_bookmark_global: file.bookmark.as_ref().map(|b| b.is_global).unwrap_or(false),
    }
}

/// Picks one non excluded file by weight, remembers the pick and opens the file.
/// Returns `None` when there is nothing to pick from.
pub(super) fn pick_and_open(
    app: tauri::AppHandle,
    app_data: &Mutex<AppStateData>,
) -> Option<FileEntry> {
    let settings = get_app_settings(app.clone()).ok()?;
    let randomness_level = settings.file_randomiser.randomness_level;

    let r = (randomness_level as f64 / 100.0).clamp(0.0, 1.0);
    let mut rng = rand::rng();

    let mut data = app_data.lock().unwrap();

    // ---- Candidates: every file not excluded by a filter rule ----
    let candidates: Vec<(usize, &FileEntry)> = data
        .files
        .iter()
        .enumerate()
        .filter(|(_, f)| !f.excluded)
        .collect();

    if candidates.is_empty() {
        return None;
    }

    // ---- Weighted draw ----
    let len = candidates.len();
    let factors = compute_candidate_factors(&data, &candidates, &settings, r);
    let recency_window = factors.recency_window;

    let dist = WeightedIndex::new(&factors.weights).ok()?;
    let chosen = dist.sample(&mut rng);
    let file = candidates[chosen].1.clone();

    let diagnostics = build_diagnostics(&data, &candidates, &settings, &factors, chosen);

    // ---- Update state for the next pick ----
    data.last_picked_id = Some(file.id);
    {
        let d = &mut *data;
        register_pick(&mut d.pick_counts, &mut d.picks_since_decay, file.id, len);
    }

    // Recency list: push to the back, trim the front. Keeps a bit more than the
    // window so the window can shrink without losing history.
    data.recency_list.push(file.id);

    let max_recency_len = recency_window + 10;
    if data.recency_list.len() > max_recency_len {
        let drain_count = data.recency_list.len() - max_recency_len;
        data.recency_list.drain(0..drain_count);
    }

    // Release the lock before opening: opening re-locks the state to save history.
    drop(data);

    // ---- Open ----
    open_file_entry(&app, &file, Some(diagnostics), false);

    Some(file)
}
