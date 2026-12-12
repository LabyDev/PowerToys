//! Tests for the shared entry check and the Windows side (the Linux generators have their own
//! `linux/tests.rs`). Registry writes go to a throwaway `HKCU\Software\LabysPowerToysTest`
//! key and temp folders, never to the real Classes keys, Start Menu or Explorer.

use super::windows::explorer::restart_needed;
use super::windows::folder;
use super::windows::registry::{delete_tree, Key};
use super::windows::shellext::content_tag;
use super::windows::shortcuts::{hotkey_args, hotkey_to_word, quote_arg, sanitise_file_name, Com};
use super::windows::{apply_in, remove_in, Roots};
use super::*;
use ::windows::core::{Interface, HSTRING};
use ::windows::Win32::System::Com::{CoCreateInstance, IPersistFile, CLSCTX_INPROC_SERVER};
use ::windows::Win32::UI::Shell::{IShellLinkW, ShellLink};

/// The shell extension's own parser, compiled here so the JSON shape cannot drift.
#[allow(dead_code)]
#[path = "../../shellext/src/matching.rs"]
mod shellext;

fn entry(label: &str, action: &str, show_in: &[&str]) -> QuickLaunchEntry {
    QuickLaunchEntry {
        id: label.into(),
        label: label.into(),
        action: action.into(),
        show_in: show_in.iter().map(|s| s.to_string()).collect(),
        ..Default::default()
    }
}

/// Needs an open Explorer window; prints what the COM lookup finds.
#[test]
#[ignore]
fn live_explorer_lookup() {
    println!("explorer folder: {:?}", super::windows::explorer_folder());
}

#[test]
fn hotkey_word() {
    assert_eq!(hotkey_to_word("Ctrl+Alt+K"), Some(0x064B));
    assert_eq!(hotkey_to_word("Ctrl+Shift+Alt+5"), Some(0x0735));
    assert_eq!(hotkey_to_word("Ctrl+Alt+F5"), Some(0x0674));
    assert_eq!(hotkey_to_word("Ctrl+Alt+F24"), Some(0x0687));
    assert_eq!(hotkey_to_word("Ctrl+K"), None);
    assert_eq!(hotkey_to_word("Alt+K"), None);
    assert_eq!(hotkey_to_word("Ctrl+Alt"), None);
    assert_eq!(hotkey_to_word("Ctrl+Alt+F25"), None);
    assert_eq!(hotkey_to_word("Ctrl+Alt+K+L"), None);
    assert_eq!(hotkey_to_word(""), None);
}

#[test]
fn quoting() {
    assert_eq!(quote_arg("plain"), "\"plain\"");
    assert_eq!(quote_arg("a \"b\""), "\"a \\\"b\\\"\"");
    assert_eq!(quote_arg("end\\"), "\"end\\\\\"");
    assert_eq!(quote_arg("x\\\"y"), "\"x\\\\\\\"y\"");
    let mut e = entry("L", "open-preset", &["folder"]);
    e.preset = Some("My \"fav\"".into());
    let f = entry("L", "randomise-folder", &["folder"]);
    assert_eq!(
        hotkey_args(&f),
        "--action from-explorer --then randomise-folder"
    );
    assert_eq!(
        hotkey_args(&e),
        "--action open-preset --preset \"My \\\"fav\\\"\""
    );
}

#[test]
fn file_names_and_urls() {
    assert_eq!(sanitise_file_name("a/b:c?"), "a_b_c_");
    assert_eq!(sanitise_file_name("  .. "), "entry");
    assert_eq!(
        folder::file_url_to_path("file:///C:/a%20b/c").as_deref(),
        Some("C:\\a b\\c")
    );
    assert_eq!(
        folder::file_url_to_path("file://srv/share/x").as_deref(),
        Some("\\\\srv\\share\\x")
    );
    assert_eq!(folder::file_url_to_path("http://x"), None);
}

#[test]
fn rejects_bad_entries() {
    assert!(check_entry(&entry("x", "nope", &[])).is_err());
    assert!(check_entry(&entry("x", "open-preset", &[])).is_err());
    assert!(check_entry(&entry("x", "pick-folder", &[])).is_ok());
}

