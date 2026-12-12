//! A launcher `.desktop` file for preset entries.
//!
//! A `.desktop` file is the freedesktop standard description of an application: name, the
//! command to run (`Exec`) and optional `[Desktop Action]` groups that desktops show in the
//! launcher's right-click menu. Dropping one in `~/.local/share/applications/` makes preset
//! entries (which need no folder) reachable from the app launcher and dock on every desktop.
//! See https://specifications.freedesktop.org/desktop-entry-spec/latest/

use super::command::{command, desktop_quote, desktop_value};
use super::MENU_TITLE;
use crate::models::settings::QuickLaunchEntry;

/// Launcher file whose `Actions=` are the preset entries.
pub(crate) fn presets_desktop_file(entries: &[&QuickLaunchEntry], exe: &str) -> String {
    let ids: String = (1..=entries.len()).map(|i| format!("a{i};")).collect();
    let mut out = format!(
        "[Desktop Entry]\nType=Application\nName={MENU_TITLE}\nExec={}\nCategories=Utility;\nNoDisplay=false\nActions={ids}\n",
        desktop_quote(exe)
    );
    for (i, e) in entries.iter().enumerate() {
        out.push_str(&format!(
            "\n[Desktop Action a{}]\nName={}\nExec={}\n",
            i + 1,
            desktop_value(&e.label),
            command(e, exe, desktop_quote, "")
        ));
    }
    out
}
