//! Windows "add folders" dialog for the File Randomiser (Windows only).
//!
//! Called by `commands::add_path_via_dialog`. Other platforms keep using the
//! `tauri-plugin-dialog` folder picker.
//!
//! Why not the plugin: it asks Windows for a folder-only multi-select dialog
//! (`FOS_PICKFOLDERS | FOS_ALLOWMULTISELECT`), which cannot show files and fails
//! with "Catastrophic failure" (E_UNEXPECTED) on some multi-folder selections.
//!
//! Instead we open the normal Open dialog without `FOS_PICKFOLDERS`, so files are
//! visible, and add our own push button. Clicking it collects the selected folders.
//!
//! The dialog is a COM object (`IFileOpenDialog`). COM is Windows' object system:
//! you get interface pointers and call methods on them. The windows crate wraps
//! those pointers in safe Rust types and frees them when dropped.
//! Docs: https://learn.microsoft.com/windows/win32/shell/common-file-dialog

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use windows::core::{implement, Ref, Result, HSTRING};
use windows::Win32::Foundation::{HWND, S_FALSE, S_OK};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_INPROC_SERVER,
    COINIT_APARTMENTTHREADED,
};
use windows::Win32::System::SystemServices::{SFGAO_FILESYSTEM, SFGAO_FOLDER, SFGAO_STREAM};
use windows::Win32::UI::Shell::{
    FileOpenDialog, IFileDialog, IFileDialogControlEvents, IFileDialogControlEvents_Impl,
    IFileDialogCustomize, IFileDialogEvents, IFileDialogEvents_Impl, IFileOpenDialog, IShellItem,
    FDEOR_DEFAULT, FDESVR_DEFAULT, FDE_OVERWRITE_RESPONSE, FDE_SHAREVIOLATION_RESPONSE,
    FOS_ALLOWMULTISELECT, FOS_FORCEFILESYSTEM, FOS_PATHMUSTEXIST, SIGDN_FILESYSPATH,
};

/// Id of our push button. Any number works, it only has to be unique in the dialog.
const ADD_BUTTON_ID: u32 = 1001;

/// Paths collected by the event handler. `None` until the user confirms.
type Picked = Arc<Mutex<Option<Vec<PathBuf>>>>;

/// Shows the dialog and returns the chosen folders, or `None` if cancelled.
///
/// `owner` is the main window handle as an integer (so the caller's `windows`
/// version does not have to match ours). Giving the dialog an owner makes it modal
/// and keeps it on top of the app; without one it can open behind the window.
///
/// Runs on a fresh thread that owns its COM apartment, and blocks until closed.
pub fn pick_folders(owner: isize, title: String, button_label: String) -> Option<Vec<PathBuf>> {
    std::thread::spawn(move || run_dialog(owner, &title, &button_label))
        .join()
        .ok()
        .flatten()
}

/// Sets up COM on this thread, runs the dialog, then tears COM down again.
fn run_dialog(owner: isize, title: &str, button_label: &str) -> Option<Vec<PathBuf>> {
    // ---- Initialise COM on this thread ----
    // Dialogs are COM objects and need a single threaded apartment (STA) thread,
    // which is also what lets the dialog run its own message loop.
    // SAFETY: valid flags, no reserved pointer, on a thread we own.
    let com_ready = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.is_ok();

    let result = show_dialog(owner, title, button_label).ok().flatten();

    if com_ready {
        // SAFETY: pairs with the successful CoInitializeEx above on this thread.
        unsafe { CoUninitialize() };
    }

    result
}