#[test]
fn config_matches_shellext_parser() {
    let mut a = entry("Rand", "randomise-folder", &["folder", "desktop"]);
    a.folders = vec![r"C:\a".into()];
    let mut b = entry("Preset", "open-preset", &["folderBackground"]);
    b.preset = Some("My \"fav\"".into());
    let bad = entry("Bad", "nope", &["folder"]);
    let json = config_json(r"C:\Program Files\app.exe", &[a, bad, b]);
    let cfg: shellext::Config = serde_json::from_str(&json).unwrap();
    assert_eq!(cfg.exe, r"C:\Program Files\app.exe");
    assert_eq!(cfg.entries.len(), 2);
    let e = &cfg.entries[0];
    assert_eq!(e.label, "Rand");
    assert_eq!(e.args, ["--action", "randomise-folder", "--path", "{path}"]);
    assert_eq!(e.show_in, ["folder", "desktop"]);
    assert_eq!(e.folders, [r"C:\a"]);
    assert!(shellext::entry_applies(
        e,
        shellext::Kind::Folder,
        r"C:\a\b"
    ));
    assert!(!shellext::entry_applies(
        e,
        shellext::Kind::Folder,
        r"C:\other"
    ));
    assert_eq!(
        cfg.entries[1].args,
        ["--action", "open-preset", "--preset", "My \"fav\""]
    );
    assert!(cfg.entries[1].folders.is_empty());
}

#[test]
fn content_tag_is_stable_and_12_hex() {
    assert_eq!(content_tag(b"abc"), content_tag(b"abc"));
    assert_ne!(content_tag(b"abc"), content_tag(b"abd"));
    assert_eq!(content_tag(b"abc").len(), 12);
}

