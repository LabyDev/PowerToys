//! The randomiser's weighting: how likely each candidate file is to be picked next.
//!
//! Used by `pick.rs` (the real pick) and `commands.rs` (`get_file_scores`, which
//! shows the same numbers in the stats window). Reference explainer with graphs:
//! `docs/plans/randomiser-algorithm.html`.
//!
//! # How a pick works
//!
//! Every candidate gets a weight, and one file is drawn at random with probability
//! proportional to its weight (a weighted lottery). The weight is a product of
//! independent factors, so each one can be understood on its own:
//!
//! ```text
//! weight = order bias * memory * bookmark * path weight
//!          * coverage * colour streak * folder streak * folder balance
//! ```
//!
//! 1. Order bias: at low randomness, files just after the last pick get a big
//!    boost, so the list is roughly walked in order. It fades fast
//!    (`(1 - r)^6`) and is gone at full randomness. Without a last pick it is off.
//! 2. Memory: files picked recently are down weighted, the more recently the
//!    harder. Strength grows with randomness (0.5 at r=0 up to 1.0 at r=1).
//! 3. Bookmark: the user's colour preference (e.g. red 3x, global vs local).
//! 4. Path weight: per folder multiplier (0.1x to 5x). A preset weight beats a
//!    global one for the same folder.
//! 5. Coverage: files picked less than average get a boost, `sqrt((avg+1)/(n+1))`,
//!    so everything gets its turn over time.
//! 6. Colour streak: avoids repeating the same bookmark colour as the last picks
//!    (x0.4 if the very last pick matched, x0.7 if any of the last 3 did).
//! 7. Folder streak: the same idea for the folder group. Strength s (setting, 0 to 1,
//!    default 0.5) gives `1 - s` if the last pick was in the group and `1 - 0.4 s` if
//!    any of the recent ones were (0.5 and 0.8 by default). Eased off for folders with
//!    a path weight above 1, because the user asked for those. A group is the parent
//!    folder, or the first folder under the saved root when top level grouping is on.
//!    Both streak factors are off at full randomness (r = 1).
//! 8. Folder balance: `(1 / n) ^ b` where n is the candidates in the file's group and
//!    b the balance setting (0 to 1, default 0 = off). At b = 1 every group gets the
//!    same total chance, so a huge folder cannot drown a small one.
//!
//! On top of the factors there is a hard rule: the last pick and the most recent
//! `clamp(window / 5, 3, 20)` picks get weight 0, as long as other files remain.
//!
//! # Recency window
//!
//! The memory factor only looks back `clamp(sqrt(n) * 4, 15, 200)` picks, where n is
//! the number of candidates: 50 files remember 28 picks, 1000 files 126, and 10000
//! files cap at 200. Big libraries need a longer memory, but not an endless one.
//!
//! # Pick count decay
//!
//! Coverage needs pick counts, but counts that only ever grow would punish old
//! favourites forever. After as many picks as there are candidates, every count is
//! halved (`register_pick`), so history fades.

use super::folder_group::{folder_balance_factors, folder_streak_factor, FolderGrouper};
use super::paths::{combined_path_weight, file_path_string};
use crate::models::settings::AppSettings;
use crate::models::{AppStateData, FileEntry, HistoryEntry};
use std::collections::{HashMap, HashSet};

/// Per candidate numbers behind a pick. Each vector is indexed like the candidate
/// slice passed in. Kept separate so the stats window and the pick diagnostics can
/// show every factor, not just the final weight.
pub(super) struct CandidateFactors {
    pub recency_window: usize,
    /// Final sampling weight per candidate (hard-blocked recent picks are 0.0).
    pub weights: Vec<f64>,
    pub order_scores: Vec<f64>,
    pub memory_factors: Vec<f64>,
    pub bookmark_factors: Vec<f64>,
    pub coverage_factors: Vec<f64>,
    pub color_streak_factors: Vec<f64>,
    pub folder_streak_factors: Vec<f64>,
    pub folder_balance_factors: Vec<f64>,
}

/// How many recent picks the memory penalty looks back over.
/// Scales with library size but caps so it doesn't dominate huge libraries.
/// `clamp(sqrt(n) * 4, 15, 200)`: 50 files gives 28, 1000 gives 126, 10000 gives 200.
pub(super) fn recency_window_for(candidate_count: usize) -> usize {
    ((candidate_count as f64).sqrt() * 4.0).clamp(15.0, 200.0) as usize
}

