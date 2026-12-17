//! Folder variety maths for the picker: which "folder group" a file belongs to, the
//! recent folder penalty (factor 7) and the folder balance boost (factor 8).
//!
//! Used by `picker.rs` only. Kept apart so the weighting file stays readable and
//! the grouping rules can be unit tested on plain strings.

use super::paths::file_path_string;
use crate::models::{FileEntry, SavedPath};
use tauri_plugin_dialog::FilePath;

/// Decides the group key of a file: its immediate parent folder, or (when
/// `by_top_folder` is on) the first folder beneath the root path the user added.
pub(super) struct FolderGrouper {
    /// The user's saved root paths with `/` separators and no trailing slash.
    roots: Vec<String>,
    by_top_folder: bool,
}

impl FolderGrouper {
    pub(super) fn new(saved_paths: &[SavedPath], by_top_folder: bool) -> Self {
        let roots = saved_paths
            .iter()
            .map(|p| normalise(&file_path_string(&p.path)))
            .collect();

        Self {
            roots,
            by_top_folder,
        }
    }

    /// Group key for a file, or `None` for URLs (they have no folder).
    pub(super) fn key(&self, file: &FileEntry) -> Option<String> {
        let path = match &file.path {
            FilePath::Path(p) => p,
            FilePath::Url(_) => return None,
        };

        let parent = path.parent().map(|pp| pp.to_string_lossy().to_string());

        if !self.by_top_folder {
            return parent;
        }

        let full = normalise(&path.to_string_lossy());
        let best_root = self
            .roots
            .iter()
            .filter(|root| full.starts_with(&format!("{root}/")))
            .max_by_key(|root| root.len());

        match best_root {
            Some(root) => Some(top_folder_key(root, &full)),
            // Not under any saved root (for example a single added file): use the parent.
            None => parent,
        }
    }
}

/// Turns `\` into `/` and drops a trailing slash, so both Windows and Linux paths compare.
fn normalise(path: &str) -> String {
    path.replace('\\', "/").trim_end_matches('/').to_string()
}

/// The group of `file` under `root` (both already normalised): the root plus the first
/// folder below it. A file directly in the root groups with the root itself.
///
/// Example: root `/media`, file `/media/Films/Action/a.mkv` gives `/media/Films`.
/// File `/media/b.mkv` gives `/media`.
pub(super) fn top_folder_key(root: &str, file: &str) -> String {
    let rest = file
        .strip_prefix(root)
        .unwrap_or(file)
        .trim_start_matches('/');

    match rest.split_once('/') {
        Some((first, _)) => format!("{root}/{first}"),
        None => root.to_string(),
    }
}

/// Folder streak penalty. With strength `s` (0 to 1): `1 - s` (never below 0.05) if the
/// last pick was in this group, `1 - 0.4 s` if any of the last few were. Strength 0.5
/// gives the classic 0.5 and 0.8. Softened towards 1.0 as the path weight rises to 5x,
/// so a folder the user deliberately boosted can still produce streaks.
///
/// `recent` holds the group keys of the last picks, most recent first.
pub(super) fn folder_streak_factor(
    file_folder: &Option<String>,
    recent: &[Option<String>],
    path_weight: f64,
    strength: f64,
) -> f64 {
    if strength <= 0.0 {
        return 1.0;
    }

    let mut raw = 1.0_f64;

    if let Some(ff) = file_folder {
        if let Some(prev) = recent.first() {
            if prev.as_deref() == Some(ff.as_str()) {
                raw = (1.0 - strength).max(0.05);
            }
        }
        if raw >= 1.0 && recent.iter().any(|f| f.as_deref() == Some(ff.as_str())) {
            raw = 1.0 - 0.4 * strength;
        }
    }

    if path_weight > 1.0 {
        let t = ((path_weight - 1.0) / 4.0).clamp(0.0, 1.0);
        raw + (1.0 - raw) * t
    } else {
        raw
    }
}

/// Folder balance factor per file: `(1 / n) ^ balance`, where n is how many candidates
/// share the file's group. Balance 1 gives every group the same total chance whatever
/// its size, 0 changes nothing. Counts are made once per pass, not per file.
pub(super) fn folder_balance_factors(keys: &[Option<String>], balance: f64) -> Vec<f64> {
    if balance <= 0.0 {
        return vec![1.0; keys.len()];
    }

    let mut counts: std::collections::HashMap<&str, usize> = std::collections::HashMap::new();
    for key in keys.iter().flatten() {
        *counts.entry(key.as_str()).or_insert(0) += 1;
    }

    keys.iter()
        .map(|key| match key {
            Some(k) => (1.0 / counts[k.as_str()] as f64).powf(balance),
            None => 1.0,
        })
        .collect()
}
