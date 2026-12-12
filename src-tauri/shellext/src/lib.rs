//! Classic in-proc shell extension for Laby's PowerToys quick launch: adds a
//! "Laby's PowerToys" submenu to Explorer's right click menu.
//!
//! This is a standalone `cdylib` (a DLL), separate from the Tauri app. It is loaded **into
//! `explorer.exe`**, so it must be small, fast and must never crash (see `util::guard`).
//!
//! # How Explorer loads it (the COM sequence)
//! 1. The installer registers our CLSID (a GUID naming this handler) under
//!    `HKCR\CLSID\{...}\InprocServer32` pointing at this DLL, and lists that CLSID under
//!    `ContextMenuHandlers` for folders, folder backgrounds and the desktop.
//!    See `docs/quick-launch-windows.md` for the registry details.
//! 2. On right click Explorer reads the registry, loads the DLL and calls
//!    [`DllGetClassObject`] with our CLSID asking for a class factory.
//! 3. It calls `CreateInstance` on the factory (`factory.rs`) to get a `Handler` (`handler.rs`).
//! 4. It calls `IShellExtInit::Initialize` (what was clicked), then
//!    `IContextMenu::QueryContextMenu` (add our items, `menu.rs`).
//! 5. If an item is chosen, `InvokeCommand` launches the app.
//! 6. Periodically Explorer calls [`DllCanUnloadNow`]; once no objects or locks remain we
//!    answer `S_OK` and the DLL is unloaded.
//!
//! # Files
//! - `factory`  the `IClassFactory` and the object / lock counters
//! - `handler`  the `Handler` COM object and `Initialize` (what was clicked)
//! - `menu`     `QueryContextMenu` / `InvokeCommand`
//! - `icon`     builds the menu icon bitmap
//! - `config`   reads `quicklaunch.json`
//! - `matching` pure logic: which entries apply, command line quoting
//! - `util`     panic guard and string helpers
//! - `tests`    unit tests for `matching`
//!
//! # Build files
//! - `build.rs` passes `exports.def` to the MSVC linker.
//! - `exports.def` lists the two functions Windows looks up by name. They are marked
//!   `PRIVATE`: exported for `GetProcAddress` but left out of the import library. Without
//!   that, linking a Rust `cdylib` that also has `#[no_mangle]` exports produces warning
//!   LNK4104 ("export of symbol is not allowed to be public").

mod config;
mod factory;
mod handler;
mod icon;
pub mod matching;
mod menu;
mod util;

#[cfg(test)]
mod tests;

use std::ffi::c_void;
use std::sync::atomic::Ordering;

use windows::core::{Interface, GUID, HRESULT};
use windows::Win32::Foundation::{CLASS_E_CLASSNOTAVAILABLE, E_FAIL, E_POINTER, S_FALSE, S_OK};
use windows::Win32::System::Com::IClassFactory;

use factory::{Factory, LOCKS, OBJECTS};
use util::guard;

/// CLSID of the handler: the GUID Explorer looks up in the registry. It must match the one
/// the installer writes.
pub const CLSID_LABYS_SHELLEXT: GUID = GUID::from_u128(0x381D8376_5377_4AD4_B0E4_FC3FF7AA0D15);

/// COM entry point: "give me the class factory for this CLSID".
/// <https://learn.microsoft.com/windows/win32/api/combaseapi/nf-combaseapi-dllgetclassobject>
///
/// `extern "system"` is the Windows calling convention; `#[no_mangle]` keeps the exact
/// name so Explorer can find it (also listed in `exports.def`).
///
/// # Safety
/// Called by COM with valid pointers. They are null checked anyway.
#[no_mangle]
pub unsafe extern "system" fn DllGetClassObject(
    rclsid: *const GUID,
    riid: *const GUID,
    ppv: *mut *mut c_void,
) -> HRESULT {
    guard(E_FAIL, || {
        if rclsid.is_null() || riid.is_null() || ppv.is_null() {
            return E_POINTER;
        }
        // SAFETY: `ppv` and `rclsid` were null checked above; COM passes valid pointers.
        unsafe {
            *ppv = std::ptr::null_mut();
            if *rclsid != CLSID_LABYS_SHELLEXT {
                return CLASS_E_CLASSNOTAVAILABLE;
            }
            let factory: IClassFactory = Factory.into();
            factory.query(riid, ppv)
        }
    })
}

/// COM entry point: "may I unload this DLL now?".
/// <https://learn.microsoft.com/windows/win32/api/combaseapi/nf-combaseapi-dllcanunloadnow>
///
/// Unloading while a `Handler` still lives would make Explorer call into freed code, so we
/// only say yes (`S_OK`) when no objects exist and nobody called `LockServer(true)`.
#[no_mangle]
pub extern "system" fn DllCanUnloadNow() -> HRESULT {
    guard(S_FALSE, || {
        if OBJECTS.load(Ordering::SeqCst) == 0 && LOCKS.load(Ordering::SeqCst) == 0 {
            S_OK
        } else {
            S_FALSE
        }
    })
}
