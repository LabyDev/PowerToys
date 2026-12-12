//! Installs and registers the Explorer shell extension DLL (`labys_shellext.dll`).
//!
//! A shell extension is a COM DLL that Explorer loads into its own process to add items to
//! the right-click menu. COM objects are found by CLSID (a GUID): Windows looks up
//! `Software\Classes\CLSID\{guid}\InprocServer32` ("in process server") to learn which DLL
//! implements it. Then the "context menu handler" keys under `Directory`, `Directory\Background`
//! and `DesktopBackground` tell Explorer to ask that CLSID whenever those menus open.
//!
//! Two more pieces of Windows behaviour shape this file:
//! - Since Windows NT 4 Explorer only loads extensions listed in the `Approved` key, as a
//!   guard against random software hooking the shell.
//! - A DLL that is loaded cannot be overwritten, and Explorer keeps it loaded until it
//!   restarts. So every build is copied to a name containing a hash of its content
//!   (`labys_shellext-<hash>.dll`): a new build never collides with the old, still loaded, copy.
//!
//! See https://learn.microsoft.com/windows/win32/shell/context-menu-handlers and
//! https://learn.microsoft.com/windows/win32/shell/handlers#registering-shell-extension-handlers

use super::registry::{delete_tree, delete_value, Key};
use super::Roots;
use std::path::{Path, PathBuf};
use windows::Win32::UI::Shell::{SHChangeNotify, SHCNE_ASSOCCHANGED, SHCNF_IDLIST};

pub(crate) const MENU_NAME: &str = "LabysPowerToys";
pub(crate) const EXT_DESCRIPTION: &str = "Laby's PowerToys menu";
pub(crate) const CLASSES: &str = r"Software\Classes";
pub(crate) const APPROVED: &str =
    r"Software\Microsoft\Windows\CurrentVersion\Shell Extensions\Approved";
/// Our COM class id. Must match the one compiled into the DLL (`src-tauri/shellext`).
pub(crate) const CLSID: &str = "{381D8376-5377-4AD4-B0E4-FC3FF7AA0D15}";
pub(crate) const DLL_NAME: &str = "labys_shellext.dll";
/// Classes keys that carry our menu (the old static verbs and the new handler).
const SHELL_ROOTS: [&str; 3] = ["Directory", r"Directory\Background", "DesktopBackground"];

/// Static verbs written by earlier builds; always cleaned so upgrades do not show two menus.
pub(crate) fn remove_old_verbs(roots: &Roots) -> Result<(), String> {
    for base in SHELL_ROOTS {
        delete_tree(&format!(r"{}\{base}\shell\{MENU_NAME}", roots.classes))?;
    }
    Ok(())
}

pub(crate) fn unregister_shellext(roots: &Roots) -> Result<(), String> {
    for base in SHELL_ROOTS {
        delete_tree(&format!(
            r"{}\{base}\shellex\ContextMenuHandlers\{MENU_NAME}",
            roots.classes
        ))?;
    }
    delete_tree(&format!(r"{}\CLSID\{CLSID}", roots.classes))?;
    delete_value(&roots.approved, CLSID)
}

/// Writes the registry keys that make Explorer load `dll` for folder and desktop menus.
pub(crate) fn register_shellext(roots: &Roots, dll: &Path) -> Result<(), String> {
    // ---- The COM class: CLSID -> which DLL implements it ----
    let clsid = format!(r"{}\CLSID\{CLSID}", roots.classes);
    Key::create(&clsid)?.set("", EXT_DESCRIPTION)?;
    let server = Key::create(&format!(r"{clsid}\InprocServer32"))?;
    server.set("", &dll.to_string_lossy())?;
    // Apartment: the DLL runs on Explorer's single threaded UI threads.
    server.set("ThreadingModel", "Apartment")?;

    // ---- Context menu handler: "ask this CLSID when these menus open" ----
    for base in SHELL_ROOTS {
        Key::create(&format!(
            r"{}\{base}\shellex\ContextMenuHandlers\{MENU_NAME}",
            roots.classes
        ))?
        .set("", CLSID)?;
    }

    // ---- Approved list ----
    Key::create(&roots.approved)?.set(CLSID, EXT_DESCRIPTION)
}

/// FNV-1a, enough to name a copy after its content.
pub(crate) fn content_tag(bytes: &[u8]) -> String {
    let hash = bytes.iter().fold(0xcbf29ce484222325u64, |h, b| {
        (h ^ u64::from(*b)).wrapping_mul(0x100000001b3)
    });
    format!("{hash:016x}")[..12].to_string()
}

/// True for `labys_shellext-<hash>.dll`, the name `install_dll` gives its copies.
pub(crate) fn is_shellext_copy(name: &str) -> bool {
    name.starts_with("labys_shellext-") && name.ends_with(".dll")
}

/// Deletes copies of the DLL except `keep`; locked ones (loaded by Explorer) are left alone.
pub(crate) fn delete_copies(dir: &Path, keep: Option<&std::ffi::OsStr>) {
    let Ok(read) = std::fs::read_dir(dir) else {
        return;
    };
    for f in read.flatten() {
        let name = f.file_name();
        if is_shellext_copy(&name.to_string_lossy()) && Some(name.as_os_str()) != keep {
            let _ = std::fs::remove_file(f.path());
        }
    }
}

/// Copies the DLL next to the user data under a content based name (a loaded DLL cannot be
/// overwritten, a new build gets a new name) and returns that path.
pub(crate) fn install_dll(roots: &Roots, source: &Path) -> Result<PathBuf, String> {
    let bytes = std::fs::read(source).map_err(|e| {
        format!(
            "{DLL_NAME} not found at {} ({e}). Run `bun run build:shellext`.",
            source.display()
        )
    })?;
    std::fs::create_dir_all(&roots.shellext_dir)
        .map_err(|e| format!("create {}: {e}", roots.shellext_dir.display()))?;
    let name = format!("labys_shellext-{}.dll", content_tag(&bytes));
    let dest = roots.shellext_dir.join(&name);
    if std::fs::read(&dest).ok().as_deref() != Some(&bytes) {
        std::fs::write(&dest, &bytes).map_err(|e| format!("write {}: {e}", dest.display()))?;
    }
    delete_copies(&roots.shellext_dir, Some(name.as_ref()));
    Ok(dest)
}

/// Tells Explorer that file associations changed. SHChangeNotify is the shell's broadcast
/// "something changed" call; `SHCNE_ASSOCCHANGED` makes open windows and the desktop refresh
/// their cached menus and icons. It does NOT make Explorer unload an already loaded DLL.
/// See https://learn.microsoft.com/windows/win32/api/shlobj_core/nf-shlobj_core-shchangenotify
pub(crate) fn notify_shell() {
    // SAFETY: both item pointers are None, which is allowed for SHCNE_ASSOCCHANGED.
    unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None) }
}

/// The DLL bundled as a resource, else the dev build next to the sources.
pub(crate) fn dll_source(resource_dir: Option<PathBuf>) -> PathBuf {
    resource_dir
        .map(|d| d.join(DLL_NAME))
        .filter(|p| p.exists())
        .unwrap_or_else(|| {
            PathBuf::from(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/shellext/target/release/labys_shellext.dll"
            ))
        })
}
