//! An index file: a 40-byte header, then one record per path. A record is a
//! flags byte, the path as UTF-8, and a NUL.

use std::fs::{File, OpenOptions};
use std::io::{self, ErrorKind};
use std::os::windows::fs::{FileExt, OpenOptionsExt};
use std::path::{Path, PathBuf};

pub const HEADER_SIZE: usize = 40;
pub const VERSION: u32 = 2;
pub const DIRECTORY_FLAG: u8 = 1;
pub const ASCII_PATH_FLAG: u8 = 2;

const MAGIC: &[u8; 8] = b"GLIDX002";

const FILE_SHARE_READ: u32 = 1;
const FILE_SHARE_WRITE: u32 = 2;
const FILE_SHARE_DELETE: u32 = 4;
const FILE_FLAG_SEQUENTIAL_SCAN: u32 = 0x0800_0000;

#[derive(Clone, Copy, Debug)]
pub struct Header {
    pub count: u32,
    pub records_offset: u64,
    pub records_length: u64,
}

impl Header {
    pub fn to_bytes(self) -> [u8; HEADER_SIZE] {
        let mut bytes = [0; HEADER_SIZE];
        bytes[..8].copy_from_slice(MAGIC);
        bytes[8..12].copy_from_slice(&VERSION.to_le_bytes());
        bytes[12..16].copy_from_slice(&self.count.to_le_bytes());
        bytes[24..32].copy_from_slice(&self.records_offset.to_le_bytes());
        bytes[32..].copy_from_slice(&self.records_length.to_le_bytes());
        bytes
    }
}

/// Opens an index for reading while leaving the service free to replace it.
pub fn open(path: &Path) -> io::Result<File> {
    OpenOptions::new()
        .read(true)
        .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE)
        .custom_flags(FILE_FLAG_SEQUENTIAL_SCAN)
        .open(path)
}

pub fn read_header(file: &File) -> io::Result<Header> {
    let mut header = [0; HEADER_SIZE];

    if file.seek_read(&mut header, 0)? < HEADER_SIZE {
        return Err(invalid("Index file is shorter than its header."));
    }

    if !header.starts_with(MAGIC) {
        return Err(invalid("Not a Glide index file."));
    }

    let u32_at = |at: usize| u32::from_le_bytes(header[at..at + 4].try_into().unwrap());
    let u64_at = |at: usize| u64::from_le_bytes(header[at..at + 8].try_into().unwrap());

    if u32_at(8) != VERSION {
        return Err(invalid(&format!("Unsupported index version {}.", u32_at(8))));
    }

    let header = Header { count: u32_at(12), records_offset: u64_at(24), records_length: u64_at(32) };

    if header.records_offset.checked_add(header.records_length).is_none() {
        return Err(invalid("Index header is damaged."));
    }

    Ok(header)
}

/// The index files at `path`: the file itself, or every one in the folder, by
/// name. Files that are not indexes are left out.
pub fn resolve(path: &Path) -> Vec<PathBuf> {
    if !path.is_dir() {
        return if is_index(path) { vec![path.to_owned()] } else { Vec::new() };
    }

    let mut files: Vec<PathBuf> = std::fs::read_dir(path)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|file| file.extension().is_some_and(|extension| extension.eq_ignore_ascii_case("gidx")))
        .filter(|file| is_index(file))
        .collect();

    files.sort_by_key(|file| file.to_string_lossy().to_uppercase());
    files
}

fn is_index(path: &Path) -> bool {
    open(path).and_then(|file| read_header(&file)).is_ok()
}

pub(super) fn invalid(message: &str) -> io::Error {
    io::Error::new(ErrorKind::InvalidData, message)
}
