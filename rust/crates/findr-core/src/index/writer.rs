//! Writes an index file, path by path.

use std::io::{self, Seek, SeekFrom, Write};
use std::path::Path;

use super::file::{ASCII_PATH_FLAG, DIRECTORY_FLAG, HEADER_SIZE, Header};
use crate::replace::Replacement;

const BUFFER_SIZE: usize = 1 << 20;

pub struct IndexWriter {
    replacement: Replacement,
    count: u32,
    length: u64,
}

impl IndexWriter {
    /// Starts a new index that takes the place of `path` when it is finished.
    pub fn create(path: &Path) -> io::Result<Self> {
        let mut replacement = Replacement::create(path, BUFFER_SIZE)?;
        replacement.file.write_all(&[0; HEADER_SIZE])?;
        Ok(Self { replacement, count: 0, length: 0 })
    }

    pub fn write(&mut self, path: &str, is_directory: bool) -> io::Result<()> {
        let directory = if is_directory { DIRECTORY_FLAG } else { 0 };
        let ascii = if path.is_ascii() { ASCII_PATH_FLAG } else { 0 };

        self.replacement.file.write_all(&[directory | ascii])?;
        self.replacement.file.write_all(path.as_bytes())?;
        self.replacement.file.write_all(&[0])?;
        self.count += 1;
        self.length += path.len() as u64 + 2;
        Ok(())
    }

    /// Puts the index in its place. Returns the number of paths in it.
    pub fn finish(mut self) -> io::Result<u32> {
        let header =
            Header { count: self.count, records_offset: HEADER_SIZE as u64, records_length: self.length };
        self.replacement.file.seek(SeekFrom::Start(0))?;
        self.replacement.file.write_all(&header.to_bytes())?;
        self.replacement.commit()?;
        Ok(self.count)
    }
}
