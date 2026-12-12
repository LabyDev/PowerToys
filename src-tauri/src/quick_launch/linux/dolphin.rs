//! Dolphin (KDE): one "service menu" file with a submenu of actions.
//!
//! KDE reads `.desktop` files from `~/.local/share/kio/servicemenus/`. A file of
//! `Type=Service` that lists `Actions=a1;a2;` and has a `[Desktop Action aN]` group per action
//! shows those actions in the right-click menu of the matching MIME type (here folders,
//! `inode/directory`). `X-KDE-Submenu` groups them under one title.
//! See https://develop.kde.org/docs/apps/dolphin/service-menus/

use super::command::{desktop_quote, desktop_value, guarded_command};
use super::MENU_TITLE;
use crate::models::settings::QuickLaunchEntry;

/// Dolphin service menu with one action per entry.
pub(crate) fn dolphin_file(entries: &[&QuickLaunchEntry], exe: &str) -> String {
    let ids: String = (1..=entries.len()).map(|i| format!("a{i};")).collect();
    let mut out = format!(
        "[Desktop Entry]\nType=Service\nMimeType=inode/directory;\nX-KDE-ServiceTypes=KonqPopupMenu/Plugin\nX-KDE-Submenu={MENU_TITLE}\nActions={ids}\n"
    );
    for (i, e) in entries.iter().enumerate() {
        out.push_str(&format!(
            "\n[Desktop Action a{}]\nName={}\nExec={}\n",
            i + 1,
            desktop_value(&e.label),
            guarded_command(e, exe, desktop_quote, "%f")
        ));
    }
    out
}
