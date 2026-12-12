//! Tests use a temp folder, never the real app data folder.

use crate::convert::{convert_bookmarks, IdMap};
use crate::ids::{new_id, old_id, to_hex};
use crate::plan::plan_data_dir;
use serde_json::{json, Value};
use std::fs;
use std::path::PathBuf;

/// Fresh empty temp folder unique to one test.
fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("migrate-bookmarks-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn fnv_matches_the_app_function() {
    // Copy of the app's `hash_from_meta` core (src-tauri/src/models/common.rs).
    let (len, modified) = (1234u64, 1_700_000_000u64);
    let mut bytes = [0u8; 16];
    bytes[..8].copy_from_slice(&len.to_le_bytes());
    bytes[8..].copy_from_slice(&modified.to_le_bytes());
    let expected = bytes.iter().fold(0xcbf29ce484222325u64, |h, b| {
        (h ^ *b as u64).wrapping_mul(0x100000001b3)
    });
    assert_eq!(new_id(len, modified), expected);
    assert_eq!(to_hex(new_id(len, modified)), FNV_FIXED);
}

const FNV_FIXED: &str = "546b1c5d045a42e4";

#[test]
fn conversion_rewrites_old_keeps_new_and_unknown() {
    let dir = temp_dir("convert");
    let file = dir.join("a.txt");
    fs::write(&file, "hello").unwrap();
    let meta = fs::metadata(&file).unwrap();
    let (len, modified) = crate::ids::len_and_mtime(&meta);
    let old = to_hex(old_id(len, modified));
    let new = to_hex(new_id(len, modified));

    let mut map = IdMap::default();
    map.add_dir(&dir);
    let mut list: Vec<Value> = vec![
        json!({"hash": old, "path": "x", "color": "#FF6B6B"}),
        json!({"hash": new}),
        json!({"hash": "deadbeef"}),
    ];
    let counts = convert_bookmarks(&mut list, &map);

    assert_eq!(
        (counts.converted, counts.already_new, counts.not_found),
        (1, 1, 1)
    );
    assert_eq!(list[0]["hash"], new.as_str());
    assert_eq!(list[0]["color"], "#FF6B6B");
    assert_eq!(list[1]["hash"], new.as_str());
    assert_eq!(list[2]["hash"], "deadbeef");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn bookmark_without_id_gets_one_from_its_file() {
    let dir = temp_dir("no-hash");
    let file = dir.join("b.txt");
    fs::write(&file, "hi").unwrap();
    let (len, modified) = crate::ids::len_and_mtime(&fs::metadata(&file).unwrap());
    let new = to_hex(new_id(len, modified));

    let mut list: Vec<Value> = vec![
        json!({"path": file.to_string_lossy(), "color": "#6BCB77"}),
        json!({"path": dir.join("missing.txt").to_string_lossy()}),
    ];
    let counts = convert_bookmarks(&mut list, &IdMap::default());

    assert_eq!((counts.converted, counts.not_found), (1, 1));
    assert_eq!(list[0]["hash"], new.as_str());
    assert!(list[1].get("hash").is_none());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn plan_converts_preset_and_global_bookmarks() {
    let dir = temp_dir("plan");
    let media = dir.join("media");
    fs::create_dir_all(dir.join("presets")).unwrap();
    fs::create_dir_all(&media).unwrap();
    let file = media.join("b.txt");
    fs::write(&file, "data").unwrap();
    let (len, modified) = crate::ids::len_and_mtime(&fs::metadata(&file).unwrap());
    let old = to_hex(old_id(len, modified));
    let new = to_hex(new_id(len, modified));

    let preset =
        json!({"paths": [{"path": media.to_str().unwrap()}], "bookmarks": [{"hash": old}]});
    fs::write(dir.join("presets/p.json"), preset.to_string()).unwrap();
    let store = json!({"settings": {"fileRandomiser": {"globalBookmarks": [{"hash": old}]}}});
    fs::write(dir.join("store.json"), store.to_string()).unwrap();

    let plans = plan_data_dir(&dir).unwrap();
    assert_eq!(plans.len(), 2);
    for plan in &plans {
        assert_eq!(plan.counts.converted, 1);
        assert!(plan.new_text.as_ref().unwrap().contains(&new));
    }
    // Planning must not write anything.
    assert!(fs::read_to_string(dir.join("store.json"))
        .unwrap()
        .contains(&old));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn report_totals_add_up() {
    use crate::convert::Counts;
    use crate::plan::FilePlan;
    use crate::report::{totals, Totals};

    let plan = |converted, already_new, not_found, changed: bool| FilePlan {
        path: PathBuf::from("x.json"),
        counts: Counts {
            converted,
            already_new,
            not_found,
        },
        new_text: changed.then(|| String::from("{}")),
    };
    let plans = [
        plan(2, 1, 0, true),
        plan(0, 3, 4, false),
        plan(5, 0, 1, true),
    ];

    assert_eq!(
        totals(&plans),
        Totals {
            bookmarks: 16,
            convert: 7,
            up_to_date: 4,
            not_found: 5,
            files_changed: 2,
        }
    );
}
