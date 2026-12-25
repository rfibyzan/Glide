//! `%LOCALAPPDATA%\Glide\glide.log`: what the launcher decided about dialogs
//! and hooks, and what went wrong. A windowed program has nowhere to print.

use std::fmt::Display;
use std::fs::OpenOptions;
use std::io::Write;
use std::path::PathBuf;
use std::sync::{LazyLock, Mutex, PoisonError};

use glide_core::folders;
use windows::Win32::System::SystemInformation::GetLocalTime;

const MAX_BYTES: u64 = 256 * 1024;

static FILE: LazyLock<Mutex<Option<PathBuf>>> = LazyLock::new(|| {
    // The tests make things go wrong, which is no news for the log of the
    // Glide in use.
    let file = if cfg!(test) { None } else { folders::local_file("glide.log") };

    if let Some(folder) = file.as_ref().and_then(|file| file.parent()) {
        let _ = std::fs::create_dir_all(folder);
    }

    Mutex::new(file)
});

/// Adds a line. A log that cannot be written must not get in the way, so
/// errors are ignored. A log that has grown too long starts over.
pub(crate) fn write(message: impl Display) {
    let file = FILE.lock().unwrap_or_else(PoisonError::into_inner);
    let Some(path) = file.as_ref() else {
        return;
    };

    if std::fs::metadata(path).is_ok_and(|file| file.len() > MAX_BYTES) {
        let _ = std::fs::remove_file(path);
    }

    // SAFETY: it only returns the time.
    let now = unsafe { GetLocalTime() };
    let line = format!(
        "{:04}-{:02}-{:02} {:02}:{:02}:{:02}.{:03}  {message}\r\n",
        now.wYear, now.wMonth, now.wDay, now.wHour, now.wMinute, now.wSecond, now.wMilliseconds
    );

    if let Ok(mut file) = OpenOptions::new().append(true).create(true).open(path) {
        let _ = file.write_all(line.as_bytes());
    }
}
