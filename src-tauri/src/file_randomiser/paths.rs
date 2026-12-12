//! Path helpers shared by the randomiser: turning a `FilePath` into a string and
//! resolving the per folder weights (path weights) a user can set.
//!
//! Used by `picker.rs` (weighting), `crawl.rs` (persisted stats remapping),
//! `stats.rs` and `commands.rs`.

use std::collections::HashMap;
use tauri_plugin_dialog::FilePath;

/// Turns a `FilePath` (a local path or a URL, as the dialog plugin models it)
/// into a plain string. Pick counts and the recency list are persisted keyed by
/// this string, because file ids are reassigned on every crawl.
pub(super) fn file_path_string(path: &FilePath) -> String {
    match path {
        FilePath::Path(p) => p.to_string_lossy().to_string(),
        FilePath::Url(u) => u.to_string(),
    }
}

/// True when `key` is `path` itself or one of its parent folders.
///
/// A plain `starts_with` is not enough: a weight set on `C:\Media\Film` must not
/// also hit `C:\Media\Films2`. So the character right after the prefix has to be a
/// path separator (unless the key already ends with one).
pub(super) fn path_has_prefix(path: &str, key: &str) -> bool {
    path.starts_with(key)
        && (path.len() == key.len()
            || key.ends_with(['\\', '/'])
            || matches!(path.as_bytes()[key.len()], b'\\' | b'/'))
}

/// Looks up the weight for `path`: an exact match first, otherwise the weight of
/// the longest (most specific) parent folder that has one.
pub(super) fn find_path_weight(path: &str, weights: &HashMap<String, f64>) -> Option<f64> {
    weights.get(path).copied().or_else(|| {
        weights
            .iter()
            .filter(|(k, _)| path_has_prefix(path, k.as_str()))
            .max_by_key(|(k, _)| k.len())
            .map(|(_, v)| *v)
    })
}

/// A matching preset weight wins; otherwise the global weight applies.
/// With no match anywhere the weight is neutral (1.0).
pub(super) fn combined_path_weight(
    path: &str,
    global: &HashMap<String, f64>,
    preset: &HashMap<String, f64>,
) -> f64 {
    find_path_weight(path, preset)
        .or_else(|| find_path_weight(path, global))
        .unwrap_or(1.0)
}
