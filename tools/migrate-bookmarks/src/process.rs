//! Detects whether Laby's PowerToys is still running.
//!
//! The app rewrites its settings when it closes, which would undo our changes,
//! so the user must close it first. On Windows `tasklist` lists running
//! processes (https://learn.microsoft.com/windows-server/administration/windows-commands/tasklist).
//! Other systems are not checked.

/// True when `labys-powertoys.exe` is running (always false off Windows).
pub fn app_is_running() -> bool {
    if !cfg!(windows) {
        return false;
    }
    let output = std::process::Command::new("tasklist")
        .args(["/FI", "IMAGENAME eq labys-powertoys.exe", "/NH"])
        .output();
    match output {
        // With no match tasklist prints an "INFO: No tasks..." line instead of a row.
        Ok(out) => String::from_utf8_lossy(&out.stdout)
            .to_lowercase()
            .contains("labys-powertoys.exe"),
        Err(_) => false,
    }
}
