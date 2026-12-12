//! Pure matching and command line helpers: which menu entries apply where, and how to
//! build the command line that launches the app.
//!
//! Used by `menu.rs` (to pick entries on right click and to build the command on click).
//! Deliberately contains no Windows calls so it can be unit tested (see `tests.rs`).

use serde::Deserialize;

/// The whole `quicklaunch.json` file: the app to launch plus the menu entries.
///
/// `#[serde(default)]` means missing fields fall back to empty values, so a half written
/// or older file never makes parsing fail.
#[derive(Deserialize, Clone, Debug, Default)]
#[serde(default)]
pub struct Config {
    /// Full path of the PowerToys executable to launch.
    pub exe: String,
    pub entries: Vec<Entry>,
}

/// One submenu item as configured in the app.
#[derive(Deserialize, Clone, Debug, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct Entry {
    /// Text shown in the menu.
    pub label: String,
    /// Command line arguments; `{path}` is replaced by the right clicked folder.
    pub args: Vec<String>,
    /// Where the entry shows: names from `Kind::as_str`.
    pub show_in: Vec<String>,
    /// Only show inside these folders (and their subfolders). Empty means everywhere.
    pub folders: Vec<String>,
}

/// What the user right clicked. Decided in `handler.rs`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    /// A folder icon.
    Folder,
    /// The empty space inside an open folder window.
    FolderBackground,
    /// The empty space on the desktop.
    Desktop,
}

impl Kind {
    /// The name used in the JSON `showIn` list.
    pub fn as_str(self) -> &'static str {
        match self {
            Kind::Folder => "folder",
            Kind::FolderBackground => "folderBackground",
            Kind::Desktop => "desktop",
        }
    }
}

/// Lower cases and uses backslashes with no trailing slash, so Windows paths compare equal
/// (Windows paths are case insensitive and accept both slash styles).
pub fn normalize(p: &str) -> String {
    let mut s = p.replace('/', "\\").to_lowercase();
    while s.ends_with('\\') {
        s.pop();
    }
    s
}

/// True if `target` is `folder` itself or inside it. The separator check stops `C:\foo`
/// from matching `C:\foobar`.
pub fn path_in_folder(target: &str, folder: &str) -> bool {
    let t = normalize(target);
    let f = normalize(folder);
    if f.is_empty() {
        return false;
    }
    t == f || (t.len() > f.len() && t.starts_with(&f) && t.as_bytes()[f.len()] == b'\\')
}

/// True if the entry is enabled for this kind of click and, when it has a folder list,
/// this location.
pub fn entry_applies(entry: &Entry, kind: Kind, target: &str) -> bool {
    if !entry.show_in.iter().any(|k| k == kind.as_str()) {
        return false;
    }
    entry.folders.is_empty() || entry.folders.iter().any(|f| path_in_folder(target, f))
}

/// All named entries that apply to this click, in config order.
pub fn applying<'a>(cfg: &'a Config, kind: Kind, target: &str) -> Vec<&'a Entry> {
    cfg.entries
        .iter()
        .filter(|e| !e.label.is_empty() && entry_applies(e, kind, target))
        .collect()
}

/// Quote one argument following CommandLineToArgvW rules (always quoted).
///
/// Backslashes only need doubling when they come right before a quote, which is what the
/// `backslashes` counter tracks.
pub fn quote_arg(a: &str) -> String {
    let mut out = String::from("\"");
    let mut backslashes = 0usize;
    for c in a.chars() {
        match c {
            '\\' => backslashes += 1,
            '"' => {
                out.extend(std::iter::repeat_n('\\', backslashes * 2 + 1));
                out.push('"');
                backslashes = 0;
            }
            _ => {
                out.extend(std::iter::repeat_n('\\', backslashes));
                out.push(c);
                backslashes = 0;
            }
        }
    }
    out.extend(std::iter::repeat_n('\\', backslashes * 2));
    out.push('"');
    out
}

/// Builds the full command line: quoted exe, then each argument with `{path}` substituted.
/// Quoting every part means paths with spaces or quotes cannot split into extra arguments.
pub fn build_command_line(exe: &str, args: &[String], path: &str) -> String {
    let mut line = quote_arg(exe);
    for a in args {
        line.push(' ');
        line.push_str(&quote_arg(&a.replace("{path}", path)));
    }
    line
}