/// The user's bookmark colour preference as a multiplier for one file.
fn compute_bookmark_factor(file: &FileEntry, settings: &AppSettings) -> f64 {
    let pref = &settings.file_randomiser.bookmark_preference;

    if !pref.enabled {
        return 1.0;
    }

    // No bookmark, or bookmark has no colour: treat as a regular file
    let bookmark = match &file.bookmark {
        Some(b) if b.color.is_some() => b,
        _ => return 1.0,
    };

    let key = bookmark.color.as_ref().unwrap().to_uppercase();

    match pref.colors.iter().find(|(k, _)| k.to_uppercase() == key) {
        Some((_, entry)) => {
            let w = if bookmark.is_global {
                entry.global
            } else {
                entry.local
            };
            // Never let a misconfigured weight completely zero out a file
            w.max(0.0001)
        }
        None => 1.0,
    }
}

/// Records a pick and halves every count once as many picks as candidate files
/// have happened since the last decay, so old picks stop dominating coverage.
pub(super) fn register_pick(
    counts: &mut HashMap<u64, u32>,
    picks_since_decay: &mut u32,
    id: u64,
    candidate_count: usize,
) {
    *counts.entry(id).or_insert(0) += 1;
    *picks_since_decay += 1;

    if *picks_since_decay as usize >= candidate_count {
        counts.values_mut().for_each(|c| *c /= 2);
        counts.retain(|_, c| *c > 0);
        *picks_since_decay = 0;
    }
}

/// Bookmark colour (upper case) and folder group of a file, used for streak checks.
fn streak_meta(file: &FileEntry, grouper: &FolderGrouper) -> (Option<String>, Option<String>) {
    let color = file
        .bookmark
        .as_ref()
        .and_then(|b| b.color.clone())
        .map(|c| c.to_uppercase());

    (color, grouper.key(file))
}

/// Colour streak penalty: x0.4 if the last pick had this colour, x0.7 if any of
/// the last few did, otherwise 1.0.
fn color_streak_factor(
    file_color: &Option<String>,
    recent: &[(Option<String>, Option<String>)],
) -> f64 {
    let mut factor = 1.0_f64;

    if let Some(fc) = file_color {
        if let Some((prev_c, _)) = recent.first() {
            if prev_c.as_deref() == Some(fc.as_str()) {
                factor = 0.4;
            }
        }
        if factor >= 1.0
            && recent
                .iter()
                .any(|(c, _)| c.as_deref() == Some(fc.as_str()))
        {
            factor = 0.7;
        }
    }

    factor
}

