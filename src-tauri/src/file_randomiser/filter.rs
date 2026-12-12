//! Filter rules: decides whether a crawled file is included or excluded.
//!
//! Called from `crawl.rs` for every file. A rule is either a text match on the full
//! path (contains / starts with / ends with / regex) or a bookmark match written as
//! `@bookmarks[:global|:nonglobal][:colour,colour]`.
//!
//! Include rules win: a file matching any Include rule is never excluded.

use crate::models::{Bookmark, FilterAction, FilterMatchType, FilterRule};

/// Does a single rule match this file?
///
/// `hash_val` is the file's bookmark id (see `models::common::hash_from_meta`),
/// needed because bookmark rules match by id rather than by path.
fn matches_rule(
    path: &str,
    hash_val: u64,
    rule: &FilterRule,
    global: &[Bookmark],
    local: &[Bookmark],
) -> bool {
    let hash_str = format!("{:x}", hash_val);

    if let FilterMatchType::Bookmarks = rule.match_type {
        // ---- Parse "@bookmarks:global:red,blue" ----
        let pattern_lower = rule.pattern.trim().to_lowercase();
        let raw = pattern_lower.strip_prefix("@bookmarks").unwrap_or("");

        let mut scope: Option<&str> = None;
        let mut colors: Vec<String> = Vec::new();

        let parts: Vec<&str> = raw.split(':').filter(|p| !p.is_empty()).collect();

        for part in parts {
            match part {
                "global" | "nonglobal" => scope = Some(part),
                _ => {
                    colors = part
                        .split(',')
                        .map(|c| match c.trim() {
                            "gold" | "yellow" => "#ffd700",
                            "red" => "#ff6b6b",
                            "green" => "#6bcb77",
                            "blue" => "#4d96ff",
                            other => other,
                        })
                        .map(|c| c.to_string())
                        .collect();
                }
            }
        }

        // ---- Match against the chosen bookmark list(s) ----
        let matches_list = |list: &[Bookmark]| {
            list.iter().any(|bm| {
                if bm.hash.to_lowercase() != hash_str {
                    return false;
                }
                if colors.is_empty() {
                    return true;
                }
                bm.color
                    .as_ref()
                    .map(|c| colors.iter().any(|t| t.eq_ignore_ascii_case(c)))
                    .unwrap_or(false)
            })
        };

        match scope {
            Some("global") => matches_list(global),
            Some("nonglobal") => matches_list(local),
            _ => matches_list(global) || matches_list(local),
        }
    } else {
        // ---- Plain text rules ----
        let text = if rule.case_sensitive {
            path.to_string()
        } else {
            path.to_lowercase()
        };

        let pattern = if rule.case_sensitive {
            rule.pattern.clone()
        } else {
            rule.pattern.to_lowercase()
        };

        match rule.match_type {
            FilterMatchType::Contains => text.contains(&pattern),
            FilterMatchType::StartsWith => text.starts_with(&pattern),
            FilterMatchType::EndsWith => text.ends_with(&pattern),
            FilterMatchType::Regex => regex::Regex::new(&rule.pattern)
                .map(|r| r.is_match(path))
                .unwrap_or(false),
            _ => false,
        }
    }
}

/// True if any Include rule matches the file.
pub(super) fn should_include(
    path: &std::path::Path,
    hash_val: u64,
    rules: &[FilterRule],
    global: &[Bookmark],
    local: &[Bookmark],
) -> bool {
    let s = path.to_string_lossy();
    rules.iter().any(|r| {
        matches_rule(&s, hash_val, r, global, local) && matches!(r.action, FilterAction::Include)
    })
}

/// True if any Exclude rule matches the file.
pub(super) fn should_exclude(
    path: &std::path::Path,
    hash_val: u64,
    rules: &[FilterRule],
    global: &[Bookmark],
    local: &[Bookmark],
) -> bool {
    let s = path.to_string_lossy();
    rules.iter().any(|r| {
        matches_rule(&s, hash_val, r, global, local) && matches!(r.action, FilterAction::Exclude)
    })
}
