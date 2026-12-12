//! Unit tests for the Linux generators (pure strings) and a temp directory apply/remove round trip.

use super::command::*;
use super::desktop::presets_desktop_file;
use super::dolphin::dolphin_file;
use super::nautilus::{nautilus_script, script_names};
use super::nemo::nemo_action;
use super::thunar::{merge_thunar, strip_our_thunar_actions, thunar_action};
use super::*;

fn entry(label: &str, action: &str, show_in: &[&str]) -> QuickLaunchEntry {
    QuickLaunchEntry {
        id: label.into(),
        label: label.into(),
        action: action.into(),
        show_in: show_in.iter().map(|s| s.to_string()).collect(),
        ..Default::default()
    }
}

fn preset(label: &str, name: &str, show_in: &[&str]) -> QuickLaunchEntry {
    QuickLaunchEntry {
        preset: Some(name.into()),
        ..entry(label, "open-preset", show_in)
    }
}

#[test]
fn quoting() {
    assert_eq!(shell_quote("a b"), "'a b'");
    assert_eq!(shell_quote("it's"), "'it'\\''s'");
    // Exec quoting escapes " ` $ \ and %, then the key file doubles backslashes.
    assert_eq!(desktop_quote("plain"), "\"plain\"");
    assert_eq!(desktop_quote("a\"b"), "\"a\\\\\"b\"");
    assert_eq!(desktop_quote("$x`y"), "\"\\\\$x\\\\`y\"");
    assert_eq!(desktop_quote("100%"), "\"100%%\"");
    assert_eq!(desktop_quote("a\\b"), "\"a\\\\\\\\b\"");
}

#[test]
fn nautilus() {
    let f = nautilus_script(
        &entry("R", "randomise-folder", &["folder"]),
        "/opt/my app/pt",
    );
    assert!(f.starts_with("#!/bin/bash\n"));
    assert!(f.contains("NAUTILUS_SCRIPT_SELECTED_FILE_PATHS"));
    assert!(f.contains("NAUTILUS_SCRIPT_CURRENT_URI"));
    assert!(f.ends_with("exec '/opt/my app/pt' --action randomise-folder --path \"$dir\"\n"));
    let p = nautilus_script(&preset("P", "Bob's mix", &["folder"]), "/pt");
    assert_eq!(
        p,
        "#!/bin/sh\nexec '/pt' --action open-preset --preset 'Bob'\\''s mix'\n"
    );
}

#[test]
fn dolphin() {
    let a = entry("Rand", "randomise-folder", &["folder"]);
    let b = preset("Fav", "My \"fav\"", &["folderBackground"]);
    let f = dolphin_file(&[&a, &b], "/opt/pt");
    assert!(f.contains("Type=Service\nMimeType=inode/directory;\n"));
    assert!(f.contains("X-KDE-Submenu=Laby's PowerToys\nActions=a1;a2;\n"));
    assert!(f.contains(
        "[Desktop Action a1]\nName=Rand\nExec=\"/opt/pt\" --action randomise-folder --path %f\n"
    ));
    assert!(f.contains("[Desktop Action a2]\nName=Fav\nExec=\"/opt/pt\" --action open-preset --preset \"My \\\\\"fav\\\\\"\"\n"));
}

#[test]
fn nemo() {
    let e = entry("Rand", "randomise-folder", &["folder", "folderBackground"]);
    assert_eq!(
        nemo_action(&e, "/pt", false),
        "[Nemo Action]\nName=Rand\nExec='/pt' --action randomise-folder --path %F\nSelection=s\nExtensions=dir;\n"
    );
    assert_eq!(
        nemo_action(&e, "/pt", true),
        "[Nemo Action]\nName=Rand\nExec='/pt' --action randomise-folder --path %P\nSelection=none\n"
    );
}

