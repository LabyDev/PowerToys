use crate::models::{FileSorterState, SortOperation, SortStats, SorterFileEntry};
use crate::setting_commands::get_app_settings;
use rayon::prelude::*;
use regex::Regex;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use ignore::WalkBuilder;
use tauri::{AppHandle, Emitter, State};

pub struct UndoStack(pub Mutex<Vec<Vec<(String, String)>>>);

/* ===============================
   Commands: state & directory
================================ */

#[tauri::command]
pub fn get_sorter_state(state: State<'_, Mutex<FileSorterState>>) -> FileSorterState {
    state.lock().unwrap().clone()
}

#[tauri::command]
pub async fn select_sort_directory(
    app: AppHandle,
    state: State<'_, Mutex<FileSorterState>>,
) -> Result<Option<String>, String> {
    use tauri_plugin_dialog::DialogExt;

    let app_for_dialog = app.clone();

    let picked = tauri::async_runtime::spawn_blocking(move || {
        app_for_dialog.dialog().file().blocking_pick_folder()
    })
    .await
    .map_err(|e| e.to_string())?;

    let Some(folder) = picked else {
        return Ok(None); // user cancelled
    };

    let path_str = folder.to_string();

    let mut data = state.lock().unwrap();
    data.current_path = Some(path_str.clone());

    emit_log(&app, &format!("Directory selected: {}", path_str));

    Ok(Some(path_str))
}

/* ===============================
   Crawl directory
================================ */

#[tauri::command]
pub fn crawl_sort_directory(path: String, app: AppHandle) -> Result<Vec<SorterFileEntry>, String> {
    emit_log(&app, &format!("Crawling directory: {}", path));

    let mut entries = Vec::new();
    let walker = WalkBuilder::new(&path)
        .hidden(false)
        .git_ignore(false)
        .git_global(false)
        .git_exclude(false)
        .ignore(false)
        .parents(false)
        .build();

    for entry in walker {
        let entry = entry.map_err(|e| e.to_string())?;
        let p = entry.path();
        if p == Path::new(&path) {
            continue;
        }
        let size = entry.metadata().map(|m| m.len()).unwrap_or(0);
        entries.push(SorterFileEntry {
            path: p.to_string_lossy().to_string(),
            name: p
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default(),
            is_dir: p.is_dir(),
            size,
            noise_ranges: Vec::new(),
        });

        if entries.len().is_multiple_of(500) {
            emit_log(&app, &format!("Crawled {} entries...", entries.len()));
        }
    }

    emit_log(&app, &format!("Found {} entries", entries.len()));
    Ok(entries)
}

/* ===============================
   Logic Helpers
================================ */

#[derive(Clone, Copy, PartialEq)]
enum FolderOrigin {
    Existing,
    AutoCreated,
    Manual,
}

fn normalize_name(name: &str, case_sensitive: bool) -> String {
    let stem = Path::new(name)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or(name)
        .trim();
    if case_sensitive {
        stem.to_string()
    } else {
        stem.to_lowercase()
    }
}

/// Builds a combined regex from user-configurable noise-pattern fragments.
/// Invalid fragments are skipped individually rather than failing the whole match.
fn build_noise_regex(patterns: &[String]) -> Regex {
    let combined = patterns
        .iter()
        .filter(|p| Regex::new(p).is_ok())
        .cloned()
        .collect::<Vec<_>>()
        .join("|");
    if combined.is_empty() {
        return Regex::new(r"$^").unwrap(); // matches nothing
    }
    Regex::new(&combined).unwrap_or_else(|_| Regex::new(r"$^").unwrap())
}

fn strip_noise_patterns(s: &str, noise_regex: &Regex) -> String {
    let stripped = noise_regex.replace_all(s, " ");
    stripped
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .trim()
        .to_string()
}

/// Name used purely for similarity comparison (noise patterns stripped).
fn normalize_for_matching(name: &str, noise_regex: &Regex, case_sensitive: bool) -> String {
    strip_noise_patterns(&normalize_name(name, case_sensitive), noise_regex)
}

