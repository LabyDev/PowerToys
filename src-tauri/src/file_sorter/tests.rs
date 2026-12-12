//! Unit tests for the sorter's pure logic (noise fallback) and the
//! never replace restore naming.

use super::execute::{move_without_replace, numbered_path};
use super::similarity::{build_noise_regex, normalize_for_matching};
use std::path::Path;

// ---- Noise fallback ----

#[test]
fn all_noise_name_falls_back_to_raw_stem() {
    let re = build_noise_regex(&[r"\b\d+p\b".to_string()]);
    assert_eq!(normalize_for_matching("1080p.mkv", &re, false), "1080p");
}

#[test]
fn normal_name_is_still_stripped() {
    let re = build_noise_regex(&[r"\b\d+p\b".to_string()]);
    assert_eq!(
        normalize_for_matching("Movie 1080p.mkv", &re, false),
        "movie"
    );
}

// ---- Restore naming ----

#[test]
fn zero_keeps_original() {
    assert_eq!(numbered_path(Path::new("a/b.txt"), 0), Path::new("a/b.txt"));
}

#[test]
fn numbers_before_extension() {
    assert_eq!(
        numbered_path(Path::new("a/b.tar.gz"), 2),
        Path::new("a/b.tar (2).gz")
    );
}

#[test]
fn no_extension() {
    assert_eq!(numbered_path(Path::new("a/b"), 1), Path::new("a/b (1)"));
}

#[test]
fn move_never_replaces_and_picks_lowest_free() {
    let dir = std::env::temp_dir().join(format!("sorter_undo_test_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let orig = dir.join("f.txt");
    let cur = dir.join("moved.txt");
    std::fs::write(&orig, "new").unwrap();
    std::fs::write(dir.join("f (1).txt"), "x").unwrap();
    std::fs::write(&cur, "old").unwrap();

    let dest = move_without_replace(cur.to_str().unwrap(), orig.to_str().unwrap()).unwrap();
    assert_eq!(dest, dir.join("f (2).txt"));
    assert_eq!(std::fs::read_to_string(&orig).unwrap(), "new");
    assert_eq!(std::fs::read_to_string(&dest).unwrap(), "old");
    std::fs::remove_dir_all(&dir).unwrap();
}
