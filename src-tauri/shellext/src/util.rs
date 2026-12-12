//! Small helpers shared by every COM entry point: the panic guard, a generic failure value
//! and UTF-16 string conversion.
//!
//! Used by `lib.rs`, `factory.rs`, `handler.rs`, `menu.rs`, `icon.rs` and `config.rs`.

use std::panic::{catch_unwind, AssertUnwindSafe};

use windows::core::Error;
use windows::Win32::Foundation::E_FAIL;

/// Runs `f` and returns `fallback` if it panics.
///
/// This DLL runs inside `explorer.exe`. A Rust panic that unwinds across the DLL boundary
/// into Explorer's C++ code is undefined behaviour and would crash the whole desktop shell
/// (taskbar included). So every function Windows calls wraps its body in `guard`: the worst
/// a bug can do is make our menu disappear for one right click.
pub fn guard<T>(fallback: T, f: impl FnOnce() -> T) -> T {
    catch_unwind(AssertUnwindSafe(f)).unwrap_or(fallback)
}

/// The generic "something went wrong" COM error (`E_FAIL`).
pub fn fail() -> Error {
    Error::from(E_FAIL)
}

/// Converts a Rust string to a null terminated UTF-16 buffer.
///
/// Win32 "W" functions expect UTF-16 with a trailing zero. Keep the returned `Vec` alive
/// for as long as the pointer you took from it is in use.
pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Converts a null terminated UTF-16 buffer (filled in by Windows) back to a `String`,
/// stopping at the first zero.
pub fn from_wide(buf: &[u16]) -> String {
    let n = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..n])
}