#[test]
fn thunar_keeps_foreign_and_replaces_ours() {
    let theirs = "\t<action>\n\t\t<name>Mine</name>\n\t\t<unique-id>1234-1</unique-id>\n\t\t<command>echo %f</command>\n\t</action>\n";
    let old = thunar_action(&entry("Old", "pick-folder", &["folder"]), "/pt", 1);
    let existing = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<actions>\n{theirs}\t{old}</actions>\n"
    );
    let ours = vec![thunar_action(
        &entry("R & D", "randomise-folder", &["folder"]),
        "/pt",
        1,
    )];
    let merged = merge_thunar(&existing, &ours);
    assert!(merged.contains(theirs));
    assert!(!merged.contains("<name>Old</name>"));
    assert_eq!(merged.matches("<action>").count(), 2);
    assert!(merged.contains("<name>R &amp; D</name>"));
    assert!(merged.contains("<unique-id>labys-powertoys-1</unique-id>"));
    assert!(merged.contains("<command>'/pt' --action randomise-folder --path %f</command>"));
    assert!(merged.contains("<directories/>"));
    assert!(merged.trim_end().ends_with("</actions>"));
    // Stripping alone leaves only the foreign action and is stable.
    let stripped = strip_our_thunar_actions(&merged);
    assert_eq!(
        stripped,
        format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<actions>\n{theirs}</actions>\n")
    );
    assert_eq!(strip_our_thunar_actions(&stripped), stripped);
    // Fresh and self-closing files.
    assert!(merge_thunar("", &ours).starts_with("<?xml"));
    assert!(merge_thunar("<actions/>", &ours).starts_with("<actions>\n<action>"));
}

#[test]
fn presets_desktop() {
    let p = preset("Fav", "Mix", &["desktop"]);
    let f = presets_desktop_file(&[&p], "/opt/my app/pt");
    assert!(f.contains("NoDisplay=false\nActions=a1;\n"));
    assert!(f.contains("Exec=\"/opt/my app/pt\"\n"));
    assert!(f.contains("[Desktop Action a1]\nName=Fav\nExec=\"/opt/my app/pt\" --action open-preset --preset \"Mix\"\n"));
}

fn filtered(label: &str, action: &str) -> QuickLaunchEntry {
    QuickLaunchEntry {
        folders: vec!["/home/me/Pics/".into(), "/mnt/it's".into(), " ".into()],
        ..entry(label, action, &["folder", "folderBackground"])
    }
}

#[test]
fn folder_guard() {
    assert_eq!(
        folders_of(&filtered("R", "pick-folder")),
        vec!["/home/me/Pics", "/mnt/it's"]
    );
    assert_eq!(guard_check(&entry("R", "pick-folder", &["folder"])), "");
    let g = guard_check(&filtered("R", "pick-folder"));
    assert!(g.contains("for f in '/home/me/Pics' '/mnt/it'\\''s'; do"));
    assert!(g.contains(
        "notify-send 'Laby'\\''s PowerToys' '\"R\" is only available in its chosen folders.'"
    ));
    assert!(g.ends_with("exit 0; }"));
    // Unfiltered entries are untouched.
    let plain = entry("R", "pick-folder", &["folder"]);
    assert_eq!(
        guarded_command(&plain, "/pt", shell_quote, "%f"),
        command(&plain, "/pt", shell_quote, "%f")
    );
}

