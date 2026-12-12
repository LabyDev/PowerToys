//! Finds the folder shown by the Explorer window in front (`--action from-explorer`).
//!
//! Hotkeys cannot know which folder you are looking at, so the app asks Explorer. Explorer
//! exposes its open windows through the `IShellWindows` COM collection; each item can be asked
//! for its current folder. With tabs, several items share one top level window and the visible
//! one is the active tab. Must run before our own window takes focus.
//! See https://learn.microsoft.com/windows/win32/shell/shellwindows

use super::shortcuts::Com;
use windows::core::Interface;
use windows::Win32::Foundation::HWND;
use windows::Win32::System::Com::{CoCreateInstance, CoTaskMemFree, CLSCTX_ALL};
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Shell::{
    IFolderView, IPersistFolder2, IShellBrowser, IShellWindows, IWebBrowser2, SHGetPathFromIDListW,
    SID_STopLevelBrowser, ShellWindows,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetClassNameW, GetForegroundWindow, GetTopWindow, GetWindow, IsWindowVisible, GW_HWNDNEXT,
};

/// "file:///C:/a%20b" to "C:\a b"; "file://server/share" to "\\server\share".
pub(crate) fn file_url_to_path(url: &str) -> Option<String> {
    let rest = url.strip_prefix("file://")?;
    let mut bytes = Vec::with_capacity(rest.len());
    let raw = rest.as_bytes();
    let mut i = 0;
    while i < raw.len() {
        if raw[i] == b'%' && i + 2 < raw.len() {
            let hex = std::str::from_utf8(&raw[i + 1..i + 3]).ok()?;
            bytes.push(u8::from_str_radix(hex, 16).ok()?);
            i += 3;
        } else {
            bytes.push(raw[i]);
            i += 1;
        }
    }
    let decoded = String::from_utf8(bytes).ok()?;
    let path = if let Some(local) = decoded.strip_prefix('/') {
        local.to_string()
    } else {
        format!("//{decoded}")
    };
    let path = path.replace('/', "\\");
    (path.len() > 2).then_some(path)
}

/// One Explorer window or tab. `top` is its top level window handle.
struct ExplorerWindow {
    top: isize,
    tab_visible: bool,
    path: String,
}

fn class_name(hwnd: HWND) -> String {
    let mut buf = [0u16; 64];
    // SAFETY: `buf` is a valid writable buffer; the call returns how many characters it wrote.
    let len = unsafe { GetClassNameW(hwnd, &mut buf) };
    String::from_utf16_lossy(&buf[..len.max(0) as usize])
}

/// Folder path of one Explorer item, and whether it is the visible tab. Asks the live shell view
/// first (accurate for virtual folders and tabs), and falls back to the item's `LocationURL`.
fn item_path(wb: &IWebBrowser2) -> Option<(String, bool)> {
    // SAFETY: all calls are COM methods on live interface pointers we own; the PIDL returned
    // by GetCurFolder is freed with CoTaskMemFree after use and `buf` is a valid buffer.
    unsafe {
        let from_view = || -> windows::core::Result<(String, bool)> {
            let sp: windows::Win32::System::Com::IServiceProvider = wb.cast()?;
            let browser: IShellBrowser = sp.QueryService(&SID_STopLevelBrowser)?;
            let visible = browser
                .GetWindow()
                .map(|h| IsWindowVisible(h).as_bool())
                .unwrap_or(true);
            let folder: IPersistFolder2 = browser
                .QueryActiveShellView()?
                .cast::<IFolderView>()?
                .GetFolder()?;
            let pidl = folder.GetCurFolder()?;
            let mut buf = [0u16; 260];
            let ok = SHGetPathFromIDListW(pidl, &mut buf).as_bool();
            CoTaskMemFree(Some(pidl as *const _));
            if !ok {
                return Err(windows::core::Error::empty());
            }
            let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
            Ok((String::from_utf16_lossy(&buf[..len]), visible))
        };
        if let Ok(found) = from_view() {
            return Some(found);
        }
        let url = wb.LocationURL().ok()?.to_string();
        file_url_to_path(&url).map(|p| (p, true))
    }
}

/// Every open Explorer window (class `CabinetWClass`) with the folder it shows.
fn explorer_windows() -> windows::core::Result<Vec<ExplorerWindow>> {
    let mut found = Vec::new();
    // SAFETY: COM calls on interface pointers created and owned here; COM is initialised by
    // the caller (`explorer_folder`).
    unsafe {
        let shell: IShellWindows = CoCreateInstance(&ShellWindows, None, CLSCTX_ALL)?;
        for i in 0..shell.Count()? {
            let Ok(disp) = shell.Item(&VARIANT::from(i)) else {
                continue;
            };
            let Ok(wb) = disp.cast::<IWebBrowser2>() else {
                continue;
            };
            let Ok(handle) = wb.HWND() else { continue };
            let hwnd = HWND(handle.0 as *mut _);
            if class_name(hwnd) != "CabinetWClass" {
                continue;
            }
            if let Some((path, tab_visible)) = item_path(&wb) {
                found.push(ExplorerWindow {
                    top: handle.0,
                    tab_visible,
                    path,
                });
            }
        }
    }
    Ok(found)
}

/// Folder of the Explorer window in front, else of the topmost Explorer window, else None.
/// Must run before our own window takes focus.
pub fn explorer_folder() -> Option<String> {
    let _com = Com::init();
    let windows = explorer_windows().ok()?;
    let pick = |top: isize| {
        // With tabs, several items share one top level window; the visible tab is the active one.
        windows
            .iter()
            .filter(|w| w.top == top)
            .max_by_key(|w| w.tab_visible)
            .map(|w| w.path.clone())
    };
    // SAFETY: plain window handle queries; handles that vanish meanwhile just yield errors.
    unsafe {
        if let Some(path) = pick(GetForegroundWindow().0 as isize) {
            return Some(path);
        }
        let mut hwnd = GetTopWindow(None).ok();
        while let Some(h) = hwnd {
            if let Some(path) = pick(h.0 as isize) {
                return Some(path);
            }
            hwnd = GetWindow(h, GW_HWNDNEXT).ok();
        }
    }
    windows.into_iter().next().map(|w| w.path)
}
