//! Records of a volume's change journal, as `FSCTL_ENUM_USN_DATA` and
//! `FSCTL_READ_USN_JOURNAL` hand them over (`USN_RECORD_V2`): a file's record
//! number, its parent's, and its name. A path is put together from the parents.

use std::iter;

/// The record number NTFS gives the root folder of every volume.
pub const ROOT: u64 = 5;

pub const FILE_CREATE: u32 = 0x0100;
pub const FILE_DELETE: u32 = 0x0200;
pub const RENAME_OLD_NAME: u32 = 0x1000;
pub const RENAME_NEW_NAME: u32 = 0x2000;

pub const DIRECTORY: u32 = 0x10;

const HEADER_SIZE: usize = 60;

/// The number of a file's record in the MFT. The 16 bits above it count how
/// often the record was used again.
pub fn number(id: u64) -> u64 {
    id & 0x0000_FFFF_FFFF_FFFF
}

#[derive(Clone, Copy, Debug)]
pub struct Record<'a> {
    pub id: u64,
    pub parent: u64,
    pub attributes: u32,
    /// Why the journal has this record; zero when the MFT is listed.
    pub reason: u32,
    /// UTF-16, low byte first.
    pub name: &'a [u8],
}

impl Record<'_> {
    pub fn is_root(&self) -> bool {
        number(self.id) == ROOT
    }

    pub fn is_directory(&self) -> bool {
        self.attributes & DIRECTORY != 0
    }

    /// The name stopped existing at this place: deleted, or renamed away.
    pub fn is_removal(&self) -> bool {
        self.reason & (FILE_DELETE | RENAME_OLD_NAME) != 0
    }

    /// The name started existing at this place: created, or renamed to.
    pub fn is_addition(&self) -> bool {
        !self.is_removal() && self.reason & (FILE_CREATE | RENAME_NEW_NAME) != 0
    }

    /// Adds the name to `path`. Half a surrogate pair, which NTFS allows and
    /// UTF-8 does not, becomes U+FFFD.
    pub fn push_name(&self, path: &mut String) {
        let (units, odd) = self.name.as_chunks::<2>();
        let units = units.iter().map(|unit| u16::from_le_bytes(*unit));
        path.extend(char::decode_utf16(units).map(|c| c.unwrap_or(char::REPLACEMENT_CHARACTER)));

        if !odd.is_empty() {
            path.push(char::REPLACEMENT_CHARACTER);
        }
    }
}

/// The records of one block, up to its end or to one that is damaged. Records
/// of another version have ids of another size and are left out.
pub fn records(mut block: &[u8]) -> impl Iterator<Item = Record<'_>> {
    iter::from_fn(move || {
        loop {
            let length = u32::from_le_bytes(*block.first_chunk()?) as usize;

            if length < HEADER_SIZE {
                return None;
            }

            let (record, rest) = block.split_at_checked(length)?;
            block = rest;

            if u16_at(record, 4) == 2 {
                let name = u16_at(record, 58) as usize;
                return Some(Record {
                    id: u64_at(record, 8),
                    parent: u64_at(record, 16),
                    reason: u32_at(record, 40),
                    attributes: u32_at(record, 52),
                    name: record.get(name..name + u16_at(record, 56) as usize).filter(|n| !n.is_empty())?,
                });
            }
        }
    })
}

fn u16_at(record: &[u8], at: usize) -> u16 {
    u16::from_le_bytes(record[at..at + 2].try_into().unwrap())
}

fn u32_at(record: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(record[at..at + 4].try_into().unwrap())
}

fn u64_at(record: &[u8], at: usize) -> u64 {
    u64::from_le_bytes(record[at..at + 8].try_into().unwrap())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bytes(version: u16, id: u64, name: &str) -> Vec<u8> {
        let name: Vec<u8> = name.encode_utf16().flat_map(u16::to_le_bytes).collect();
        let mut record = vec![0; (HEADER_SIZE + name.len()).next_multiple_of(8)];
        let length = record.len() as u32;
        record[..4].copy_from_slice(&length.to_le_bytes());
        record[4..6].copy_from_slice(&version.to_le_bytes());
        record[8..16].copy_from_slice(&id.to_le_bytes());
        record[40..44].copy_from_slice(&RENAME_NEW_NAME.to_le_bytes());
        record[52..56].copy_from_slice(&DIRECTORY.to_le_bytes());
        record[56..58].copy_from_slice(&(name.len() as u16).to_le_bytes());
        record[58..60].copy_from_slice(&(HEADER_SIZE as u16).to_le_bytes());
        record[HEADER_SIZE..HEADER_SIZE + name.len()].copy_from_slice(&name);
        record
    }

    fn names(block: &[u8]) -> Vec<String> {
        records(block)
            .map(|record| {
                let mut name = String::new();
                record.push_name(&mut name);
                name
            })
            .collect()
    }

    #[test]
    fn records_follow_each_other() {
        let block = [bytes(2, 10, "Users"), bytes(3, 11, "other version"), bytes(2, 12, "é😀")].concat();
        assert_eq!(names(&block), ["Users", "é😀"]);

        let first = records(&block).next().unwrap();
        assert!(first.id == 10 && first.is_directory() && first.is_addition() && !first.is_removal());
    }

    #[test]
    fn a_damaged_record_ends_the_block() {
        let whole = bytes(2, 10, "Users");
        let mut name_outside = whole.clone();
        name_outside[56] = 200;
        let mut no_length = whole.clone();
        no_length[0] = 0;
        let mut endless = whole.clone();
        endless[..4].fill(0xFF);

        for damaged in [&whole[..whole.len() - 4], &whole[..3], &name_outside, &no_length, &endless, &[]] {
            assert_eq!(names(&[&whole, damaged].concat()), ["Users"]);
        }
    }
}
