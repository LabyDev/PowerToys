//! Explorer restart support: knowing when it is needed and doing it.
//!
//! Why it is needed: Explorer loads our shell extension DLL the first time the user opens a
//! context menu and then keeps it loaded until Explorer itself restarts. Apply installs a new
//! copy (`labys_shellext-<hash>.dll`) per build, so after an app update the registry points to
//! the new copy while Explorer still shows the old menu code. Changing entries or folders does
//! NOT need a restart, because those live in `quicklaunch.json`, which the DLL re-reads on
//! every right-click.
//!
//! Detection: list the processes (ToolHelp snapshots), find `explorer.exe`, and list the DLLs
//! each one has loaded. If one has a `labys_shellext-*.dll` with a different file name than the
//! copy we just registered, a restart is needed. If none has any, Explorer has not loaded the
//! extension yet and will load the new copy on the next right-click.
//! See https://learn.microsoft.com/windows/win32/toolhelp/taking-a-snapshot-and-viewing-processes
//!
//! Restart: the Windows Restart Manager, the same service installers use to replace files that
//! are in use. We register every explorer.exe process with it, ask it to shut them down and
//! restart them. Explorer registers itself for restart, which is what lets it reopen the
//! folder windows that were open (that part is Explorer's own behaviour, not ours, and can
//! vary by Windows version and settings). If the Restart Manager fails we fall back to ending
//! the processes and starting `explorer.exe` ourselves.
//! See https://learn.microsoft.com/windows/win32/rstmgr/restart-manager-portal

use super::shellext::is_shellext_copy;
use std::os::windows::process::CommandExt;
use std::time::Duration;
use windows::core::PWSTR;
use windows::Win32::Foundation::{CloseHandle, ERROR_SUCCESS, FILETIME, HANDLE};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Module32FirstW, Module32NextW, Process32FirstW, Process32NextW,
    MODULEENTRY32W, PROCESSENTRY32W, TH32CS_SNAPMODULE, TH32CS_SNAPMODULE32, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::RestartManager::{
    RmEndSession, RmForceShutdown, RmRegisterResources, RmRestart, RmShutdown, RmStartSession,
    CCH_RM_SESSION_KEY, RM_UNIQUE_PROCESS,
};
use windows::Win32::System::Threading::{
    GetProcessTimes, OpenProcess, TerminateProcess, PROCESS_QUERY_LIMITED_INFORMATION,
    PROCESS_TERMINATE,
};

/// Do not open a console window when starting `explorer.exe`.
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

// ---------- detection ----------

/// Pure decision: is a restart needed, given the DLL names Explorer has loaded and the name we
/// just registered? Only our own copies count, and only ones that differ from the registered
/// one (an Explorer already running the registered copy is up to date).
pub(crate) fn restart_needed(loaded: &[String], registered: &str) -> bool {
    loaded
        .iter()
        .any(|name| is_shellext_copy(name) && !name.eq_ignore_ascii_case(registered))
}

/// True if any running Explorer still has an older copy of our DLL loaded.
pub(crate) fn explorer_restart_needed(registered: &str) -> bool {
    explorer_pids().into_iter().any(|pid| {
        let loaded = loaded_shellext_names(pid);
        restart_needed(&loaded, registered)
    })
}

/// A ToolHelp snapshot handle that closes itself.
struct Snapshot(HANDLE);

impl Drop for Snapshot {
    fn drop(&mut self) {
        // SAFETY: the handle came from a successful CreateToolhelp32Snapshot and is closed once.
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

fn utf16_until_nul(buf: &[u16]) -> String {
    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..len])
}

