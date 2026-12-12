//! Reading, backing up and atomically writing the JSON files.
//!
//! A write never happens in place: the new text goes to a temp file next to the
//! target and is renamed over it, so a crash leaves either the old or the new
//! file, never half of one.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// Copies `path` to `<name>.bak-<unix time>` in the same folder.
pub fn backup(path: &Path, stamp: u64) -> io::Result<PathBuf> {
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(format!(".bak-{stamp}"));
    let target = path.with_file_name(name);
    fs::copy(path, &target)?;
    Ok(target)
}

/// Writes `text` to a temp file next to `path`, then renames it over `path`.
pub fn write_atomic(path: &Path, text: &str) -> io::Result<()> {
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(".tmp");
    let temp = path.with_file_name(name);
    fs::write(&temp, text)?;
    fs::rename(&temp, path)
}

/// Current Unix time in seconds.
pub fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}