/// Builds, shows and reads back the dialog. `Ok(None)` means the user cancelled.
fn show_dialog(owner: isize, title: &str, button_label: &str) -> Result<Option<Vec<PathBuf>>> {
    // SAFETY: FileOpenDialog is the documented class id for IFileOpenDialog and COM
    // was initialised on this thread by the caller.
    let dialog: IFileOpenDialog =
        unsafe { CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER) }?;

    // ---- Options ----
    // No FOS_PICKFOLDERS: that is what hides files and breaks multi select.
    // FORCEFILESYSTEM hides virtual places (Libraries, This PC items) that have no
    // real path, PATHMUSTEXIST stops typed paths that do not exist.
    // SAFETY: plain calls on a live dialog object.
    unsafe {
        let options = dialog.GetOptions()?;
        dialog
            .SetOptions(options | FOS_ALLOWMULTISELECT | FOS_FORCEFILESYSTEM | FOS_PATHMUSTEXIST)?;
        dialog.SetTitle(&HSTRING::from(title))?;
    }

    // ---- Our push button ----
    // IFileDialogCustomize lets us add extra controls next to the standard ones.
    let customize: IFileDialogCustomize = windows::core::Interface::cast(&dialog)?;
    // SAFETY: the label HSTRING outlives the call, the id is unique in this dialog.
    unsafe {
        customize.AddPushButton(ADD_BUTTON_ID, &HSTRING::from(button_label))?;
        customize.MakeProminent(ADD_BUTTON_ID)?;
    }

    // ---- Listen for the button ----
    let picked: Picked = Arc::new(Mutex::new(None));
    let events: IFileDialogEvents = Events {
        picked: picked.clone(),
    }
    .into();
    // SAFETY: `events` stays alive until Unadvise below.
    let cookie = unsafe { dialog.Advise(&events) }?;

    // ---- Show (blocks until closed) ----
    // The owner handle comes from Tauri's main window, which is still alive.
    let hwnd = HWND(owner as *mut _);
    // SAFETY: a valid owner window handle, or ignored by Windows if it is stale.
    let shown = unsafe { dialog.Show(Some(hwnd)) };

    // SAFETY: cookie came from the Advise above.
    let _ = unsafe { dialog.Unadvise(cookie) };

    // A cancelled dialog makes Show return an error code, so ignore it and rely on
    // whether our button stored anything.
    let _ = shown;
    let paths = picked.lock().ok().and_then(|mut guard| guard.take());
    Ok(paths)
}

/// Reads the selected folders (or the current folder if nothing is selected).
///
/// Files are skipped. Zip files count as files here, Explorer treats them as
/// folders but they have no folder on disk to crawl, so we exclude `SFGAO_STREAM`.
fn collect_folders(dialog: &IFileOpenDialog) -> Vec<PathBuf> {
    let mut folders = Vec::new();

    // SAFETY: calls on a live dialog while it is showing; errors are handled below.
    unsafe {
        if let Ok(items) = dialog.GetSelectedItems() {
            let count = items.GetCount().unwrap_or(0);
            for index in 0..count {
                if let Ok(item) = items.GetItemAt(index) {
                    if let Some(path) = folder_path(&item) {
                        folders.push(path);
                    }
                }
            }
        }

        // Nothing selected: add the folder the dialog is currently showing.
        if folders.is_empty() {
            if let Ok(current) = dialog.GetFolder() {
                if let Some(path) = folder_path(&current) {
                    folders.push(path);
                }
            }
        }
    }

    folders
}

/// Returns the file system path of `item` if it is a real folder on disk.
///
/// # Safety
/// `item` must be a valid shell item. Called only from `collect_folders`.
unsafe fn folder_path(item: &IShellItem) -> Option<PathBuf> {
    // SAFETY: caller guarantees `item` is valid.
    let attrs =
        unsafe { item.GetAttributes(SFGAO_FOLDER | SFGAO_FILESYSTEM | SFGAO_STREAM) }.ok()?;
    let is_folder =
        attrs.contains(SFGAO_FOLDER | SFGAO_FILESYSTEM) && !attrs.contains(SFGAO_STREAM);
    if !is_folder {
        return None;
    }

    // SAFETY: returns a CoTaskMem string that we must free with CoTaskMemFree.
    let name = unsafe { item.GetDisplayName(SIGDN_FILESYSPATH) }.ok()?;
    let path = unsafe { name.to_string() }.ok().map(PathBuf::from);
    // SAFETY: `name` was allocated by the shell with CoTaskMemAlloc, freed once.
    unsafe { CoTaskMemFree(Some(name.0 as *const _)) };

    path
}

