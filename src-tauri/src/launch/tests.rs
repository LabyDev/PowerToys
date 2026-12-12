//! Unit tests for command line parsing (`--action`, `--path`, `from-explorer`).

use super::*;

fn args(s: &[&str]) -> Vec<String> {
    std::iter::once("app")
        .chain(s.iter().copied())
        .map(String::from)
        .collect()
}

#[test]
fn parses_action_path_and_preset() {
    let r = parse_launch_args(&args(&["--action", "pick-folder", "--path", "C:\\x y"])).unwrap();
    assert_eq!(r.action, "pick-folder");
    assert_eq!(r.path.as_deref(), Some("C:\\x y"));
    assert_eq!(r.preset, None);
    let r = parse_launch_args(&args(&["--preset", "Fav", "--action", "open-preset"])).unwrap();
    assert_eq!(r.preset.as_deref(), Some("Fav"));
    let r = parse_launch_args(&args(&["--action", "pick-folder", "--path", "C:\""])).unwrap();
    assert_eq!(r.path.as_deref(), Some("C:\\"));
}

#[test]
fn ignores_missing_unknown_or_invalid() {
    assert_eq!(parse_launch_args(&args(&[])), None);
    assert_eq!(parse_launch_args(&args(&["--path", "x"])), None);
    assert_eq!(parse_launch_args(&args(&["--action", "nope"])), None);
    assert_eq!(parse_launch_args(&args(&["--action"])), None);
    assert_eq!(
        parse_launch_args(&args(&["--bogus", "--action", "sort-folder"]))
            .unwrap()
            .action,
        "sort-folder"
    );
}

#[test]
fn from_explorer_uses_then_and_resolved_path() {
    let a = args(&[
        "--action",
        "from-explorer",
        "--then",
        "randomise-folder",
        "--path",
        "C:\\x",
    ]);
    let r = parse_with(&a, || None).unwrap();
    assert_eq!(r.action, "randomise-folder");
    assert_eq!(r.path, None);
    let r = parse_with(&a, || Some("D:\\y".into())).unwrap();
    assert_eq!(r.path.as_deref(), Some("D:\\y"));
    // Preset actions skip the Explorer lookup.
    let p = args(&[
        "--action",
        "from-explorer",
        "--then",
        "open-preset",
        "--preset",
        "Fav",
    ]);
    assert_eq!(parse_with(&p, || panic!("no lookup")).unwrap().path, None);
    assert_eq!(
        parse_with(&args(&["--action", "from-explorer"]), || None),
        None
    );
    assert_eq!(
        parse_with(
            &args(&["--action", "from-explorer", "--then", "from-explorer"]),
            || None
        ),
        None
    );
}
