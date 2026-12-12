//! Command lines and quoting shared by every Linux file manager writer.
//!
//! Each file manager runs our entry through a different parser (sh, a `.desktop` Exec key,
//! XML), so each needs its own quoting. Getting this wrong means a folder called `it's` or
//! `100%` breaks the menu item, or worse, runs part of its name as a command.

use super::MENU_TITLE;
use crate::models::settings::QuickLaunchEntry;
use crate::quick_launch::is_preset_action;

/// Single quotes for sh: `it's` becomes `'it'\''s'`.
pub(crate) fn shell_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}

/// One argument of a .desktop `Exec` line: Exec quoting (double quotes, `"` `` ` `` `$` `\`
/// escaped, `%%` for a literal %), then the key file escaping of backslashes and newlines.
/// See https://specifications.freedesktop.org/desktop-entry-spec/latest/exec-variables.html
pub(crate) fn desktop_quote(s: &str) -> String {
    let mut out = String::from('"');
    for c in s.chars() {
        match c {
            '"' | '`' | '$' | '\\' => {
                out.push('\\');
                out.push(c);
            }
            '%' => out.push_str("%%"),
            _ => out.push(c),
        }
    }
    out.push('"');
    out.replace('\\', "\\\\").replace('\n', "\\n")
}

/// A plain key file value (Name=...).
pub(crate) fn desktop_value(s: &str) -> String {
    s.replace('\\', "\\\\")
        .replace('\n', "\\n")
        .replace('\r', "")
}

pub(crate) fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// `exe --action X --path <path_token>` or `exe --action X --preset <name>`.
/// `path_token` is whatever the file manager substitutes (`%f`, `%F`, `$dir`).
pub(crate) fn command(
    e: &QuickLaunchEntry,
    exe: &str,
    quote: fn(&str) -> String,
    path_token: &str,
) -> String {
    let target = if is_preset_action(&e.action) {
        format!("--preset {}", quote(e.preset.as_deref().unwrap_or("")))
    } else {
        format!("--path {path_token}")
    };
    format!("{} --action {} {target}", quote(exe), e.action)
}

/// The entry's folders without trailing slashes ("/" becomes "", so it matches everything).
pub(crate) fn folders_of(e: &QuickLaunchEntry) -> Vec<String> {
    e.folders
        .iter()
        .map(|f| f.trim().trim_end_matches('/').to_string())
        .filter(|f| !f.is_empty() || e.folders.iter().any(|x| x.trim() == "/"))
        .collect()
}

/// sh statements that exit quietly (with a notification when possible) unless `$p`, a directory,
/// is one of the entry's folders or inside one. Empty when the entry applies everywhere.
///
/// Unlike Windows, Linux file managers cannot hide an item per folder, so the check runs when
/// the item is clicked.
pub(crate) fn guard_check(e: &QuickLaunchEntry) -> String {
    let folders = folders_of(e);
    if folders.is_empty() {
        return String::new();
    }
    let list: Vec<String> = folders.iter().map(|f| shell_quote(f)).collect();
    let message = format!("\"{}\" is only available in its chosen folders.", e.label);
    format!(
        "p=$(readlink -f -- \"$p\" 2>/dev/null || printf '%s' \"$p\"); ok=; for f in {}; do case \"$p\" in \"$f\"|\"$f\"/*) ok=1;; esac; done; [ -n \"$ok\" ] || {{ command -v notify-send >/dev/null 2>&1 && notify-send {} {}; exit 0; }}",
        list.join(" "),
        shell_quote(MENU_TITLE),
        shell_quote(&message)
    )
}

/// The Exec command of a file manager entry. With folders it becomes
/// `sh -c '<check; exec command>' _ <token>`, otherwise the plain command.
pub(crate) fn guarded_command(
    e: &QuickLaunchEntry,
    exe: &str,
    quote: fn(&str) -> String,
    token: &str,
) -> String {
    let guard = guard_check(e);
    if guard.is_empty() {
        return command(e, exe, quote, token);
    }
    let script = format!(
        "p=$1; [ -d \"$p\" ] || p=$(dirname -- \"$p\"); {guard}; exec {}",
        command(e, exe, shell_quote, "\"$p\"")
    );
    format!("sh -c {} _ {token}", quote(&script))
}
