//! Builds the sort plan: which destination folder every file should move to.
//!
//! Called by `preview::compute_preview`. Nothing here touches the file system
//! beyond reading folder names and checking whether paths exist.

use super::log::emit_log;
use super::similarity::{
    bigram_counts, normalize_for_matching, similarity_from_bigrams, title_case, BigramCounts,
};
use crate::models::{SortOperation, SorterFileEntry};
use rayon::prelude::*;
use regex::Regex;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use tauri::AppHandle;

/// Above this many candidate folders the per file scan runs on the thread pool.
const PARALLEL_SCAN_MIN_FOLDERS: usize = 64;

/// Where a candidate folder came from; decides how the UI labels it.
#[derive(Clone, Copy, PartialEq)]
enum FolderOrigin {
    Existing,
    AutoCreated,
    Manual,
}

/// A candidate destination folder, with its match name's bigram frequency
/// table precomputed once and reused across every file comparison, instead
/// of being rebuilt from scratch on every single file x folder comparison.
struct FolderCandidate {
    path: PathBuf,
    norm: String,
    bigrams: BigramCounts,
    bigram_len: usize,
    exists: bool,
    origin: FolderOrigin,
}

impl FolderCandidate {
    fn new(path: PathBuf, norm: String, exists: bool, origin: FolderOrigin) -> Self {
        let (bigrams, bigram_len) = bigram_counts(&norm);
        Self {
            path,
            norm,
            bigrams,
            bigram_len,
            exists,
            origin,
        }
    }
}

/// Everything about one file that the folder scan needs, computed once per file.
struct FileMatch<'a> {
    norm: &'a str,
    bigrams: &'a BigramCounts,
    bigram_len: usize,
}

/// Best (similarity, folder-name-length, index) match, preferring higher
/// similarity, then longer folder name, then earliest index on an exact tie
/// (matches the sequential scan in `best_folder_index`).
fn is_better(a: (f64, usize, usize), b: (f64, usize, usize)) -> bool {
    if b.0 > a.0 {
        true
    } else if (b.0 - a.0).abs() < f64::EPSILON {
        b.1 > a.1 || (b.1 == a.1 && b.2 < a.2)
    } else {
        false
    }
}

/// Index of the best folder for `file` that scores at least `threshold`.
fn best_folder_index(
    folders: &[FolderCandidate],
    file: &FileMatch,
    threshold: f64,
    substring_match: bool,
) -> Option<usize> {
    // When enabled, a folder name that appears literally inside the
    // filename (>= 3 chars) is treated as a full match rather than
    // relying on the Dice score, which gets diluted by long filenames
    // even when the folder name is an exact substring.
    let sim_to = |folder: &FolderCandidate| {
        if substring_match && folder.norm.chars().count() >= 3 && file.norm.contains(&folder.norm) {
            return 1.0;
        }
        similarity_from_bigrams(
            file.norm,
            file.bigrams,
            file.bigram_len,
            &folder.norm,
            &folder.bigrams,
            folder.bigram_len,
        )
    };

    // Scanning every candidate folder per file is the dominant cost
    // for large, ungrouped directories (folders.len() can approach
    // files.len()). Parallelize the scan itself once it's big enough
    // to be worth the thread-pool overhead.
    if folders.len() > PARALLEL_SCAN_MIN_FOLDERS {
        return folders
            .par_iter()
            .enumerate()
            .map(|(i, folder)| (sim_to(folder), folder.norm.len(), i))
            .filter(|(sim, _, _)| *sim >= threshold)
            .reduce_with(|a, b| if is_better(a, b) { b } else { a })
            .map(|(_, _, i)| i);
    }

    let mut best: Option<(f64, usize, usize)> = None;
    for (i, folder) in folders.iter().enumerate() {
        let sim = sim_to(folder);
        if sim < threshold {
            continue;
        }
        let candidate = (sim, folder.norm.len(), i);
        if best.is_none_or(|b| is_better(b, candidate)) {
            best = Some(candidate);
        }
    }
    best.map(|(_, _, i)| i)
}

/// Settings for one planning run, grouped so `build_sort_plan` stays readable.
pub struct PlanInput<'a> {
    pub root: &'a str,
    pub files: &'a [SorterFileEntry],
    pub similarity_threshold: u8,
    pub excluded_paths: &'a HashSet<String>,
    pub forced_targets: &'a HashMap<String, String>,
    pub manual_group_names: &'a [String],
    pub noise_regex: &'a Regex,
    pub case_sensitive: bool,
    pub auto_group_similar: bool,
    pub substring_match: bool,
}

