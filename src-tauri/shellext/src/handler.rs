//! The `Handler` COM object and `IShellExtInit::Initialize`: working out what was right clicked.
//!
//! Explorer creates one `Handler` per right click (via `factory.rs`), calls `Initialize`
//! here to say what was clicked, then calls `QueryContextMenu` / `InvokeCommand`
//! (implemented in `menu.rs`). Docs:
//! <https://learn.microsoft.com/windows/win32/api/shobjidl_core/nn-shobjidl_core-ishellextinit>.
//!
//! Two Windows concepts show up here:
//! - **IDataObject / CF_HDROP**: when you right click selected items, Explorer passes an
//!   `IDataObject`, a clipboard like bag of data about the selection. Its `CF_HDROP` format
//!   is the classic "list of dropped files" (the same data a drag and drop carries).
//! - **PIDL** (`ITEMIDLIST`): Explorer's internal path for any shell location, including
//!   virtual ones. `SHGetPathFromIDListW` turns it into a normal file system path.

use std::sync::atomic::Ordering;
use std::sync::Mutex;

use std::ffi::c_void;

use windows::core::{implement, Ref};
use windows::Win32::Graphics::Gdi::HBITMAP;
use windows::Win32::System::Com::{
    CoTaskMemFree, IDataObject, DVASPECT_CONTENT, FORMATETC, TYMED_HGLOBAL,
};
use windows::Win32::System::Ole::{ReleaseStgMedium, CF_HDROP};
use windows::Win32::System::Registry::HKEY;
use windows::Win32::UI::Shell::Common::ITEMIDLIST;
use windows::Win32::UI::Shell::{
    DragQueryFileW, FOLDERID_Desktop, IContextMenu, IShellExtInit, IShellExtInit_Impl,
    SHGetKnownFolderPath, SHGetPathFromIDListW, HDROP, KF_FLAG_DEFAULT,
};

use crate::factory::OBJECTS;
use crate::icon::delete_bitmap;
use crate::matching::{self, Kind};
use crate::util::{fail, from_wide, guard};

/// Per right click data shared between `Initialize` and the menu methods.
#[derive(Default)]
pub struct State {
    /// The clicked folder and what kind of click it was. `None` means "show no menu".
    pub target: Option<(String, Kind)>,
    /// Menu id offset (index in this list) to (label, args), filled by `QueryContextMenu`.
    pub invoke: Vec<(String, Vec<String>)>,
    /// Path of the app to launch, copied from the config at menu build time.
    pub exe: String,
    /// Menu icon of this handler's menu, freed with the handler (the shell may free a shared one).
    pub icon: Option<HBITMAP>,
}

impl State {
    /// Frees the menu icon bitmap, if any. Safe to call repeatedly.
    pub fn free_icon(&mut self) {
        if let Some(b) = self.icon.take() {
            delete_bitmap(b);
        }
    }
}

/// The shell extension object. `#[implement]` makes it a COM object exposing both
/// `IShellExtInit` (this file) and `IContextMenu` (`menu.rs`) on the same instance.
///
/// COM calls can arrive on any thread, so the state sits behind a `Mutex`.
#[implement(IShellExtInit, IContextMenu)]
pub struct Handler {
    pub state: Mutex<State>,
}

impl Handler {
    /// Creates an empty handler and counts it so `DllCanUnloadNow` knows the DLL is in use.
    pub fn new() -> Self {
        OBJECTS.fetch_add(1, Ordering::SeqCst);
        Handler {
            state: Mutex::new(State::default()),
        }
    }
}

impl Drop for Handler {
    /// Runs when the last COM reference is released. Frees this handler's own icon bitmap
    /// and drops the object count so the DLL may unload.
    fn drop(&mut self) {
        if let Ok(st) = self.state.get_mut() {
            st.free_icon();
        }
        OBJECTS.fetch_sub(1, Ordering::SeqCst);
    }
}

/// Converts a PIDL to a file system path. `None` for a null PIDL or a virtual location
/// (for example "This PC") that has no path.
///
/// # Safety
/// `pidl` must be null or a valid `ITEMIDLIST` owned by the shell.
unsafe fn path_from_pidl(pidl: *const ITEMIDLIST) -> Option<String> {
    if pidl.is_null() {
        return None;
    }
    let mut buf = [0u16; 260];
    // SAFETY: `pidl` is non null and valid per this function's contract, and `buf` is a
    // MAX_PATH sized buffer as the API requires.
    if unsafe { SHGetPathFromIDListW(pidl, &mut buf) }.as_bool() {
        Some(from_wide(&buf))
    } else {
        None
    }
}

