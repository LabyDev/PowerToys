//! Linux side of quick launch: file manager entries for Nautilus, Dolphin, Nemo and Thunar,
//! plus a launcher file for preset entries.
//!
//! Every file manager has its own mechanism, so there is one file per manager (see each for
//! the format). The generators are plain string functions so they also run, and are tested, on
//! other platforms. This file decides where files go (XDG directories), writes and removes them.

mod command;
mod desktop;
mod dolphin;
mod nautilus;
mod nemo;
mod thunar;

use crate::models::settings::QuickLaunchEntry;
use crate::quick_launch::{check_entry, is_preset_action};
use command::{command as build_command, shell_quote};
use std::path::{Path, PathBuf};

#[cfg(test)]
mod tests;

pub(crate) const MENU_TITLE: &str = "Laby's PowerToys";
/// Prefix of every file and Thunar action we create, so removal never touches foreign ones.
pub(crate) const ID_PREFIX: &str = "labys-powertoys-";
const DOLPHIN_FILE: &str = "labys-powertoys.desktop";
const PRESETS_FILE: &str = "labys-powertoys-presets.desktop";

/// Where things are written; injectable so tests never touch the real home directory.
///
/// Follows the XDG base directory spec: `$XDG_DATA_HOME` (default `~/.local/share`) for data
/// and `$XDG_CONFIG_HOME` (default `~/.config`) for config.
/// See https://specifications.freedesktop.org/basedir-spec/latest/
pub(crate) struct Roots {
    pub(crate) data: PathBuf,
    pub(crate) config: PathBuf,
}

impl Roots {
    fn real() -> Result<Self, String> {
        let home = std::env::var_os("HOME")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute());
        let pick = |var: &str, fallback: &str| -> Result<PathBuf, String> {
            match std::env::var_os(var)
                .map(PathBuf::from)
                .filter(|p| p.is_absolute())
            {
                Some(p) => Ok(p),
                None => home
                    .clone()
                    .map(|h| h.join(fallback))
                    .ok_or_else(|| "HOME is not set".to_string()),
            }
        };
        Ok(Self {
            data: pick("XDG_DATA_HOME", ".local/share")?,
            config: pick("XDG_CONFIG_HOME", ".config")?,
        })
    }

    pub(crate) fn nautilus(&self) -> PathBuf {
        self.data.join("nautilus/scripts").join(MENU_TITLE)
    }
    pub(crate) fn dolphin(&self) -> PathBuf {
        self.data.join("kio/servicemenus").join(DOLPHIN_FILE)
    }
    pub(crate) fn nemo(&self) -> PathBuf {
        self.data.join("nemo/actions")
    }
    pub(crate) fn thunar(&self) -> PathBuf {
        self.config.join("Thunar/uca.xml")
    }
    pub(crate) fn presets(&self) -> PathBuf {
        self.data.join("applications").join(PRESETS_FILE)
    }
}

fn shows_in(e: &QuickLaunchEntry, target: &str) -> bool {
    e.show_in.iter().any(|s| s == target)
}

fn in_folder_menu(e: &QuickLaunchEntry) -> bool {
    shows_in(e, "folder") || shows_in(e, "folderBackground")
}

// ---------- files ----------

fn write_file(path: &Path, content: &str, executable: bool) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("create {}: {e}", dir.display()))?;
    }
    std::fs::write(path, content).map_err(|e| format!("write {}: {e}", path.display()))?;
    #[cfg(unix)]
    if executable {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755))
            .map_err(|e| format!("chmod {}: {e}", path.display()))?;
    }
    #[cfg(not(unix))]
    let _ = executable;
    Ok(())
}

fn remove_path(path: &Path) -> Result<(), String> {
    let result = if path.is_dir() {
        std::fs::remove_dir_all(path)
    } else {
        std::fs::remove_file(path)
    };
    match result {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
            Err(format!("remove {}: {e}", path.display()))
        }
        _ => Ok(()),
    }
}

fn remove_thunar(roots: &Roots) -> Result<(), String> {
    let path = roots.thunar();
    let Ok(existing) = std::fs::read_to_string(&path) else {
        return Ok(());
    };
    let stripped = thunar::strip_our_thunar_actions(&existing);
    if stripped != existing {
        write_file(&path, &stripped, false)?;
    }
    Ok(())
}

