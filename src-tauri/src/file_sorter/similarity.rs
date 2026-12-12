//! Name matching for the sorter: normalising, noise stripping and the Dice score.
//!
//! Pure functions with no file system access, used by `plan` and `preview`.

use regex::Regex;
use std::collections::HashMap;
use std::path::Path;

// ---- Normalising ----

/// File stem without the extension, trimmed, lower cased unless `case_sensitive`.
pub fn normalize_name(name: &str, case_sensitive: bool) -> String {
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
pub fn build_noise_regex(patterns: &[String]) -> Regex {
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

/// Replaces noise matches with spaces and collapses repeated whitespace.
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
/// Falls back to the raw stem when stripping would leave nothing (e.g. `1080p.mkv`),
/// otherwise every such file would get an empty name and be renamed in place.
pub fn normalize_for_matching(name: &str, noise_regex: &Regex, case_sensitive: bool) -> String {
    let raw = normalize_name(name, case_sensitive);
    let stripped = strip_noise_patterns(&raw, noise_regex);

    if stripped.trim().is_empty() {
        raw
    } else {
        stripped
    }
}

/// Byte ranges within `name` (relative to its file stem, which is a prefix of
/// `name` when an extension is present) that match the noise regex. Used to
/// subtly highlight detected noise in the UI without altering the displayed name.
pub fn detect_noise_ranges(name: &str, noise_regex: &Regex) -> Vec<(usize, usize)> {
    let stem = Path::new(name)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or(name);

    noise_regex
        .find_iter(stem)
        .map(|m| (m.start(), m.end()))
        .collect()
}

/// Upper cases the first letter of every word, used to name new folders.
pub fn title_case(s: &str) -> String {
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

// ---- Dice similarity ----

/// Character-pair frequency table for a normalized name, e.g. "cat" ->
/// {('c','a'): 1, ('a','t'): 1}, plus the total bigram count. Computed once
/// per name (file or folder) and reused across every similarity comparison
/// involving it, instead of rebuilding it on every single comparison.
pub type BigramCounts = HashMap<(char, char), i32>;

pub fn bigram_counts(s: &str) -> (BigramCounts, usize) {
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
/// characters) is what makes this discriminating: comparing single
/// characters lets unrelated strings score deceptively high just from
/// sharing common letters and spaces.
pub fn similarity_from_bigrams(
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

    // Walk the smaller table and look up in the larger one.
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