/// Process ids of every running `explorer.exe`. There can be several: the shell itself, and
/// folder windows if "Launch folder windows in a separate process" is on.
fn explorer_pids() -> Vec<u32> {
    let mut pids = Vec::new();
    // SAFETY: the snapshot handle is owned by `Snapshot`; `entry.dwSize` is set as the API
    // requires and the entry is a valid out pointer for each call.
    unsafe {
        let Ok(handle) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else {
            return pids;
        };
        let snap = Snapshot(handle);
        let mut entry = PROCESSENTRY32W {
            dwSize: size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        let mut more = Process32FirstW(snap.0, &mut entry).is_ok();
        while more {
            if utf16_until_nul(&entry.szExeFile).eq_ignore_ascii_case("explorer.exe") {
                pids.push(entry.th32ProcessID);
            }
            more = Process32NextW(snap.0, &mut entry).is_ok();
        }
    }
    pids
}

/// File names of our shell extension copies loaded in process `pid`. Empty when the process
/// cannot be inspected (it exited, or access is denied), which counts as "nothing loaded".
fn loaded_shellext_names(pid: u32) -> Vec<String> {
    let mut names = Vec::new();
    // SNAPMODULE32 as well so a 32 bit process would list its modules too.
    let flags = TH32CS_SNAPMODULE | TH32CS_SNAPMODULE32;
    // SAFETY: same pattern as `explorer_pids`: owned handle, sized entry, valid out pointers.
    unsafe {
        let Ok(handle) = CreateToolhelp32Snapshot(flags, pid) else {
            return names;
        };
        let snap = Snapshot(handle);
        let mut entry = MODULEENTRY32W {
            dwSize: size_of::<MODULEENTRY32W>() as u32,
            ..Default::default()
        };
        let mut more = Module32FirstW(snap.0, &mut entry).is_ok();
        while more {
            let name = utf16_until_nul(&entry.szModule);
            if is_shellext_copy(&name) {
                names.push(name);
            }
            more = Module32NextW(snap.0, &mut entry).is_ok();
        }
    }
    names
}

// ---------- restart ----------

/// Restarts Explorer. Tries the Restart Manager first, then ends and starts the process.
pub(crate) fn restart_explorer() -> Result<(), String> {
    let pids = explorer_pids();
    if pids.is_empty() {
        return Err("Explorer is not running".into());
    }
    match restart_with_restart_manager(&pids) {
        Ok(()) => Ok(()),
        Err(rm_error) => restart_by_terminating(&pids)
            .map_err(|e| format!("Restart Manager failed ({rm_error}); fallback failed ({e})")),
    }
}

/// An open Restart Manager session, ended on drop. A session is the Restart Manager's unit of
/// work: you register what you care about, then shut it down and restart it together.
struct Session(u32);

impl Drop for Session {
    fn drop(&mut self) {
        // SAFETY: the session handle came from a successful RmStartSession and ends once.
        unsafe {
            let _ = RmEndSession(self.0);
        }
    }
}

/// Turns a Restart Manager status code into a Result with the call's name in the message.
fn rm_check(call: &str, code: windows::Win32::Foundation::WIN32_ERROR) -> Result<(), String> {
    if code == ERROR_SUCCESS {
        Ok(())
    } else {
        Err(format!("{call} failed with error {}", code.0))
    }
}

/// The creation time of a process. Together with the pid it identifies a process uniquely,
/// because pids get reused; the Restart Manager requires both.
fn process_start_time(pid: u32) -> Result<FILETIME, String> {
    // SAFETY: the handle from OpenProcess is closed below; the FILETIME out pointers are valid.
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid)
            .map_err(|e| format!("open process {pid}: {e}"))?;
        let (mut created, mut exited, mut kernel, mut user) = Default::default();
        let times = GetProcessTimes(handle, &mut created, &mut exited, &mut kernel, &mut user);
        let _ = CloseHandle(handle);
        times.map_err(|e| format!("process times {pid}: {e}"))?;
        Ok(created)
    }
}

/// RmStartSession, RmRegisterResources, RmShutdown(force), RmRestart, RmEndSession.
fn restart_with_restart_manager(pids: &[u32]) -> Result<(), String> {
    let mut processes = Vec::new();
    for &pid in pids {
        processes.push(RM_UNIQUE_PROCESS {
            dwProcessId: pid,
            ProcessStartTime: process_start_time(pid)?,
        });
    }

    // SAFETY: `key` is the writable buffer RmStartSession documents (CCH_RM_SESSION_KEY + 1
    // characters); `processes` outlives the registration call; the session handle is ended by
    // `Session::drop`. The null status callback means "no progress reports".
    unsafe {
        let mut handle = 0u32;
        let mut key = [0u16; CCH_RM_SESSION_KEY as usize + 1];
        rm_check(
            "RmStartSession",
            RmStartSession(&mut handle, Some(0), PWSTR(key.as_mut_ptr())),
        )?;
        let session = Session(handle);

        rm_check(
            "RmRegisterResources",
            RmRegisterResources(session.0, None, Some(&processes), None),
        )?;
        // Force: do not wait for Explorer to agree, it has no "close me" dialog to answer.
        rm_check(
            "RmShutdown",
            RmShutdown(session.0, RmForceShutdown.0 as u32, None),
        )?;
        rm_check("RmRestart", RmRestart(session.0, Some(0), None))
    }
}

/// Fallback: end every explorer.exe, then start one if Windows did not already do so.
/// Windows usually restarts the shell by itself after it is ended, so we wait a moment first
/// to avoid opening an extra File Explorer window.
fn restart_by_terminating(pids: &[u32]) -> Result<(), String> {
    for &pid in pids {
        // SAFETY: the handle from OpenProcess is closed right after TerminateProcess.
        unsafe {
            if let Ok(handle) = OpenProcess(PROCESS_TERMINATE, false, pid) {
                let _ = TerminateProcess(handle, 1);
                let _ = CloseHandle(handle);
            }
        }
    }

    for _ in 0..10 {
        std::thread::sleep(Duration::from_millis(300));
        if !explorer_pids().is_empty() {
            return Ok(());
        }
    }
    std::process::Command::new("explorer.exe")
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("start explorer.exe: {e}"))
}
