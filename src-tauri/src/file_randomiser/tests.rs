//! Unit tests for the randomiser's pure logic (path weights, pick count decay, folder variety).

use super::folder_group::{
    folder_balance_factors, folder_streak_factor, top_folder_key, FolderGrouper,
};
use super::paths::{combined_path_weight, find_path_weight};
use super::picker::register_pick;
use std::collections::HashMap;

fn map(pairs: &[(&str, f64)]) -> HashMap<String, f64> {
    pairs.iter().map(|(k, v)| (k.to_string(), *v)).collect()
}

#[test]
fn path_weight_respects_separator_boundary() {
    let w = map(&[("C:\\Media\\Film", 3.0)]);
    assert_eq!(find_path_weight("C:\\Media\\Film", &w), Some(3.0));
    assert_eq!(find_path_weight("C:\\Media\\Film\\a.mkv", &w), Some(3.0));
    assert_eq!(find_path_weight("C:\\Media\\Films2\\a.mkv", &w), None);
    let w = map(&[("/media/film/", 2.0)]);
    assert_eq!(find_path_weight("/media/film/a.mkv", &w), Some(2.0));
    assert_eq!(find_path_weight("/media/filmx/a.mkv", &w), None);
}

#[test]
fn preset_weight_overrides_global() {
    let global = map(&[("/a", 2.0), ("/b", 4.0)]);
    let preset = map(&[("/a", 0.5)]);
    assert_eq!(combined_path_weight("/a/x", &global, &preset), 0.5);
    assert_eq!(combined_path_weight("/b/x", &global, &preset), 4.0);
    assert_eq!(combined_path_weight("/c/x", &global, &preset), 1.0);
}

#[test]
fn pick_counts_decay_after_candidate_count_picks() {
    let mut counts: HashMap<u64, u32> = HashMap::from([(1, 5), (2, 1), (3, 2)]);
    let mut since = 0;
    register_pick(&mut counts, &mut since, 1, 3);
    register_pick(&mut counts, &mut since, 1, 3);
    assert_eq!((counts[&1], since), (7, 2));
    register_pick(&mut counts, &mut since, 3, 3);
    assert_eq!(since, 0);
    assert_eq!(counts.get(&1), Some(&3));
    assert_eq!(counts.get(&3), Some(&1));
    assert!(!counts.contains_key(&2));
}

// ---- Folder variety ----

fn folder(name: &str) -> Option<String> {
    Some(name.to_string())
}

#[test]
fn streak_strength_50_matches_classic_factors() {
    let f = folder("/a");
    let last = [folder("/a"), folder("/b")];
    let older = [folder("/b"), folder("/a")];
    assert_eq!(folder_streak_factor(&f, &last, 1.0, 0.5), 0.5);
    assert_eq!(folder_streak_factor(&f, &older, 1.0, 0.5), 0.8);
    assert_eq!(folder_streak_factor(&f, &[folder("/b")], 1.0, 0.5), 1.0);
}

#[test]
fn streak_strength_0_is_off_and_100_is_floored() {
    let f = folder("/a");
    let last = [folder("/a")];
    assert_eq!(folder_streak_factor(&f, &last, 1.0, 0.0), 1.0);
    assert_eq!(folder_streak_factor(&f, &last, 1.0, 1.0), 0.05);
}

#[test]
fn streak_eases_off_with_high_path_weight() {
    let f = folder("/a");
    let last = [folder("/a")];
    assert_eq!(folder_streak_factor(&f, &last, 5.0, 0.5), 1.0);
}

#[test]
fn balance_1_gives_equal_group_totals() {
    let mut keys = vec![folder("/small")];
    keys.extend(std::iter::repeat_n(folder("/big"), 4));
    let factors = folder_balance_factors(&keys, 1.0);
    let small: f64 = factors[..1].iter().sum();
    let big: f64 = factors[1..].iter().sum();
    assert!((small - big).abs() < 1e-12);
}

#[test]
fn balance_0_changes_nothing() {
    let keys = vec![folder("/a"), folder("/a"), None];
    assert_eq!(folder_balance_factors(&keys, 0.0), vec![1.0, 1.0, 1.0]);
}

#[test]
fn top_folder_key_groups_nested_paths() {
    assert_eq!(
        top_folder_key("/media", "/media/Films/Action/a.mkv"),
        "/media/Films"
    );
    assert_eq!(top_folder_key("/media", "/media/b.mkv"), "/media");
}

#[test]
fn grouper_handles_both_separators() {
    use crate::models::{FileEntry, SavedPath};
    use std::path::PathBuf;
    use tauri_plugin_dialog::FilePath;

    let root = |p: &str| SavedPath {
        id: 1,
        name: "root".into(),
        path: FilePath::Path(PathBuf::from(p)),
    };
    let file = |p: &str| FileEntry {
        id: 1,
        name: "f".into(),
        path: FilePath::Path(PathBuf::from(p)),
        excluded: false,
        hash: None,
        bookmark: None,
    };

    let by_top = FolderGrouper::new(&[root("C:\\Media")], true);
    assert_eq!(
        by_top.key(&file("C:\\Media\\Films\\Action\\a.mkv")),
        folder("C:/Media/Films")
    );

    let by_top = FolderGrouper::new(&[root("/media/")], true);
    assert_eq!(
        by_top.key(&file("/media/Films/Action/a.mkv")),
        folder("/media/Films")
    );

    // Outside every root, or grouping off: the parent folder.
    let by_top = FolderGrouper::new(&[root("/media")], true);
    assert_eq!(by_top.key(&file("/other/x/a.mkv")), folder("/other/x"));
    let by_parent = FolderGrouper::new(&[root("/media")], false);
    assert_eq!(
        by_parent.key(&file("/media/Films/Action/a.mkv")),
        folder("/media/Films/Action")
    );
}
