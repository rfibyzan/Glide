//! `service.log`, beside the index files: a service has no window to print to,
//! and this is a file its owner can read.

use std::fmt::Display;
use std::fs::OpenOptions;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

use windows::Win32::System::SystemInformation::GetLocalTime;

const MAX_BYTES: u64 = 512 * 1024;

#[derive(Clone)]
pub struct Log {
    path: PathBuf,
}

impl Log {
    pub fn new(folder: &Path) -> Self {
        Self { path: folder.join("service.log") }
    }

    /// Adds a line. A log that cannot be written must not stop the service, so
    /// errors are ignored. A log that has grown too long starts over.
    pub fn write(&self, message: impl Display) {
        if std::fs::metadata(&self.path).is_ok_and(|file| file.len() > MAX_BYTES) {
            let _ = std::fs::remove_file(&self.path);
        }

        // SAFETY: it only returns the time.
        let now = unsafe { GetLocalTime() };
        let line = format!(
            "{:04}-{:02}-{:02} {:02}:{:02}:{:02} {message}\r\n",
            now.wYear, now.wMonth, now.wDay, now.wHour, now.wMinute, now.wSecond
        );

        if let Ok(mut file) = OpenOptions::new().append(true).create(true).open(&self.path) {
            let _ = file.write_all(line.as_bytes());
        }
    }

    /// The last line, unless there is no log yet.
    pub fn last_line(&self) -> Option<String> {
        const TAIL: u64 = 4096;

        let mut file = std::fs::File::open(&self.path).ok()?;
        let length = file.metadata().ok()?.len();
        let mut tail = Vec::new();
        file.seek(SeekFrom::Start(length.saturating_sub(TAIL))).ok()?;
        file.read_to_end(&mut tail).ok()?;

        let tail = String::from_utf8_lossy(&tail);
        let last = tail
            .lines()
            .map(|line| line.trim_start_matches('\u{feff}').trim())
            .rfind(|line| !line.is_empty());
        last.map(str::to_owned)
    }
}