/// Receives dialog events from Windows. Only the button click and "Open" matter.
#[implement(IFileDialogEvents, IFileDialogControlEvents)]
struct Events {
    picked: Picked,
}

impl Events {
    /// Stores the folders from `dialog` and closes it. Returns false if there were none.
    fn finish(&self, dialog: &IFileOpenDialog) -> bool {
        let folders = collect_folders(dialog);
        if folders.is_empty() {
            return false;
        }

        if let Ok(mut guard) = self.picked.lock() {
            *guard = Some(folders);
        }
        // Close(S_OK) makes Show return success.
        // SAFETY: plain call on a live dialog.
        let _ = unsafe { dialog.Close(S_OK) };
        true
    }
}

impl IFileDialogEvents_Impl for Events_Impl {
    /// The user pressed Open with something selected.
    ///
    /// Choice: if the selection contains folders, accept them (same as our button).
    /// If it only contains files, return S_FALSE, which tells Windows to keep the
    /// dialog open instead of silently closing with nothing added.
    fn OnFileOk(&self, pfd: Ref<'_, IFileDialog>) -> Result<()> {
        let dialog: IFileOpenDialog = windows::core::Interface::cast(pfd.ok()?)?;
        if self.finish(&dialog) {
            Ok(())
        } else {
            Err(S_FALSE.into())
        }
    }

    fn OnFolderChanging(&self, _: Ref<'_, IFileDialog>, _: Ref<'_, IShellItem>) -> Result<()> {
        Ok(())
    }

    fn OnFolderChange(&self, _: Ref<'_, IFileDialog>) -> Result<()> {
        Ok(())
    }

    fn OnSelectionChange(&self, _: Ref<'_, IFileDialog>) -> Result<()> {
        Ok(())
    }

    fn OnShareViolation(
        &self,
        _: Ref<'_, IFileDialog>,
        _: Ref<'_, IShellItem>,
    ) -> Result<FDE_SHAREVIOLATION_RESPONSE> {
        Ok(FDESVR_DEFAULT)
    }

    fn OnTypeChange(&self, _: Ref<'_, IFileDialog>) -> Result<()> {
        Ok(())
    }

    fn OnOverwrite(
        &self,
        _: Ref<'_, IFileDialog>,
        _: Ref<'_, IShellItem>,
    ) -> Result<FDE_OVERWRITE_RESPONSE> {
        Ok(FDEOR_DEFAULT)
    }
}

impl IFileDialogControlEvents_Impl for Events_Impl {
    fn OnItemSelected(&self, _: Ref<'_, IFileDialogCustomize>, _: u32, _: u32) -> Result<()> {
        Ok(())
    }

    /// Our "Add selected folders" button was clicked.
    fn OnButtonClicked(&self, pfdc: Ref<'_, IFileDialogCustomize>, id: u32) -> Result<()> {
        if id == ADD_BUTTON_ID {
            // The customize interface and the dialog are the same COM object.
            let dialog: IFileOpenDialog = windows::core::Interface::cast(pfdc.ok()?)?;
            self.finish(&dialog);
        }
        Ok(())
    }

    fn OnCheckButtonToggled(
        &self,
        _: Ref<'_, IFileDialogCustomize>,
        _: u32,
        _: windows::core::BOOL,
    ) -> Result<()> {
        Ok(())
    }

    fn OnControlActivating(&self, _: Ref<'_, IFileDialogCustomize>, _: u32) -> Result<()> {
        Ok(())
    }
}
