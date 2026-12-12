//! Unit tests for the pure matching and command line helpers in `matching.rs`.

use crate::matching::*;

fn e(show: &[&str], folders: &[&str]) -> Entry {
    Entry {
        label: "x".into(),
        args: vec![],
        show_in: show.iter().map(|s| s.to_string()).collect(),
        folders: folders.iter().map(|s| s.to_string()).collect(),
    }
}

#[test]
fn kind_filter() {
    let en = e(&["folder"], &[]);
    assert!(entry_applies(&en, Kind::Folder, "C:\\a"));
    assert!(!entry_applies(&en, Kind::FolderBackground, "C:\\a"));
    assert!(!entry_applies(&en, Kind::Desktop, "C:\\a"));
}

#[test]
fn folder_scope() {
    let en = e(&["folder"], &["C:\\Media"]);
    assert!(entry_applies(&en, Kind::Folder, "c:\\media"));
    assert!(entry_applies(&en, Kind::Folder, "C:/Media/Film/"));
    assert!(entry_applies(&en, Kind::Folder, "C:\\MEDIA\\"));
    assert!(!entry_applies(&en, Kind::Folder, "C:\\Media2"));
    assert!(!entry_applies(&en, Kind::Folder, "C:\\Other"));
}

#[test]
fn root_folder() {
    let en = e(&["folder"], &["C:\\"]);
    assert!(entry_applies(&en, Kind::Folder, "C:\\"));
    assert!(entry_applies(&en, Kind::Folder, "C:\\x"));
    assert!(!entry_applies(&en, Kind::Folder, "D:\\x"));
}

#[test]
fn empty_folder_entry_is_ignored() {
    let en = e(&["folder"], &["", "C:\\a"]);
    assert!(!entry_applies(&en, Kind::Folder, "C:\\b"));
}

#[test]
fn quoting_roundtrip_shapes() {
    assert_eq!(quote_arg("C:\\"), "\"C:\\\\\"");
    assert_eq!(quote_arg("a b"), "\"a b\"");
    assert_eq!(quote_arg("a\"b"), "\"a\\\"b\"");
    assert_eq!(quote_arg("C:\\x y\\"), "\"C:\\x y\\\\\"");
    assert_eq!(quote_arg(""), "\"\"");
}

#[test]
fn command_line_substitutes_path() {
    let args = vec!["--path".to_string(), "{path}".to_string()];
    assert_eq!(
        build_command_line("C:\\a b\\x.exe", &args, "C:\\"),
        "\"C:\\a b\\x.exe\" \"--path\" \"C:\\\\\""
    );
}

#[test]
fn parse_config() {
    let j =
        r#"{"exe":"x","entries":[{"label":"L","args":["a"],"showIn":["folder"],"folders":[]}]}"#;
    let c: Config = serde_json::from_str(j).unwrap();
    assert_eq!(c.entries[0].show_in, vec!["folder"]);
    assert_eq!(applying(&c, Kind::Folder, "C:\\z").len(), 1);
}