/// Decides a destination folder for every file directly inside `root`.
///
/// Files in subfolders are left alone (the sorter only organises the top level).
/// A file with no folder above the threshold gets a new folder named after it,
/// and that new folder becomes a candidate for the files that follow.
pub fn build_sort_plan(input: &PlanInput, app: Option<&AppHandle>) -> Vec<SortOperation> {
    let root_path = Path::new(input.root);
    let threshold = input.similarity_threshold as f64 / 100.0;
    let noise_regex = input.noise_regex;
    let case_sensitive = input.case_sensitive;

    // ---- Existing folders ----
    let mut folders: Vec<FolderCandidate> = std::fs::read_dir(root_path)
        .map(|rd| {
            rd.filter_map(|e| e.ok())
                .map(|e| e.path())
                .filter(|p| p.is_dir())
                .map(|p| {
                    let norm = normalize_for_matching(
                        &p.file_name().unwrap_or_default().to_string_lossy(),
                        noise_regex,
                        case_sensitive,
                    );
                    FolderCandidate::new(p, norm, true, FolderOrigin::Existing)
                })
                .collect()
        })
        .unwrap_or_default();

    // ---- Manual groups ----
    // Seed manual/declared group candidates so they participate in matching
    // from the start, even if the folder doesn't exist on disk yet.
    for name in input.manual_group_names {
        let norm = normalize_for_matching(name, noise_regex, case_sensitive);
        let path = root_path.join(name);
        let exists = path.exists();
        folders.push(FolderCandidate::new(
            path,
            norm,
            exists,
            FolderOrigin::Manual,
        ));
    }

    // ---- Self learning from forced targets ----
    // When a file is explicitly forced/dragged into a folder, seed a match
    // candidate for that destination using the *forced file's* own normalized
    // name (not the destination folder's literal name) so other similarly
    // named files can find their way there too, even when the destination is
    // an arbitrarily named or pre-existing folder whose own name wouldn't
    // otherwise match them.
    if input.auto_group_similar {
        let mut seen: HashSet<(String, String)> = HashSet::new();
        for (src_path, dest) in input.forced_targets {
            let Some(file) = input.files.iter().find(|f| &f.path == src_path) else {
                continue;
            };
            let norm = normalize_for_matching(&file.name, noise_regex, case_sensitive);
            if !seen.insert((dest.clone(), norm.clone())) {
                continue;
            }
            let path = PathBuf::from(dest);
            let exists = path.exists();
            folders.push(FolderCandidate::new(
                path,
                norm,
                exists,
                FolderOrigin::Manual,
            ));
        }
    }

    // ---- Per file destination ----
    let mut plan = Vec::new();
    let total_files = input.files.iter().filter(|f| !f.is_dir).count();
    let mut processed = 0usize;

    for file in input.files.iter().filter(|f| !f.is_dir) {
        if input.excluded_paths.contains(&file.path) {
            continue; // skip excluded files
        }

        let file_path = Path::new(&file.path);
        if file_path.parent() != Some(root_path) {
            continue;
        }

        let file_norm = normalize_for_matching(&file.name, noise_regex, case_sensitive);
        // Computed once per file and reused across every folder comparison
        // below, instead of being rebuilt on every single comparison.
        let (file_bigrams, file_bigram_len) = bigram_counts(&file_norm);

        let (destination_folder, is_new_folder, is_manual_group) =
            if let Some(forced) = input.forced_targets.get(&file.path) {
                let forced_path = PathBuf::from(forced);
                let is_new = !forced_path.exists();
                (forced_path, is_new, false)
            } else {
                let file_match = FileMatch {
                    norm: &file_norm,
                    bigrams: &file_bigrams,
                    bigram_len: file_bigram_len,
                };

                match best_folder_index(&folders, &file_match, threshold, input.substring_match) {
                    Some(i) => {
                        let folder = &folders[i];
                        (
                            folder.path.clone(),
                            !folder.exists,
                            folder.origin == FolderOrigin::Manual,
                        )
                    }
                    None => {
                        let display_name = title_case(&file_norm);
                        let new_folder = root_path.join(&display_name);
                        folders.push(FolderCandidate::new(
                            new_folder.clone(),
                            file_norm.clone(),
                            false,
                            FolderOrigin::AutoCreated,
                        ));
                        (new_folder, true, false)
                    }
                }
            };

        processed += 1;
        if let Some(app) = app {
            if processed.is_multiple_of(500) || processed == total_files {
                emit_log(app, &format!("Planned {}/{} files", processed, total_files));
            }
        }

        plan.push(SortOperation {
            file_name: file.name.clone(),
            source_path: file.path.clone(),
            destination_folder: destination_folder.to_string_lossy().to_string(),
            reason: "Dice Match".into(),
            is_new_folder,
            is_manual_group,
        });
    }

    if let Some(app) = app {
        emit_log(
            app,
            &format!("Planning complete: {} files planned", plan.len()),
        );
    }

    plan
}
