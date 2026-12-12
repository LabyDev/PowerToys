//! Unit tests for the randomiser's pure logic (path weights and pick count decay).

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