/// Computes the weight of every candidate, plus the individual factors.
///
/// `candidates` is `(index in data.files, file)` for every non excluded file.
/// `r` is the randomness slider as 0.0 to 1.0 (0 = follow the list order,
/// 1 = nearly pure weighted random).
pub(super) fn compute_candidate_factors(
    data: &AppStateData,
    candidates: &[(usize, &FileEntry)],
    settings: &AppSettings,
    r: f64,
) -> CandidateFactors {
    let len = candidates.len();

    // ---- Shared inputs ----
    // No last pick (or it is not a candidate): order bias is off for everyone.
    let last_index = candidates
        .iter()
        .position(|(_, f)| Some(f.id) == data.last_picked_id);

    let recency_window = recency_window_for(len);

    // Order bias curve. Drops very steeply so mid randomness doesn't visibly favour
    // the next file in order. r=0 gives 1.0, r=0.5 gives ~0.016, r=1 gives 0.0.
    let order_influence = (1.0 - r).powf(6.0);

    // Memory penalty strength. Saturating curve: more randomness means more
    // anti repeat, and it stays meaningful at r=1 so "full random" never collapses
    // into pure weighted uniform (which would show visible streaks).
    // r=0 gives 0.5 (floored), r=0.5 gives 0.75, r=1 gives 1.0.
    let memory_influence = (1.0 - (1.0 - r).powi(2)).max(0.5);

    // ---- Folder grouping ----
    let fr = &settings.file_randomiser;
    let grouper = FolderGrouper::new(&data.paths, fr.folder_group_by_top_folder);
    let streak_strength = fr.folder_streak_strength.min(100) as f64 / 100.0;
    let balance = fr.folder_balance.min(100) as f64 / 100.0;
    let candidate_keys: Vec<Option<String>> =
        candidates.iter().map(|(_, f)| grouper.key(f)).collect();
    let balance_factors = folder_balance_factors(&candidate_keys, balance);

    // ---- Streak inputs ----
    // Colour and folder of the last 3 opened files (by openedAt). Files matching
    // them get a soft penalty so picks feel less clustered. Off at r = 1.0, where
    // the user explicitly asked for raw weighted sampling.
    let streaks_enabled = r < 1.0;
    let recent_streak_meta: Vec<(Option<String>, Option<String>)> = if streaks_enabled {
        let mut hist: Vec<&HistoryEntry> = data.history.iter().collect();
        hist.sort_by_key(|h| h.opened_at);
        hist.iter()
            .rev()
            .take(3)
            .filter_map(|h| data.files.iter().find(|f| f.id == h.id))
            .map(|f| streak_meta(f, &grouper))
            .collect()
    } else {
        Vec::new()
    };
    let recent_folders: Vec<Option<String>> =
        recent_streak_meta.iter().map(|(_, f)| f.clone()).collect();

    // ---- Coverage input: average picks per candidate ----
    let total_picks: u32 = candidates
        .iter()
        .map(|(_, f)| data.pick_counts.get(&f.id).copied().unwrap_or(0))
        .sum();
    let avg_picks = total_picks as f64 / len as f64;

    // ---- Per candidate factors ----
    let mut order_scores = Vec::with_capacity(len);
    let mut memory_factors = Vec::with_capacity(len);
    let mut bookmark_factors = Vec::with_capacity(len);
    let mut coverage_factors = Vec::with_capacity(len);
    let mut color_streak_factors = Vec::with_capacity(len);
    let mut folder_streak_factors = Vec::with_capacity(len);
    let mut folder_balance_out = Vec::with_capacity(len);

    let mut weights: Vec<f64> = candidates
        .iter()
        .enumerate()
        .map(|(i, (idx, file))| {
            // 1. Order bias: a bell curve centred on "the file right after the last pick".
            let order_w = match last_index {
                Some(last_index) => {
                    let fwd_dist = ((*idx + len - last_index) % len) as f64;
                    let sigma = (len as f64 * 0.03).max(1.5);
                    (-((fwd_dist - 1.0).powi(2)) / (2.0 * sigma * sigma)).exp()
                }
                None => 0.0,
            };

            // 2. Memory: 0 for the last pick, rising with the square of how long ago
            // it was picked, 1.0 once outside the window.
            let recency_penalty = if Some(file.id) == data.last_picked_id {
                0.0
            } else if let Some(pos) = data.recency_list.iter().rev().position(|&id| id == file.id) {
                if pos < recency_window {
                    let frac = pos as f64 / recency_window as f64;
                    frac.powf(2.0)
                } else {
                    1.0
                }
            } else {
                1.0
            };
            let memory_factor = 1.0 - memory_influence * (1.0 - recency_penalty);

            // 3. Bookmark preference
            let bookmark_factor = compute_bookmark_factor(file, settings);

            // 4. Path weight (global and preset)
            let path_weight = if settings.file_randomiser.path_weights_enabled {
                combined_path_weight(
                    &file_path_string(&file.path),
                    &settings.file_randomiser.path_weights,
                    &data.preset_path_weights,
                )
            } else {
                1.0
            };

            // 5. Coverage: boost files picked less often than average
            let file_picks = data.pick_counts.get(&file.id).copied().unwrap_or(0) as f64;
            let coverage_factor = ((avg_picks + 1.0) / (file_picks + 1.0)).sqrt();

            // 6 and 7. Streak suppression
            let (color_streak, folder_streak) = if streaks_enabled {
                let (file_color, file_folder) = streak_meta(file, &grouper);
                (
                    color_streak_factor(&file_color, &recent_streak_meta),
                    folder_streak_factor(
                        &file_folder,
                        &recent_folders,
                        path_weight,
                        streak_strength,
                    ),
                )
            } else {
                (1.0, 1.0)
            };

            // 8. Folder balance: precomputed per group above
            let folder_balance = balance_factors[i];

            // ---- Multiply it all together ----
            let base = 1.0 + order_w * order_influence * 10.0;
            order_scores.push(order_w);
            memory_factors.push(memory_factor);
            bookmark_factors.push(bookmark_factor);
            coverage_factors.push(coverage_factor);
            color_streak_factors.push(color_streak);
            folder_streak_factors.push(folder_streak);
            folder_balance_out.push(folder_balance);

            (base
                * memory_factor
                * bookmark_factor
                * path_weight
                * coverage_factor
                * color_streak
                * folder_streak
                * folder_balance)
                .max(1e-9)
        })
        .collect();

    // ---- Hard anti repeat ----
    // Never pick any of the last N picks when alternatives exist.
    // N = clamp(recency_window / 5, 3, 20). For ~450 files the window is 84, so this blocks 16.
    let hard_block_n = (recency_window / 5).clamp(3, 20);
    let blocked: HashSet<u64> = data
        .last_picked_id
        .iter()
        .copied()
        .chain(data.recency_list.iter().rev().take(hard_block_n).copied())
        .collect();
    let blockable = len.saturating_sub(blocked.len());
    if blockable >= 1 {
        for (i, (_, f)) in candidates.iter().enumerate() {
            if blocked.contains(&f.id) {
                weights[i] = 0.0;
            }
        }
    }

    CandidateFactors {
        recency_window,
        weights,
        order_scores,
        memory_factors,
        bookmark_factors,
        coverage_factors,
        color_streak_factors,
        folder_streak_factors,
        folder_balance_factors: folder_balance_out,
    }
}