pub(crate) fn remove_in(roots: &Roots) -> Result<(), String> {
    remove_path(&roots.nautilus())?;
    remove_path(&roots.dolphin())?;
    remove_path(&roots.presets())?;
    if let Ok(dir) = std::fs::read_dir(roots.nemo()) {
        for f in dir.flatten() {
            if f.file_name().to_string_lossy().starts_with(ID_PREFIX) {
                remove_path(&f.path())?;
            }
        }
    }
    remove_thunar(roots)
}

/// Removes our old files, then writes one set per file manager. Starting from a clean slate
/// means deleted or renamed entries never leave stale menu items behind.
pub(crate) fn apply_in(
    roots: &Roots,
    exe: &str,
    entries: &[QuickLaunchEntry],
) -> Result<(), String> {
    entries.iter().try_for_each(check_entry)?;
    remove_in(roots)?;

    // ---- Nautilus and Dolphin ----
    let folder: Vec<&QuickLaunchEntry> = entries.iter().filter(|e| in_folder_menu(e)).collect();
    if !folder.is_empty() {
        for (e, name) in folder.iter().zip(nautilus::script_names(&folder)) {
            let script = nautilus::nautilus_script(e, exe);
            write_file(&roots.nautilus().join(name), &script, true)?;
        }
        write_file(&roots.dolphin(), &dolphin::dolphin_file(&folder, exe), true)?;
    }

    // ---- Nemo ----
    for (i, e) in entries.iter().enumerate() {
        let n = i + 1;
        let nemo = |suffix: &str, bg: bool| {
            write_file(
                &roots
                    .nemo()
                    .join(format!("{ID_PREFIX}{n}{suffix}.nemo_action")),
                &nemo::nemo_action(e, exe, bg),
                false,
            )
        };
        if shows_in(e, "folder") {
            nemo("", false)?;
        }
        if shows_in(e, "folderBackground") {
            nemo("-bg", true)?;
        }
    }

    // ---- Thunar ----
    // Thunar has no folder background menu, so only "folder" entries apply.
    let thunar: Vec<String> = entries
        .iter()
        .enumerate()
        .filter(|(_, e)| shows_in(e, "folder"))
        .map(|(i, e)| thunar::thunar_action(e, exe, i + 1))
        .collect();
    if !thunar.is_empty() {
        let path = roots.thunar();
        let existing = std::fs::read_to_string(&path).unwrap_or_default();
        write_file(&path, &thunar::merge_thunar(&existing, &thunar), false)?;
    }

    // ---- Launcher (presets) ----
    let presets: Vec<&QuickLaunchEntry> = entries
        .iter()
        .filter(|e| is_preset_action(&e.action))
        .collect();
    if !presets.is_empty() {
        let file = desktop::presets_desktop_file(&presets, exe);
        write_file(&roots.presets(), &file, true)?;
    }
    Ok(())
}

/// The AppImage itself when running from one, else the current executable.
/// Inside an AppImage `current_exe` points into a temporary mount that vanishes on exit.
fn exe_path() -> Result<String, String> {
    if let Some(p) = std::env::var_os("APPIMAGE").filter(|p| !p.is_empty()) {
        return Ok(p.to_string_lossy().into_owned());
    }
    Ok(std::env::current_exe()
        .map_err(|e| e.to_string())?
        .to_string_lossy()
        .into_owned())
}

pub fn apply(entries: &[QuickLaunchEntry]) -> Result<(), String> {
    apply_in(&Roots::real()?, &exe_path()?, entries)
}

pub fn remove() -> Result<(), String> {
    remove_in(&Roots::real()?)
}

/// The command to bind to a key in the desktop's keyboard settings. Preset entries only,
/// since `from-explorer` does not exist on Linux.
pub fn hotkey_command(e: &QuickLaunchEntry) -> Result<String, String> {
    check_entry(e)?;
    if !is_preset_action(&e.action) {
        return Err("Hotkeys on Linux only support preset entries".into());
    }
    Ok(build_command(e, &exe_path()?, shell_quote, ""))
}