#[test]
fn apply_and_remove_against_test_roots() {
    let root = r"Software\LabysPowerToysTest";
    let base = std::env::temp_dir().join("labys-powertoys-test");
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    let roots = Roots {
        classes: format!(r"{root}\Classes"),
        approved: format!(r"{root}\Approved"),
        shortcuts: base.join("lnk"),
        shellext_dir: base.join("shellext"),
        config: base.join("cfg").join("quicklaunch.json"),
    };
    let dll = base.join("src.dll");
    std::fs::write(&dll, b"dll one").unwrap();
    let reg = |key: &str| {
        let out = std::process::Command::new("reg")
            .args(["query", &format!(r"HKCU\{root}\{key}"), "/s"])
            .output()
            .unwrap();
        (
            out.status.success(),
            String::from_utf8_lossy(&out.stdout).to_string(),
        )
    };
    let handler = |b: &str| format!(r"Classes\{b}\shellex\ContextMenuHandlers\LabysPowerToys");

    // An old static verb from an earlier build must be cleaned.
    Key::create(&format!(
        r"{}\Directory\shell\LabysPowerToys\shell\01",
        roots.classes
    ))
    .unwrap();
    Key::create(&format!(
        r"{}\DesktopBackground\shell\LabysPowerToys",
        roots.classes
    ))
    .unwrap();

    let mut a = entry(
        "Rand & \"here\"",
        "randomise-folder",
        &["folder", "folderBackground"],
    );
    a.hotkey = Some("Ctrl+Alt+K".into());
    let mut b = entry("Preset", "open-preset", &["desktop", "folder"]);
    b.preset = Some("Fav".into());
    b.hotkey = Some("Ctrl+Shift+Alt+F5".into());
    let exe = r"C:\Program Files\Labys\app.exe";
    apply_in(&roots, exe, &dll, &[a, b]).unwrap();

    assert!(!reg(r"Classes\Directory\shell\LabysPowerToys").0);
    assert!(!reg(r"Classes\DesktopBackground\shell\LabysPowerToys").0);
    let installed = base
        .join("shellext")
        .join(format!("labys_shellext-{}.dll", content_tag(b"dll one")));
    assert!(installed.exists());
    let (ok, server) = reg(r"Classes\CLSID\{381D8376-5377-4AD4-B0E4-FC3FF7AA0D15}");
    assert!(
        ok && server.contains("Laby's PowerToys menu") && server.contains("Apartment"),
        "{server}"
    );
    assert!(server.contains(&*installed.to_string_lossy()));
    for b in ["Directory", r"Directory\Background", "DesktopBackground"] {
        let (ok, h) = reg(&handler(b));
        assert!(
            ok && h.contains("{381D8376-5377-4AD4-B0E4-FC3FF7AA0D15}"),
            "{b}"
        );
    }
    assert!(reg("Approved").1.contains("381D8376"));
    let cfg: shellext::Config =
        serde_json::from_str(&std::fs::read_to_string(&roots.config).unwrap()).unwrap();
    assert_eq!((cfg.exe.as_str(), cfg.entries.len()), (exe, 2));
    assert!(!roots.config.with_extension("json.tmp").exists());

    // Read the shortcuts back.
    let _com = Com::init();
    let read = |file: &str| unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).unwrap();
        link.cast::<IPersistFile>()
            .unwrap()
            .Load(
                &HSTRING::from(roots.shortcuts.join(file).as_path()),
                ::windows::Win32::System::Com::STGM(0),
            )
            .unwrap();
        let mut args = [0u16; 512];
        link.GetArguments(&mut args).unwrap();
        let len = args.iter().position(|&c| c == 0).unwrap();
        (
            link.GetHotkey().unwrap(),
            String::from_utf16_lossy(&args[..len]),
        )
    };
    assert_eq!(
        read("Rand & _here_.lnk"),
        (
            0x064B,
            "--action from-explorer --then randomise-folder".into()
        )
    );
    assert_eq!(
        read("Preset.lnk"),
        (0x0774, "--action open-preset --preset \"Fav\"".into())
    );

    // A new build replaces the old copy.
    std::fs::write(&dll, b"dll two").unwrap();
    apply_in(&roots, exe, &dll, &[]).unwrap();
    assert!(!installed.exists());
    assert!(base
        .join("shellext")
        .join(format!("labys_shellext-{}.dll", content_tag(b"dll two")))
        .exists());
    assert!(!roots.shortcuts.exists());

    // A missing DLL is a clear error.
    let err = apply_in(&roots, exe, &base.join("nope.dll"), &[]).unwrap_err();
    assert!(err.contains("build:shellext"));

    // Remove: registration, copies and hotkeys go; the config stays, empty.
    remove_in(&roots, exe).unwrap();
    assert!(
        !reg(&handler("Directory")).0
            && !reg(r"Classes\CLSID\{381D8376-5377-4AD4-B0E4-FC3FF7AA0D15}").0
    );
    assert!(!reg("Approved").1.contains("381D8376"));
    assert_eq!(std::fs::read_dir(base.join("shellext")).unwrap().count(), 0);
    let cfg: shellext::Config =
        serde_json::from_str(&std::fs::read_to_string(&roots.config).unwrap()).unwrap();
    assert!(cfg.entries.is_empty());

    delete_tree(root).unwrap();
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn explorer_restart_only_for_a_different_loaded_copy() {
    let loaded = |names: &[&str]| names.iter().map(|n| n.to_string()).collect::<Vec<_>>();
    let current = "labys_shellext-aaaaaaaaaaaa.dll";

    // Explorer never loaded the extension: the next right-click loads the new copy.
    assert!(!restart_needed(&[], current));
    // Already running the registered copy (file names compare case insensitively).
    assert!(!restart_needed(
        &loaded(&["labys_shellext-AAAAAAAAAAAA.dll"]),
        current
    ));
    // An older build is still loaded.
    assert!(restart_needed(
        &loaded(&["labys_shellext-bbbbbbbbbbbb.dll"]),
        current
    ));
    // Old and current both loaded: the old one still needs to go.
    assert!(restart_needed(
        &loaded(&[current, "labys_shellext-bbbbbbbbbbbb.dll"]),
        current
    ));
}
