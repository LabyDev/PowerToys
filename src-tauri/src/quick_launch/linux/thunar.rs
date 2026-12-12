//! Thunar (Xfce): custom actions inside the user's shared `uca.xml`.
//!
//! Thunar keeps all "custom actions" in one file, `~/.config/Thunar/uca.xml`, which users also
//! edit by hand and through Thunar's own settings dialog. We must therefore never rewrite the
//! file: we only remove our own `<action>` blocks (recognised by the `labys-powertoys-` prefix
//! of their `<unique-id>`) and add new ones, leaving everything else byte for byte.
//! See https://docs.xfce.org/xfce/thunar/custom-actions

use super::command::{guarded_command, shell_quote, xml_escape};
use super::{ID_PREFIX, MENU_TITLE};
use crate::models::settings::QuickLaunchEntry;

pub(crate) fn thunar_action(e: &QuickLaunchEntry, exe: &str, n: usize) -> String {
    format!(
        "<action>\n\t<icon></icon>\n\t<name>{}</name>\n\t<unique-id>{ID_PREFIX}{n}</unique-id>\n\t<command>{}</command>\n\t<description>{}</description>\n\t<patterns>*</patterns>\n\t<directories/>\n</action>\n",
        xml_escape(&e.label),
        xml_escape(&guarded_command(e, exe, shell_quote, "%f")),
        xml_escape(MENU_TITLE)
    )
}

/// Removes every `<action>` whose unique-id starts with our prefix, leaving the rest byte for byte.
pub(crate) fn strip_our_thunar_actions(xml: &str) -> String {
    let mut out = String::with_capacity(xml.len());
    let mut rest = xml;
    while let Some(start) = rest.find("<action>") {
        let Some(len) = rest[start..].find("</action>") else {
            break;
        };
        let end = start + len + "</action>".len();
        let block = &rest[start..end];
        let ours = block
            .split_once("<unique-id>")
            .is_some_and(|(_, id)| id.trim_start().starts_with(ID_PREFIX));
        if ours {
            // Drop the indentation before it and the line break after it.
            out.push_str(rest[..start].trim_end_matches([' ', '\t']));
            rest = rest[end..]
                .strip_prefix("\r\n")
                .or_else(|| rest[end..].strip_prefix('\n'))
                .unwrap_or(&rest[end..]);
        } else {
            out.push_str(&rest[..end]);
            rest = &rest[end..];
        }
    }
    out.push_str(rest);
    out
}

/// `existing` uca.xml with our actions replaced by `ours` (each ending in a newline).
pub(crate) fn merge_thunar(existing: &str, ours: &[String]) -> String {
    let stripped = strip_our_thunar_actions(existing);
    let block: String = ours.concat();
    if let Some(pos) = stripped.rfind("</actions>") {
        let mut s = stripped.clone();
        s.insert_str(pos, &block);
        return s;
    }
    if let Some(pos) = stripped.rfind("<actions/>") {
        let mut s = stripped.clone();
        s.replace_range(
            pos..pos + "<actions/>".len(),
            &format!("<actions>\n{block}</actions>"),
        );
        return s;
    }
    format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<actions>\n{block}</actions>\n")
}
