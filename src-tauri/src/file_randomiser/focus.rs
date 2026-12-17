//! Brings the window of a freshly launched app to the foreground (Windows only).
//!
//! Called by `opener.rs` right after `ShellExecuteExW` succeeds. Clicks in our UI
//! land in the WebView2 child process, so Windows may refuse to let the launched
//! app take the foreground and the player opens behind us. We own the foreground
//! window at that moment, so we are allowed to hand the focus on ourselves.
//!
//! Everything here is best effort: every failure is ignored and the total time is
//! bounded (idle wait plus window search), so it never blocks tracking for long.

use windows::core::BOOL;
use windows::Win32::Foundation::{HANDLE, HWND, LPARAM};
use windows::Win32::System::Threading::{
    AttachThreadInput, GetCurrentThreadId, GetProcessId, WaitForInputIdle,
};
use windows::Win32::UI::Input::KeyboardAndMouse::SetFocus;
use windows::Win32::UI::WindowsAndMessaging::{
    BringWindowToTop, EnumWindows, GetForegroundWindow, GetWindow, GetWindowThreadProcessId,
    IsIconic, IsWindowVisible, SetForegroundWindow, ShowWindow, GW_OWNER, SW_RESTORE,
};

/// How long to wait for the new process to finish starting up.
const IDLE_WAIT_MS: u32 = 3000;
/// How long to keep looking for the app's main window, and how often.
const FIND_TIMEOUT_MS: u64 = 3000;
const FIND_POLL_MS: u64 = 100;

/// Waits for the launched process to show a window, then moves it to the front.
///
/// `process` is the handle from `ShellExecuteEx`. It is null when the Shell passed
/// the file to an app that was already running (single instance players, browsers).
/// We then have no process id to look for, and guessing a window would be risky,
/// so we do nothing in that case.
pub(super) fn focus_launched_app(process: HANDLE) {
    if process.0.is_null() {
        return;
    }

    // SAFETY: `process` is a valid process handle owned by the caller.
    let pid = unsafe { GetProcessId(process) };
    if pid == 0 {
        return;
    }

    // ---- Wait until the app is ready for input ----
    // WaitForInputIdle returns once the process has created its UI and is waiting
    // for messages, which is when its main window exists. It fails for console
    // apps (no UI), which is fine: we ignore the result and just poll below.
    // Docs: https://learn.microsoft.com/windows/win32/api/winuser/nf-winuser-waitforinputidle
    // SAFETY: valid process handle, plain timeout in milliseconds.
    unsafe { WaitForInputIdle(process, IDLE_WAIT_MS) };

    // ---- Find its main window ----
    let mut waited = 0;
    while waited <= FIND_TIMEOUT_MS {
        if let Some(hwnd) = find_main_window(pid) {
            bring_to_front(hwnd);
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(FIND_POLL_MS));
        waited += FIND_POLL_MS;
    }
}

/// State shared with the `EnumWindows` callback.
struct Search {
    pid: u32,
    found: Option<HWND>,
}

/// Called by Windows once per top level window. Returning true keeps enumerating.
///
/// A "main window" here is visible and has no owner (owned windows are dialogs,
/// tooltips and splash helpers, not the app's real window).
unsafe extern "system" fn check_window(hwnd: HWND, lparam: LPARAM) -> BOOL {
    // SAFETY: lparam is the `&mut Search` passed by `find_main_window`, which stays
    // alive for the whole (synchronous) EnumWindows call.
    let search = unsafe { &mut *(lparam.0 as *mut Search) };

    let mut window_pid = 0u32;
    // SAFETY: hwnd comes from EnumWindows; the out pointer is a valid local.
    unsafe { GetWindowThreadProcessId(hwnd, Some(&mut window_pid)) };

    // SAFETY: plain queries on a window handle supplied by EnumWindows.
    let visible = unsafe { IsWindowVisible(hwnd) }.as_bool();
    let unowned = unsafe { GetWindow(hwnd, GW_OWNER) }
        .map(|owner| owner.0.is_null())
        .unwrap_or(true);

    if window_pid == search.pid && visible && unowned {
        search.found = Some(hwnd);
        return BOOL(0); // stop enumerating
    }

    BOOL(1)
}

/// Returns the first visible, unowned top level window that belongs to `pid`.
/// Docs: https://learn.microsoft.com/windows/win32/api/winuser/nf-winuser-enumwindows
fn find_main_window(pid: u32) -> Option<HWND> {
    let mut search = Search { pid, found: None };

    // SAFETY: the callback only touches `search`, which outlives this call.
    // EnumWindows returns an error when the callback stops early; that is expected.
    let _ = unsafe {
        EnumWindows(
            Some(check_window),
            LPARAM(&mut search as *mut Search as isize),
        )
    };

    search.found
}

/// Restores and foregrounds `hwnd`, using a fallback if Windows refuses.
///
/// The foreground lock: Windows only lets a process call SetForegroundWindow if it
/// already owns the foreground (or got the last input). This stops apps from
/// stealing focus. We hold the foreground right after the user's click, so the
/// plain call normally works.
/// Docs: https://learn.microsoft.com/windows/win32/api/winuser/nf-winuser-setforegroundwindow
fn bring_to_front(hwnd: HWND) {
    // SAFETY: all calls take a window handle we just found; they fail harmlessly
    // if the window has since been destroyed.
    unsafe {
        // A minimised window cannot be foreground, so restore it first.
        if IsIconic(hwnd).as_bool() {
            let _ = ShowWindow(hwnd, SW_RESTORE);
        }

        let _ = SetForegroundWindow(hwnd);
        if GetForegroundWindow() == hwnd {
            return;
        }

        // ---- Fallback: share input state with the current foreground thread ----
        // Threads that are attached to each other share input state, which lets us
        // pass the foreground lock check. We always detach again afterwards.
        // Docs: https://learn.microsoft.com/windows/win32/api/winuser/nf-winuser-attachthreadinput
        let foreground = GetForegroundWindow();
        let foreground_thread = GetWindowThreadProcessId(foreground, None);
        let our_thread = GetCurrentThreadId();

        let attached = foreground_thread != 0
            && AttachThreadInput(our_thread, foreground_thread, true).as_bool();

        let _ = BringWindowToTop(hwnd);
        let _ = SetForegroundWindow(hwnd);
        let _ = SetFocus(Some(hwnd));

        if attached {
            let _ = AttachThreadInput(our_thread, foreground_thread, false);
        }
    }
}
