//! Global hotkeys through Start Menu shortcuts (`.lnk` files).
//!
//! Windows lets any shortcut carry a hotkey (right click a shortcut, Properties, "Shortcut
//! key"). Explorer registers the hotkey for every shortcut in the Start Menu, so a shortcut
//! with a hotkey that launches `app.exe --action ...` gives us system wide hotkeys with no
//! background process and no hotkey code of our own. The cost is that Windows only accepts
//! Ctrl+Alt (optionally Shift) plus one key.
//!
//! We create the shortcuts through the `IShellLinkW` COM interface (the object behind every
//! `.lnk`) and save them with `IPersistFile`, the standard COM "save me to disk" interface.
//! See https://learn.microsoft.com/windows/win32/shell/links

use super::Roots;
use crate::models::settings::QuickLaunchEntry;
use crate::quick_launch::is_preset_action;
use windows::core::{Interface, HSTRING};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoUninitialize, IPersistFile, CLSCTX_INPROC_SERVER,
    COINIT_APARTMENTTHREADED,
};
use windows::Win32::UI::Shell::{IShellLinkW, ShellLink};

/// Quotes one argument so CommandLineToArgvW (and Rust's argv parser) read it back unchanged.
pub(crate) fn quote_arg(s: &str) -> String {
    let mut out = String::from('"');
    let mut backslashes = 0;
    for c in s.chars() {
        match c {
            '\\' => {
                backslashes += 1;
                out.push(c);
            }
            '"' => {
                out.extend(std::iter::repeat_n('\\', backslashes + 1));
                out.push('"');
                backslashes = 0;
            }
            _ => {
                backslashes = 0;
                out.push(c);
            }
        }
    }
    out.extend(std::iter::repeat_n('\\', backslashes));
    out.push('"');
    out
}

/// Arguments for a preset action: `--action <a> --preset "<name>"`.
fn preset_args(e: &QuickLaunchEntry) -> String {
    format!(
        "--action {} --preset {}",
        e.action,
        quote_arg(e.preset.as_deref().unwrap_or(""))
    )
}

/// Arguments for the hotkey shortcut (the exe goes into SetPath). Folder actions use
/// `from-explorer`, which asks the Explorer window in front which folder it shows.
pub(crate) fn hotkey_args(e: &QuickLaunchEntry) -> String {
    if is_preset_action(&e.action) {
        preset_args(e)
    } else {
        format!("--action from-explorer --then {}", e.action)
    }
}

/// "Ctrl+Alt+K" / "Ctrl+Shift+Alt+F5" to the WORD IShellLink::SetHotkey wants:
/// low byte = virtual key, high byte = HOTKEYF_* flags. Ctrl and Alt are required.
pub(crate) fn hotkey_to_word(s: &str) -> Option<u16> {
    let (mut shift, mut ctrl, mut alt) = (false, false, false);
    let mut vk = None;
    for part in s.split('+').map(str::trim) {
        match part.to_ascii_lowercase().as_str() {
            "ctrl" | "control" => ctrl = true,
            "shift" => shift = true,
            "alt" => alt = true,
            _ => {
                if vk.is_some() {
                    return None;
                }
                let mut chars = part.chars();
                let first = chars.next()?;
                vk = if chars.next().is_none() && first.is_ascii_alphanumeric() {
                    Some(first.to_ascii_uppercase() as u16)
                } else {
                    let n: u16 = part.strip_prefix(['F', 'f'])?.parse().ok()?;
                    (1..=24).contains(&n).then_some(0x70 + n - 1)
                };
                vk?;
            }
        }
    }
    if !(ctrl && alt) {
        return None;
    }
    let flags = u16::from(shift) | (u16::from(ctrl) << 1) | (u16::from(alt) << 2);
    Some(vk? | (flags << 8))
}

pub(crate) fn sanitise_file_name(label: &str) -> String {
    let cleaned: String = label
        .chars()
        .map(|c| {
            if c.is_control() || "<>:\"/\\|?*".contains(c) {
                '_'
            } else {
                c
            }
        })
        .collect();
    let cleaned = cleaned.trim().trim_end_matches('.').trim();
    if cleaned.is_empty() {
        "entry".into()
    } else {
        cleaned.into()
    }
}

/// Keeps COM initialised on this thread for as long as it lives.
///
/// COM (Component Object Model) is how Windows exposes shell objects such as shortcuts and
/// Explorer windows; a thread must call CoInitializeEx before using it.
pub(crate) struct Com(bool);

impl Com {
    pub(crate) fn init() -> Self {
        // SAFETY: plain COM initialisation with no pointers. It fails with RPC_E_CHANGED_MODE on
        // a thread already set up as MTA; COM still works then, we just must not uninitialise.
        Com(unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.is_ok())
    }
}

impl Drop for Com {
    fn drop(&mut self) {
        if self.0 {
            // SAFETY: balances the successful CoInitializeEx in `init` on this same thread.
            unsafe { CoUninitialize() }
        }
    }
}

pub(crate) fn remove_shortcuts(roots: &Roots) -> Result<(), String> {
    match std::fs::remove_dir_all(&roots.shortcuts) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
            Err(format!("remove {}: {e}", roots.shortcuts.display()))
        }
        _ => Ok(()),
    }
}

/// Writes one `.lnk` per entry that has a hotkey into our Start Menu folder.
pub(crate) fn write_shortcuts(
    roots: &Roots,
    exe: &str,
    entries: &[QuickLaunchEntry],
) -> Result<(), String> {
    let with_hotkey: Vec<_> = entries
        .iter()
        .filter_map(|e| {
            e.hotkey
                .as_deref()
                .filter(|h| !h.is_empty())
                .map(|h| (e, h))
        })
        .collect();
    if with_hotkey.is_empty() {
        return Ok(());
    }
    std::fs::create_dir_all(&roots.shortcuts)
        .map_err(|e| format!("create {}: {e}", roots.shortcuts.display()))?;

    let _com = Com::init();
    let mut used: Vec<String> = Vec::new();
    for (e, hotkey) in with_hotkey {
        let word = hotkey_to_word(hotkey)
            .ok_or_else(|| format!("\"{}\": invalid hotkey \"{hotkey}\"", e.label))?;

        // Two entries with one label must not overwrite each other's file.
        let base = sanitise_file_name(&e.label);
        let mut name = base.clone();
        let mut n = 2;
        while used.contains(&name.to_lowercase()) {
            name = format!("{base} ({n})");
            n += 1;
        }
        used.push(name.to_lowercase());

        let file = roots.shortcuts.join(format!("{name}.lnk"));
        let link = || -> windows::core::Result<()> {
            // SAFETY: COM is initialised above, and every string handed to the link is an
            // HSTRING that lives until the call returns.
            unsafe {
                let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
                link.SetPath(&HSTRING::from(exe))?;
                link.SetArguments(&HSTRING::from(hotkey_args(e)))?;
                link.SetIconLocation(&HSTRING::from(exe), 0)?;
                link.SetDescription(&HSTRING::from(e.label.as_str()))?;
                link.SetHotkey(word)?;
                link.cast::<IPersistFile>()?
                    .Save(&HSTRING::from(file.as_path()), true)
            }
        };
        link().map_err(|err| format!("create shortcut {}: {err}", file.display()))?;
    }
    Ok(())
}
