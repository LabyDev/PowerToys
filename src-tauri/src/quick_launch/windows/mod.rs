//! Windows side of quick launch: Explorer context menu (HKCU), Start Menu `.lnk` hotkeys,
//! resolving the folder of the Explorer window in front, and restarting Explorer.
//!
//! Layout (one responsibility per file):
//! - `registry`  small HKCU registry wrapper
//! - `shellext`  installs and registers the shell extension DLL
//! - `shortcuts` `.lnk` files that carry the global hotkeys
//! - `folder`    `from-explorer`: which folder is the front Explorer window showing
//! - `explorer`  detects when Explorer holds an old DLL and restarts it
//!
//! This file ties them together into apply / remove and writes `quicklaunch.json`, the file
//! the DLL reads on every right-click. Long explanation: `docs/quick-launch-windows.md`.

pub(crate) mod explorer;
pub(crate) mod folder;
pub(crate) mod registry;
pub(crate) mod shellext;
pub(crate) mod shortcuts;

use super::{check_entry, config_json};
use crate::models::settings::{QuickLaunchApplyResult, QuickLaunchEntry};
use std::path::{Path, PathBuf};

pub(crate) use explorer::restart_explorer;
pub(crate) use folder::explorer_folder;

const SHORTCUT_FOLDER: &str = "Laby's PowerToys";
const IDENTIFIER: &str = "eu.laby.powertoys";

/// Where things are written; injectable so tests never touch the real keys or Start Menu.
pub struct Roots {
    pub(crate) classes: String,
    pub(crate) approved: String,
    pub(crate) shortcuts: PathBuf,
    pub(crate) shellext_dir: PathBuf,
    pub(crate) config: PathBuf,
}

impl Roots {
    fn real() -> Result<Self, String> {
        let var = |n: &str| {
            std::env::var_os(n)
                .map(PathBuf::from)
                .ok_or(format!("{n} is not set"))
        };
        let appdata = var("APPDATA")?;
        Ok(Self {
            classes: shellext::CLASSES.into(),
            approved: shellext::APPROVED.into(),
            shortcuts: appdata
                .join(r"Microsoft\Windows\Start Menu\Programs")
                .join(SHORTCUT_FOLDER),
            shellext_dir: var("LOCALAPPDATA")?.join(IDENTIFIER).join("shellext"),
            config: appdata.join(IDENTIFIER).join("quicklaunch.json"),
        })
    }
}

/// Temp file plus rename, so the DLL never reads a half written file.
pub(crate) fn write_config(
    roots: &Roots,
    exe: &str,
    entries: &[QuickLaunchEntry],
) -> Result<(), String> {
    let dir = roots.config.parent().ok_or("invalid config path")?;
    std::fs::create_dir_all(dir).map_err(|e| format!("create {}: {e}", dir.display()))?;
    let tmp = roots.config.with_extension("json.tmp");
    std::fs::write(&tmp, config_json(exe, entries))
        .map_err(|e| format!("write {}: {e}", tmp.display()))?;
    std::fs::rename(&tmp, &roots.config)
        .map_err(|e| format!("replace {}: {e}", roots.config.display()))
}

/// Rewrites the config only (called when settings are saved and at startup).
pub fn sync_config(entries: &[QuickLaunchEntry]) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    write_config(&Roots::real()?, &exe.to_string_lossy(), entries)
}

/// Installs the DLL, registers it, writes the config and hotkeys. Returns the installed DLL path.
pub(crate) fn apply_in(
    roots: &Roots,
    exe: &str,
    dll_source: &Path,
    entries: &[QuickLaunchEntry],
) -> Result<PathBuf, String> {
    entries.iter().try_for_each(check_entry)?;
    let dll = shellext::install_dll(roots, dll_source)?;
    shellext::remove_old_verbs(roots)?;
    shortcuts::remove_shortcuts(roots)?;
    shellext::register_shellext(roots, &dll)?;
    write_config(roots, exe, entries)?;
    shortcuts::write_shortcuts(roots, exe, entries)?;
    Ok(dll)
}

pub(crate) fn remove_in(roots: &Roots, exe: &str) -> Result<(), String> {
    shellext::remove_old_verbs(roots)?;
    shellext::unregister_shellext(roots)?;
    shortcuts::remove_shortcuts(roots)?;
    shellext::delete_copies(&roots.shellext_dir, None);
    write_config(roots, exe, &[])
}

/// Apply for real. After registering, checks whether a running Explorer still has an older
/// copy of the DLL loaded, which only a restart of Explorer fixes.
pub fn apply(
    resource_dir: Option<PathBuf>,
    entries: &[QuickLaunchEntry],
) -> Result<QuickLaunchApplyResult, String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let result = apply_in(
        &Roots::real()?,
        &exe.to_string_lossy(),
        &shellext::dll_source(resource_dir),
        entries,
    );
    shellext::notify_shell();

    let dll = result?;
    let registered = dll
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    Ok(QuickLaunchApplyResult {
        explorer_restart_needed: explorer::explorer_restart_needed(&registered),
    })
}

pub fn remove() -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let result = remove_in(&Roots::real()?, &exe.to_string_lossy());
    shellext::notify_shell();
    result
}
