//! Nautilus (GNOME Files): one executable script per entry.
//!
//! Nautilus lists every executable file in `~/.local/share/nautilus/scripts/` under a
//! "Scripts" submenu (we use a subfolder named after the app) and runs it with the selection
//! in environment variables such as `NAUTILUS_SCRIPT_SELECTED_FILE_PATHS`. There is no other
//! registration step, the file just has to be executable.
//! See https://help.gnome.org/users/nautilus/stable/files-scripts.html (not a stable API).

use super::command::{command, guard_check, shell_quote};
use crate::models::settings::QuickLaunchEntry;
use crate::quick_launch::is_preset_action;

/// Nautilus script. Uses the first selected path, else the folder being viewed.
pub(crate) fn nautilus_script(e: &QuickLaunchEntry, exe: &str) -> String {
    let guard = guard_check(e);
    if is_preset_action(&e.action) && guard.is_empty() {
        return format!("#!/bin/sh\nexec {}\n", command(e, exe, shell_quote, ""));
    }
    let run = command(e, exe, shell_quote, "\"$dir\"");
    let guard = if guard.is_empty() {
        String::new()
    } else {
        format!("p=$dir\n{guard}\n")
    };
    format!(
        r#"#!/bin/bash
dir=$(printf '%s\n' "$NAUTILUS_SCRIPT_SELECTED_FILE_PATHS" | head -n 1)
if [ -z "$dir" ] && [ -n "$NAUTILUS_SCRIPT_CURRENT_URI" ]; then
  uri=${{NAUTILUS_SCRIPT_CURRENT_URI#file://}}
  dir=$(printf '%b' "$(printf '%s' "$uri" | sed -e 's/\\/\\\\/g' -e 's/%\(..\)/\\x\1/g')")
fi
[ -n "$dir" ] || dir=$PWD
[ -d "$dir" ] || dir=$(dirname -- "$dir")
{guard}exec {run}
"#
    )
}

fn sanitise_file_name(label: &str) -> String {
    let cleaned: String = label
        .chars()
        .map(|c| if c.is_control() || c == '/' { '_' } else { c })
        .collect();
    let cleaned = cleaned.trim().trim_start_matches('.').trim();
    if cleaned.is_empty() {
        "entry".into()
    } else {
        cleaned.into()
    }
}

/// Unique, sanitised script names for the entries, in order. The script file name is the
/// label the user sees in the menu, so two entries with one label need a suffix.
pub(crate) fn script_names(entries: &[&QuickLaunchEntry]) -> Vec<String> {
    let mut used: Vec<String> = Vec::new();
    for e in entries {
        let base = sanitise_file_name(&e.label);
        let mut name = base.clone();
        let mut n = 2;
        while used.contains(&name) {
            name = format!("{base} ({n})");
            n += 1;
        }
        used.push(name);
    }
    used
}