/// Byte ranges within `name` (relative to its file stem, which is a prefix of
/// `name` when an extension is present) that match the noise regex — used to
/// subtly highlight detected noise in the UI without altering the displayed name.
fn detect_noise_ranges(name: &str, noise_regex: &Regex) -> Vec<(usize, usize)> {
    let stem = Path::new(name)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or(name);
    noise_regex
        .find_iter(stem)
        .map(|m| (m.start(), m.end()))
        .collect()
}

fn title_case(s: &str) -> String {
    s.split_whitespace()
        .map(|word| {
            let mut chars = word.chars();
            match chars.next() {
                Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Character-pair frequency table for a normalized name, e.g. "cat" ->
/// {('c','a'): 1, ('a','t'): 1}, plus the total bigram count. Computed once
/// per name (file or folder) and reused across every similarity comparison
/// involving it, instead of rebuilding it on every single comparison.
type BigramCounts = HashMap<(char, char), i32>;

fn bigram_counts(s: &str) -> (BigramCounts, usize) {
    let chars: Vec<char> = s.chars().collect();
    if chars.len() < 2 {
        return (HashMap::new(), 0);
    }
    let mut counts: BigramCounts = HashMap::new();
    for w in chars.windows(2) {
        *counts.entry((w[0], w[1])).or_insert(0) += 1;
    }
    let len = chars.len() - 1;
    (counts, len)
}

/// Dice Coefficient over precomputed character-bigram frequency tables:
/// (2 * intersection) / (total bigrams). Using bigrams (rather than raw
/// characters) is what makes this discriminating — comparing single
/// characters lets unrelated strings score deceptively high just from
/// sharing common letters and spaces.
fn similarity_from_bigrams(
    norm1: &str,
    counts1: &BigramCounts,
    len1: usize,
    norm2: &str,
    counts2: &BigramCounts,
    len2: usize,
) -> f64 {
    if norm1 == norm2 {
        return 1.0;
    }
    if len1 == 0 || len2 == 0 {
        return 0.0;
    }

    let (smaller, larger) = if len1 <= len2 {
        (counts1, counts2)
    } else {
        (counts2, counts1)
    };

    let mut intersection = 0;
    for (bigram, count) in smaller {
        if let Some(other_count) = larger.get(bigram) {
            intersection += (*count).min(*other_count);
        }
    }

    (2.0 * intersection as f64) / (len1 + len2) as f64
}

/* ===============================
   Build sort plan
================================ */

/// A candidate destination folder, with its match name's bigram frequency
/// table precomputed once and reused across every file comparison, instead
/// of being rebuilt from scratch on every single file×folder comparison.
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

#[allow(clippy::too_many_arguments)]
fn build_sort_plan(
    root: &str,
    files: &[SorterFileEntry],
    similarity_threshold: u8,
    excluded_paths: &HashSet<String>,
    forced_targets: &HashMap<String, String>,
    manual_group_names: &[String],
    noise_regex: &Regex,
    case_sensitive: bool,
    auto_group_similar: bool,
    substring_match: bool,
    app: Option<&AppHandle>,
) -> Vec<SortOperation> {
    let root_path = Path::new(root);
    let threshold = similarity_threshold as f64 / 100.0;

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

    // Seed manual/declared group candidates so they participate in matching
    // from the start, even if the folder doesn't exist on disk yet.
    for name in manual_group_names {
        let norm = normalize_for_matching(name, noise_regex, case_sensitive);
        let path = root_path.join(name);
        let exists = path.exists();
        folders.push(FolderCandidate::new(path, norm, exists, FolderOrigin::Manual));
    }

    // Self-learning: when a file is explicitly forced/dragged into a folder,
    // seed a match candidate for that destination using the *forced file's*
    // own normalized name (not the destination folder's literal name) so
    // other similarly-named files can find their way there too, even when
    // the destination is an arbitrarily-named or pre-existing folder whose
    // own name wouldn't otherwise match them.
    if auto_group_similar {
        let mut seen: HashSet<(String, String)> = HashSet::new();
        for (src_path, dest) in forced_targets {
            let Some(file) = files.iter().find(|f| &f.path == src_path) else {
                continue;
            };
            let norm = normalize_for_matching(&file.name, noise_regex, case_sensitive);
            if !seen.insert((dest.clone(), norm.clone())) {
                continue;
            }
            let path = PathBuf::from(dest);
            let exists = path.exists();
            folders.push(FolderCandidate::new(path, norm, exists, FolderOrigin::Manual));
        }
    }

    let mut plan = Vec::new();
    let total_files = files.iter().filter(|f| !f.is_dir).count();
    let mut processed = 0usize;

    for file in files.iter().filter(|f| !f.is_dir) {
        if excluded_paths.contains(&file.path) {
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

        // Determine destination folder
        let (destination_folder, is_new_folder, is_manual_group) =
            if let Some(forced) = forced_targets.get(&file.path) {
                let forced_path = PathBuf::from(forced);
                let is_new = !forced_path.exists();
                (forced_path, is_new, false)
            } else {
                // Best (similarity, folder-name-length, index) match, preferring
                // higher similarity, then longer folder name, then earliest
                // index on an exact tie (matches the sequential scan below).
                let is_better = |a: (f64, usize, usize), b: (f64, usize, usize)| -> bool {
                    if b.0 > a.0 {
                        true
                    } else if (b.0 - a.0).abs() < f64::EPSILON {
                        b.1 > a.1 || (b.1 == a.1 && b.2 < a.2)
                    } else {
                        false
                    }
                };

                // When enabled, a folder name that appears literally inside the
                // filename (>= 3 chars) is treated as a full match rather than
                // relying on the Dice score, which gets diluted by long filenames
                // even when the folder name is an exact substring.
                let sim_to = |folder: &FolderCandidate| {
                    if substring_match
                        && folder.norm.chars().count() >= 3
                        && file_norm.contains(&folder.norm)
                    {
                        return 1.0;
                    }
                    similarity_from_bigrams(
                        &file_norm,
                        &file_bigrams,
                        file_bigram_len,
                        &folder.norm,
                        &folder.bigrams,
                        folder.bigram_len,
                    )
                };

                // Scanning every candidate folder per file is the dominant cost
                // for large, ungrouped directories (folders.len() can approach
                // files.len()). Parallelize the scan itself once it's big enough
                // to be worth the thread-pool overhead.
                let best_index = if folders.len() > 64 {
                    folders
                        .par_iter()
                        .enumerate()
                        .map(|(i, folder)| (sim_to(folder), folder.norm.len(), i))
                        .filter(|(sim, _, _)| *sim >= threshold)
                        .reduce_with(|a, b| if is_better(a, b) { b } else { a })
                        .map(|(_, _, i)| i)
                } else {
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
                };

                if let Some(i) = best_index {
                    let folder = &folders[i];
                    (folder.path.clone(), !folder.exists, folder.origin == FolderOrigin::Manual)
                } else {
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

/* ===============================
   Execute plan (with Collision Protection)
================================ */

fn execute_sort_plan(
    plan: &[SortOperation],
    app: Option<&AppHandle>,
) -> (Vec<(String, String)>, Option<String>) {
    let mut moves = Vec::new();

    for op in plan {
        if let Err(e) = std::fs::create_dir_all(&op.destination_folder) {
            let msg = format!("Failed to create folder {}: {}", op.destination_folder, e);
            if let Some(app) = app {
                emit_log(app, &msg);
            }
            return (moves, Some(msg));
        }

        let mut dest_path = PathBuf::from(&op.destination_folder).join(&op.file_name);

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
                dest_path = PathBuf::from(&op.destination_folder).join(new_name);
                count += 1;
            }
        }

        let dest_str = dest_path.to_string_lossy().to_string();

        if let Some(app) = app {
            emit_log(app, &format!("Moving {} -> {}...", op.source_path, dest_str));
        }

        if let Err(e) = std::fs::rename(&op.source_path, &dest_path) {
            let msg = format!("Failed to move {}: {}", op.source_path, e);
            if let Some(app) = app {
                emit_log(app, &msg);
            }
            return (moves, Some(msg));
        }

        if let Some(app) = app {
            emit_log(app, &format!("Moved {} -> {}", op.source_path, dest_str));
        }

        moves.push((op.source_path.clone(), dest_str));
    }

    (moves, None)
}

/* ===============================
   Commands: UI Interfacing
================================ */

/// Rebuilds `data.preview`/`data.stats` from `data.files` as-is (no crawl).
fn compute_preview(data: &mut FileSorterState, root: &str, app: &AppHandle) -> Result<(), String> {
    let settings = get_app_settings(app.clone())?;
    let noise_regex = build_noise_regex(&settings.file_sorter.noise_patterns);
    let case_sensitive = settings.file_sorter.case_sensitive;

    // Detect noise ranges per file for subtle highlighting in the UI
    for file in data.files.iter_mut().filter(|f| !f.is_dir) {
        file.noise_ranges = detect_noise_ranges(&file.name, &noise_regex);
    }

    // Build the sort plan
    data.preview = build_sort_plan(
        root,
        &data.files,
        data.similarity_threshold,
        &data.excluded_paths,
        &data.forced_targets,
        &data.manual_group_names,
        &noise_regex,
        case_sensitive,
        settings.file_sorter.auto_group_similar,
        settings.file_sorter.substring_match,
        Some(app),
    );

    // Folders to create (existing logic)
    let folders_to_create = data
        .preview
        .iter()
        .filter(|op| op.is_new_folder)
        .map(|op| &op.destination_folder)
        .collect::<HashSet<_>>()
        .len();

    // Total size to move: sum of all files in the preview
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

    // Total folders affected: unique target folders in preview
    let total_folders_affected = data
        .preview
        .iter()
        .map(|op| op.destination_folder.clone())
        .collect::<HashSet<_>>()
        .len();

    // Update stats
    data.stats = SortStats {
        files_to_move: data.preview.len(),
        folders_to_create,
        total_size_to_move,
        total_folders_affected,
    };

    Ok(())
}

#[tauri::command]
pub fn get_sort_preview(
    state: State<'_, Mutex<FileSorterState>>,
    app: AppHandle,
) -> Result<FileSorterState, String> {
    let mut data = state.lock().unwrap();

    let root = match &data.current_path {
        Some(p) => p.clone(),
        None => return Err("No folder selected".into()),
    };

    data.files = crawl_sort_directory(root.clone(), app.clone())?;
    compute_preview(&mut data, &root, &app)?;

    Ok(data.clone())
}

/// Rebuilds the sort plan without re-crawling the filesystem. Use for UI
/// changes that don't affect the file listing (manual groups, noise
/// patterns, case sensitivity, similarity threshold, exclude/force-target).
#[tauri::command]
pub fn replan_sort(
    state: State<'_, Mutex<FileSorterState>>,
    app: AppHandle,
) -> Result<FileSorterState, String> {
    let mut data = state.lock().unwrap();

    let root = match &data.current_path {
        Some(p) => p.clone(),
        None => return Err("No folder selected".into()),
    };

    compute_preview(&mut data, &root, &app)?;

    Ok(data.clone())
}

#[tauri::command]
pub fn sort_files(
    state: State<'_, Mutex<FileSorterState>>,
    undo_stack: State<'_, UndoStack>,
    app: AppHandle,
) -> Result<(), String> {
    let mut data = state.lock().unwrap();

    if data.preview.is_empty() {
        return Err("No sort plan available".into());
    }

    emit_log(&app, "Executing sort plan");

    let (moves, error) = execute_sort_plan(&data.preview, Some(&app));

    if !moves.is_empty() {
        undo_stack.0.lock().unwrap().push(moves);
        data.has_restore_point = true;
    }

    // Always re-crawl and drop the stale plan, even on failure, so a retry
    // is computed against what's actually on disk instead of re-attempting
    // files that already moved successfully before the failure.
    if let Some(root) = &data.current_path {
        data.files = crawl_sort_directory(root.clone(), app.clone())?;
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

    emit_log(&app, "Sorting complete");
    Ok(())
}

#[tauri::command]
pub fn restore_last_sort(
    state: State<'_, Mutex<FileSorterState>>,
    undo_stack: State<'_, UndoStack>,
    app: AppHandle,
) -> Result<(), String> {
    let mut stack = undo_stack.0.lock().unwrap();

    let Some(last_moves) = stack.pop() else {
        return Ok(());
    };

    emit_log(&app, "Restoring last sort");

    let mut affected_dirs = HashSet::new();

    for (original, current) in &last_moves {
        if let Some(parent) = Path::new(current).parent() {
            affected_dirs.insert(parent.to_path_buf());
        }

        std::fs::rename(current, original).map_err(|e| format!("Restore failed: {}", e))?;
        emit_log(&app, &format!("Restored {} -> {}", current, original));
    }

    let mut dirs: Vec<_> = affected_dirs.into_iter().collect();
    dirs.sort_by_key(|d| std::cmp::Reverse(d.components().count()));

    for dir in dirs {
        if dir
            .read_dir()
            .map(|mut i| i.next().is_none())
            .unwrap_or(false)
        {
            if std::fs::remove_dir(&dir).is_ok() {
                emit_log(
                    &app,
                    &format!("Removed empty folder {}", dir.to_string_lossy()),
                );
            }
        }
    }

    let mut data = state.lock().unwrap();
    data.has_restore_point = !stack.is_empty();

    if let Some(root) = &data.current_path {
        data.files = crawl_sort_directory(root.clone(), app.clone())?;
    }

    Ok(())
}

#[tauri::command]
pub fn set_similarity_threshold(state: State<'_, Mutex<FileSorterState>>, threshold: u8) {
    let mut data = state.lock().unwrap();
    data.similarity_threshold = threshold;
}

fn emit_log(app: &AppHandle, message: &str) {
    let _ = app.emit("file_sorter_log", message.to_string());
}

#[tauri::command]
pub fn exclude_path(state: State<'_, Mutex<FileSorterState>>, path: String) -> Result<(), String> {
    let mut data = state.lock().unwrap();
    data.excluded_paths.insert(path);
    Ok(())
}

#[tauri::command]
pub fn include_path(state: State<'_, Mutex<FileSorterState>>, path: String) -> Result<(), String> {
    let mut data = state.lock().unwrap();
    data.excluded_paths.remove(&path);
    Ok(())
}

#[tauri::command]
pub fn add_manual_group(
    state: State<'_, Mutex<FileSorterState>>,
    name: String,
) -> Result<(), String> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err("Group name cannot be empty".into());
    }
    let mut data = state.lock().unwrap();
    if !data
        .manual_group_names
        .iter()
        .any(|n| n == trimmed)
    {
        data.manual_group_names.push(trimmed.to_string());
    }
    Ok(())
}

#[tauri::command]
pub fn add_manual_groups(
    state: State<'_, Mutex<FileSorterState>>,
    names: Vec<String>,
) -> Result<(), String> {
    let mut data = state.lock().unwrap();
    for name in names {
        let trimmed = name.trim().to_string();
        if trimmed.is_empty() {
            continue;
        }
        if !data.manual_group_names.iter().any(|n| n == &trimmed) {
            data.manual_group_names.push(trimmed);
        }
    }
    Ok(())
}

#[tauri::command]
pub fn remove_manual_group(
    state: State<'_, Mutex<FileSorterState>>,
    name: String,
) -> Result<(), String> {
    let mut data = state.lock().unwrap();
    data.manual_group_names.retain(|n| n != &name);
    Ok(())
}

#[tauri::command]
pub fn set_forced_target(
    state: State<'_, Mutex<FileSorterState>>,
    path: String,
    destination: String,
) -> Result<(), String> {
    let mut data = state.lock().unwrap();
    data.forced_targets.insert(path, destination);
    Ok(())
}

#[tauri::command]
pub fn rename_target_folder(
    app: AppHandle,
    state: State<'_, Mutex<FileSorterState>>,
    old_path: String,
    new_name: String,
) -> Result<(), String> {
    let trimmed = new_name.trim();
    if trimmed.is_empty() {
        return Err("Folder name cannot be empty".into());
    }

    let old = PathBuf::from(&old_path);
    let parent = old.parent().ok_or("Invalid folder path")?;
    let new_path = parent.join(trimmed).to_string_lossy().to_string();

    // Only let the new name attract other similar files if self-learning is
    // explicitly enabled — otherwise a rename should affect only the files
    // that were already in this folder.
    let auto_group_similar = get_app_settings(app)
        .map(|s| s.file_sorter.auto_group_similar)
        .unwrap_or(false);

    let mut data = state.lock().unwrap();

    let affected: Vec<String> = data
        .preview
        .iter()
        .filter(|op| op.destination_folder == old_path)
        .map(|op| op.source_path.clone())
        .collect();

    for src in affected {
        data.forced_targets.insert(src, new_path.clone());
    }

    if auto_group_similar && !data.manual_group_names.iter().any(|n| n == trimmed) {
        data.manual_group_names.push(trimmed.to_string());
    }

    Ok(())
}

#[tauri::command]
pub async fn force_target(
    app: AppHandle,
    state: State<'_, Mutex<FileSorterState>>,
    path: String,
) -> Result<Option<String>, String> {
    use tauri_plugin_dialog::DialogExt;

    {
        let mut data = state.lock().unwrap();
        if data.forced_targets.contains_key(&path) {
            data.forced_targets.remove(&path);
            emit_log(&app, &format!("Forced target reset for: {}", path));
            return Ok(Some(String::new()));
        }
    } // mutex released before blocking dialog

    let app_for_dialog = app.clone();

    let picked = tauri::async_runtime::spawn_blocking(move || {
        app_for_dialog.dialog().file().blocking_pick_folder()
    })
    .await
    .map_err(|e| e.to_string())?;

    let Some(folder) = picked else {
        return Ok(None); // user cancelled
    };

    let path_str = folder.to_string();

    let mut data = state.lock().unwrap();
    data.forced_targets.insert(path.clone(), path_str.clone());

    emit_log(
        &app,
        &format!("Forced target set for {}: {}", path, path_str),
    );

    Ok(Some(path_str))
}

#[tauri::command]
pub fn reveal_in_explorer(path: String) -> Result<(), String> {
    let path = std::path::Path::new(&path);

    if !path.exists() {
        return Err("File does not exist".into());
    }

    #[cfg(target_os = "windows")]
    {
        std::process::Command::new("explorer")
            .arg("/select,")
            .arg(path)
            .spawn()
            .map_err(|e| e.to_string())?;
    }

    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .arg("-R")
            .arg(path)
            .spawn()
            .map_err(|e| e.to_string())?;
    }

    #[cfg(target_os = "linux")]
    {
        let parent = path.parent().ok_or("Cannot get parent folder")?;
        let fm_commands = ["xdg-open", "nautilus", "dolphin", "thunar"];
        let mut opened = false;
        for cmd in fm_commands {
            if std::process::Command::new(cmd).arg(parent).spawn().is_ok() {
                opened = true;
                break;
            }
        }
        if !opened {
            return Err("No file manager found to reveal file".into());
        }
    }

    Ok(())
}
