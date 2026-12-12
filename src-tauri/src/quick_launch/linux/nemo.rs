//! Nemo (Cinnamon): one `.nemo_action` file per entry and menu.
//!
//! Nemo reads every `*.nemo_action` in `~/.local/share/nemo/actions/`. `Selection=s` shows the
//! action when one item is selected (and `Extensions=dir;` limits it to folders), while
//! `Selection=none` shows it on the empty background of a folder view. `%F` is the selected
//! path and `%P` the folder being viewed.
//! See the Nemo actions README: https://github.com/linuxmint/nemo/blob/master/files/usr/share/nemo/actions/sample.nemo_action

use super::command::{desktop_value, guarded_command, shell_quote};
use crate::models::settings::QuickLaunchEntry;

/// Nemo action; `background` acts on the folder being viewed (%P), else on the selected folder (%F).
pub(crate) fn nemo_action(e: &QuickLaunchEntry, exe: &str, background: bool) -> String {
    let (token, selection) = if background {
        ("%P", "none")
    } else {
        ("%F", "s")
    };
    let extensions = if background { "" } else { "Extensions=dir;\n" };
    format!(
        "[Nemo Action]\nName={}\nExec={}\nSelection={selection}\n{extensions}",
        desktop_value(&e.label),
        guarded_command(e, exe, shell_quote, token)
    )
}