/// If the selection is exactly one item and it is a folder, returns its path.
///
/// Right clicking several items, or a file, gives `None` (no menu), because the menu only
/// launches the app on a folder.
///
/// # Safety
/// `obj` must be a valid `IDataObject` (guaranteed by the `&` reference).
unsafe fn single_dir_from_data(obj: &IDataObject) -> Option<String> {
    // Ask the data object for its CF_HDROP data as global memory.
    let fmt = FORMATETC {
        cfFormat: CF_HDROP.0,
        ptd: std::ptr::null_mut(),
        dwAspect: DVASPECT_CONTENT.0,
        lindex: -1,
        tymed: TYMED_HGLOBAL.0 as u32,
    };
    // SAFETY: `fmt` is fully initialised and `obj` is a live COM object.
    let mut medium = unsafe { obj.GetData(&fmt) }.ok()?;
    // SAFETY: for TYMED_HGLOBAL the union holds an HGLOBAL, which is what an HDROP is.
    let hdrop = HDROP(unsafe { medium.u.hGlobal.0 });

    // Index 0xFFFFFFFF asks "how many files are in this drop?".
    // SAFETY: `hdrop` stays valid until `ReleaseStgMedium` below.
    let count = unsafe { DragQueryFileW(hdrop, 0xFFFF_FFFF, None) };

    let mut result = None;
    if count == 1 {
        let mut buf = [0u16; 1024];
        // SAFETY: same `hdrop` as above; `buf` is a valid writable buffer.
        let n = unsafe { DragQueryFileW(hdrop, 0, Some(&mut buf)) };
        if n > 0 {
            let p = from_wide(&buf);
            if std::path::Path::new(&p).is_dir() {
                result = Some(p);
            }
        }
    }

    // SAFETY: we own `medium` (GetData transfers ownership of the memory to us), so we must
    // release it exactly once, here, or the memory leaks inside Explorer.
    unsafe { ReleaseStgMedium(&mut medium) };
    result
}

impl IShellExtInit_Impl for Handler_Impl {
    /// Called once by Explorer before the menu is built, telling us what was right clicked.
    ///
    /// Three cases, tried in this order:
    /// 1. `pidlfolder` is set: the click was on the empty background of a folder window or
    ///    the desktop. That folder's PIDL is passed. If it equals the Desktop folder it is
    ///    `Kind::Desktop`, otherwise `Kind::FolderBackground`.
    /// 2. `pdtobj` holds exactly one folder: the click was on a folder icon (`Kind::Folder`).
    /// 3. Anything else: `target` stays `None` and no menu is added.
    ///
    /// The unused `hkeyprogid` is the registry key of the clicked item's type; not needed.
    fn Initialize(
        &self,
        pidlfolder: *const ITEMIDLIST,
        pdtobj: Ref<'_, IDataObject>,
        _hkeyprogid: HKEY,
    ) -> windows_core::Result<()> {
        guard(Err(fail()), || {
            let mut st = self.state.lock().map_err(|_| fail())?;
            st.target = None;

            // SAFETY: Explorer passes either null or valid pointers for these arguments,
            // and the helpers null check before use.
            unsafe {
                if let Some(path) = path_from_pidl(pidlfolder) {
                    let is_desktop = desktop_path()
                        .map(|d| matching::normalize(&d) == matching::normalize(&path))
                        .unwrap_or(false);
                    let kind = if is_desktop {
                        Kind::Desktop
                    } else {
                        Kind::FolderBackground
                    };
                    st.target = Some((path, kind));
                } else if let Some(obj) = pdtobj.as_ref() {
                    if let Some(p) = single_dir_from_data(obj) {
                        st.target = Some((p, Kind::Folder));
                    }
                }
            }
            Ok(())
        })
    }
}

/// Path of the current user's Desktop folder, used to tell a desktop click apart from an
/// ordinary folder background click (both arrive as a folder PIDL).
///
/// `SHGetKnownFolderPath` is the supported way to find it: the Desktop can be moved
/// (for example into OneDrive), so a hard coded path would be wrong.
/// <https://learn.microsoft.com/windows/win32/api/shlobj_core/nf-shlobj_core-shgetknownfolderpath>
fn desktop_path() -> Option<String> {
    // SAFETY: the returned string is allocated by COM, valid until we free it. We copy it
    // into a Rust `String` first, then free it with `CoTaskMemFree` as the docs require.
    unsafe {
        let p = SHGetKnownFolderPath(&FOLDERID_Desktop, KF_FLAG_DEFAULT, None).ok()?;
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0 as *const c_void));
        s
    }
}
