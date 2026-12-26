//! Reading records through a fixed buffer.

use std::fs::File;
use std::io;
use std::os::windows::fs::FileExt;

use memchr::memchr;

use super::file::{Header, invalid};

const BUFFER_BYTES: usize = 128 * 1024;

pub(super) struct Record<'a> {
    pub flags: u8,
    pub path: &'a [u8],
}

/// Splits stretches of an index into records. One reader serves many
/// stretches, so its buffer is allocated once per worker.
pub(super) struct RecordReader {
    buffer: Box<[u8]>,
    start: usize,
    filled: usize,
    position: u64,
    end: u64,
}

impl RecordReader {
    pub fn new() -> Self {
        Self { buffer: vec![0; BUFFER_BYTES].into(), start: 0, filled: 0, position: 0, end: 0 }
    }

    /// Moves to the bytes from `start` to `end`, which must begin on a record.
    pub fn seek(&mut self, start: u64, end: u64) {
        (self.start, self.filled) = (0, 0);
        (self.position, self.end) = (start, end);
    }

    pub fn next(&mut self, file: &File) -> io::Result<Option<Record<'_>>> {
        let length = loop {
            // The flags byte can be 0, so the end is looked for after it.
            if self.start + 1 < self.filled
                && let Some(length) = memchr(0, &self.buffer[self.start + 1..self.filled])
            {
                break length;
            }

            if !self.fill(file)? {
                return Ok(None);
            }
        };

        let path = self.start + 1;
        self.start = path + length + 1;
        Ok(Some(Record { flags: self.buffer[path - 1], path: &self.buffer[path..path + length] }))
    }

    /// Reads on behind what is left of the buffer. False at the end.
    fn fill(&mut self, file: &File) -> io::Result<bool> {
        self.buffer.copy_within(self.start..self.filled, 0);
        self.filled -= self.start;
        self.start = 0;

        if self.filled == self.buffer.len() {
            return Err(invalid("Index record is longer than the read buffer."));
        }

        if self.position >= self.end {
            return Ok(false);
        }

        let room = (self.buffer.len() - self.filled) as u64;
        let wanted = room.min(self.end - self.position) as usize;
        let read = file.seek_read(&mut self.buffer[self.filled..self.filled + wanted], self.position)?;

        if read == 0 {
            return Err(invalid("Index file ends inside the record area."));
        }

        self.filled += read;
        self.position += read as u64;
        Ok(true)
    }
}

/// Cuts the record area into stretches of about `size` bytes that each begin on
/// a record.
pub(super) fn cut(file: &File, header: Header, size: u64) -> io::Result<Vec<(u64, u64)>> {
    let first = header.records_offset;
    let end = first + header.records_length;
    let mut cuts = Vec::new();
    let mut start = first;
    let mut target = first + size;

    while start < end {
        let stop = if target >= end { end } else { record_at_or_after(file, target, end)? };

        if stop > start {
            cuts.push((start, stop));
            start = stop;
        }

        target += size;
    }

    Ok(cuts)
}

/// The first record that begins at or after `target`, which is inside the
/// record area. The flags byte can be 0, so a NUL ends a record only when the
/// byte before it is not NUL; a NUL right after an end is the next record's
/// flags.
fn record_at_or_after(file: &File, target: u64, end: u64) -> io::Result<u64> {
    let mut probe = [0; 4096];
    let mut before = [0; 1];

    if file.seek_read(&mut before, target - 2)? == 0 {
        return Ok(end);
    }

    let mut previous_is_nul = before[0] == 0;
    let mut position = target - 1;

    while position < end {
        let wanted = (probe.len() as u64).min(end - position) as usize;
        let read = file.seek_read(&mut probe[..wanted], position)?;

        if read == 0 {
            break;
        }

        for (at, &byte) in probe[..read].iter().enumerate() {
            let is_nul = byte == 0;

            if is_nul {
                let start = position + at as u64 + u64::from(!previous_is_nul);

                if start >= target {
                    return Ok(start);
                }
            }

            previous_is_nul = is_nul;
        }

        position += read as u64;
    }

    Ok(end)
}