#[test]
fn folder_guard_in_each_manager() {
    let e = filtered("R", "randomise-folder");
    let n = nautilus_script(&e, "/pt");
    assert!(n.contains("p=$dir\np=$(readlink -f"));
    assert!(n.ends_with("exit 0; }\nexec '/pt' --action randomise-folder --path \"$dir\"\n"));
    let p = nautilus_script(&filtered("P", "open-preset"), "/pt");
    assert!(
        p.starts_with("#!/bin/bash\n")
            && p.ends_with("exec '/pt' --action open-preset --preset ''\n")
    );
    // Nemo: sh -c '<script>' _ %F, script single quotes re-escaped for the outer quoting.
    let nemo = nemo_action(&e, "/pt", false);
    assert!(nemo.contains("Exec=sh -c 'p=$1; [ -d \"$p\" ] || p=$(dirname -- \"$p\"); "));
    assert!(nemo.contains("exec '\\''/pt'\\'' --action randomise-folder --path \"$p\"' _ %F\n"));
    assert!(nemo_action(&e, "/pt", true).contains("' _ %P\n"));
    // Dolphin: Exec quoting escapes $ and " and doubles backslashes for the key file.
    let d = dolphin_file(&[&e], "/pt");
    assert!(d.contains("Exec=sh -c \"p=\\\\$1; [ -d \\\\\"\\\\$p\\\\\" ]"));
    assert!(d.contains("\" _ %f\n"));
    // Thunar: XML escaped.
    let t = thunar_action(&e, "/pt", 1);
    assert!(
        t.contains("<command>sh -c 'p=$1; [ -d &quot;$p&quot; ]") && t.contains("2&gt;/dev/null")
    );
    assert!(t.contains("' _ %f</command>"));
    // Presets get the same wrapper.
    let pf = presets_desktop_file(&[&entry("Fav", "open-preset", &["desktop"])], "/pt");
    assert!(!pf.contains("sh -c"));
    let dp = dolphin_file(&[&filtered("P", "open-preset")], "/pt");
    assert!(dp.contains("sh -c ") && dp.contains("--preset"));
}

#[test]
fn names_and_validation() {
    let a = entry("a/b", "pick-folder", &["folder"]);
    let b = entry("a/b", "pick-folder", &["folder"]);
    assert_eq!(script_names(&[&a, &b]), vec!["a_b", "a_b (2)"]);
    assert!(check_entry(&entry("x", "nope", &[])).is_err());
    assert!(check_entry(&entry("x", "open-preset", &[])).is_err());
    assert!(check_entry(&entry("x", "pick-folder", &[])).is_ok());
}

#[test]
fn apply_and_remove_against_test_roots() {
    let base = std::env::temp_dir().join("labys-powertoys-test-linux");
    let _ = std::fs::remove_dir_all(&base);
    let roots = Roots {
        data: base.join("data"),
        config: base.join("config"),
    };
    std::fs::create_dir_all(roots.thunar().parent().unwrap()).unwrap();
    std::fs::write(
        roots.thunar(),
        "<actions>\n<action>\n<unique-id>9-9</unique-id>\n</action>\n</actions>\n",
    )
    .unwrap();

    let a = entry("Rand", "randomise-folder", &["folder", "folderBackground"]);
    let b = preset("Fav", "Mix", &["desktop", "folder"]);
    apply_in(&roots, "/pt", &[a, b]).unwrap();
    assert!(roots.nautilus().join("Rand").is_file());
    assert!(roots.nautilus().join("Fav").is_file());
    assert!(roots.dolphin().is_file());
    assert!(roots.nemo().join("labys-powertoys-1.nemo_action").is_file());
    assert!(roots
        .nemo()
        .join("labys-powertoys-1-bg.nemo_action")
        .is_file());
    assert!(roots.nemo().join("labys-powertoys-2.nemo_action").is_file());
    assert!(roots.presets().is_file());
    let uca = std::fs::read_to_string(roots.thunar()).unwrap();
    assert!(uca.contains("9-9") && uca.contains("labys-powertoys-2"));

    remove_in(&roots).unwrap();
    assert!(!roots.nautilus().exists() && !roots.dolphin().exists() && !roots.presets().exists());
    assert_eq!(std::fs::read_dir(roots.nemo()).unwrap().count(), 0);
    let uca = std::fs::read_to_string(roots.thunar()).unwrap();
    assert!(uca.contains("9-9") && !uca.contains("labys-powertoys"));
    let _ = std::fs::remove_dir_all(&base);
}
