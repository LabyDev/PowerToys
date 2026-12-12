//! Small wrapper over the Win32 registry calls quick launch needs.
//!
//! The registry is Windows' key/value settings database. We only ever write under
//! `HKEY_CURRENT_USER` (HKCU), the per user hive, so no administrator rights are needed and
//! other users on the machine are untouched. Explorer merges `HKCU\Software\Classes` over the
//! machine wide `HKLM\Software\Classes`, which is how a per user app can add shell menus.
//! See https://learn.microsoft.com/windows/win32/sysinfo/registry

use windows::core::PCWSTR;
use windows::Win32::Foundation::ERROR_FILE_NOT_FOUND;
use windows::Win32::System::Registry::{
    RegCloseKey, RegCreateKeyExW, RegDeleteKeyValueW, RegDeleteTreeW, RegSetValueExW, HKEY,
    HKEY_CURRENT_USER, KEY_WRITE, REG_OPTION_NON_VOLATILE, REG_SZ,
};

/// Win32 wants UTF-16 strings ending in a zero.
pub(crate) fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// An open registry key that closes itself when dropped.
pub(crate) struct Key(HKEY);

impl Drop for Key {
    fn drop(&mut self) {
        // SAFETY: `self.0` came from a successful RegCreateKeyExW and is closed exactly once, here.
        unsafe {
            let _ = RegCloseKey(self.0);
        }
    }
}

impl Key {
    /// Opens `HKCU\<subkey>`, creating it (and any missing parents) if needed.
    pub(crate) fn create(subkey: &str) -> Result<Self, String> {
        let mut h = HKEY::default();
        let name = wide(subkey);
        // SAFETY: `name` is a zero terminated UTF-16 buffer that outlives the call, and `h`
        // is a valid out pointer for the new key handle.
        unsafe {
            RegCreateKeyExW(
                HKEY_CURRENT_USER,
                PCWSTR(name.as_ptr()),
                None,
                PCWSTR::null(),
                REG_OPTION_NON_VOLATILE,
                KEY_WRITE,
                None,
                &mut h,
                None,
            )
            .ok()
            .map_err(|e| format!("create HKCU\\{subkey}: {e}"))?;
        }
        Ok(Key(h))
    }

    /// Sets a string value. An empty `name` sets the key's (Default) value.
    pub(crate) fn set(&self, name: &str, value: &str) -> Result<(), String> {
        let data: Vec<u8> = wide(value).iter().flat_map(|u| u.to_le_bytes()).collect();
        let name_w = wide(name);
        // SAFETY: the key handle is open (see `create`), and both buffers outlive the call.
        unsafe {
            RegSetValueExW(self.0, PCWSTR(name_w.as_ptr()), None, REG_SZ, Some(&data))
                .ok()
                .map_err(|e| format!("set value {name}: {e}"))
        }
    }
}

/// Deletes `HKCU\<subkey>` and everything below it. A missing key counts as success.
pub(crate) fn delete_tree(subkey: &str) -> Result<(), String> {
    let name = wide(subkey);
    // SAFETY: `name` is a zero terminated UTF-16 buffer that outlives the call.
    let err = unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, PCWSTR(name.as_ptr())) };
    if err == ERROR_FILE_NOT_FOUND {
        return Ok(());
    }
    err.ok().map_err(|e| format!("delete HKCU\\{subkey}: {e}"))
}

/// Deletes one value of `HKCU\<subkey>`. A missing value counts as success.
pub(crate) fn delete_value(subkey: &str, name: &str) -> Result<(), String> {
    let subkey_w = wide(subkey);
    let name_w = wide(name);
    // SAFETY: both buffers are zero terminated UTF-16 and outlive the call.
    let err = unsafe {
        RegDeleteKeyValueW(
            HKEY_CURRENT_USER,
            PCWSTR(subkey_w.as_ptr()),
            PCWSTR(name_w.as_ptr()),
        )
    };
    if err == ERROR_FILE_NOT_FOUND {
        return Ok(());
    }
    err.ok()
        .map_err(|e| format!("delete value {name} of HKCU\\{subkey}: {e}"))
}
