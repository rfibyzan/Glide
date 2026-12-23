//! Replacing a file whole: written beside it, then moved over it, so that a
//! reader sees the old file or the new one and never half of either.

use std::fs::File;
use std::io::{self, BufWriter, Write};
use std::path::{Path, PathBuf};

pub struct Replacement {
    pub file: BufWriter<File>,
    unfinished: Unfinished,
    target: PathBuf,
}

/// The file being written; removed unless it reaches its place.
struct Unfinished(PathBuf);

impl Drop for Unfinished {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

impl Replacement {
    pub fn create(target: &Path, buffer: usize) -> io::Result<Self> {
        let mut name = target.as_os_str().to_owned();
        name.push(".tmp");
        let file = File::create(&name)?;

        Ok(Self {
            file: BufWriter::with_capacity(buffer, file),
            unfinished: Unfinished(name.into()),
            target: target.to_owned(),
        })
    }

    pub fn commit(mut self) -> io::Result<()> {
        self.file.flush()?;
        // Closed first: an open file cannot be moved.
        drop(self.file);
        std::fs::rename(&self.unfinished.0, &self.target)?;
        std::mem::forget(self.unfinished);
        Ok(())
    }
}
