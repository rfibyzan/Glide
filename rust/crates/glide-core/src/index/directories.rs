//! Every folder of a volume, packed: a system drive has over 300,000, so each
//! is a row of 16 bytes and a name in one shared string.

use super::usn::{self, Record};

// A path has at most 32,767 characters and each folder in it takes two, so a
// longer way to the root goes round in a circle.
const MAX_DEPTH: usize = 16_384;

const ROOT: u32 = usn::ROOT as u32;
const ROOT_ROW: u32 = u32::MAX;
const NO_ROW: u32 = u32::MAX - 1;

#[derive(Default)]
pub struct Directories {
    /// In the order the folders were first seen, which is their order in the index.
    rows: Vec<Row>,
    names: String,
    /// Row numbers plus one, zero for free, found by hashing the record number.
    slots: Vec<u32>,
}

/// NTFS holds fewer than 2^32 files, so a record number fits in 32 bits.
struct Row {
    number: u32,
    /// The parent's record number, and once linked its row.
    parent: u32,
    name_start: u32,
    name_length: u32,
}

impl Directories {
    /// Adds a folder. A second record for the same number replaces the first.
    pub fn add(&mut self, record: &Record) {
        let Ok(number) = u32::try_from(usn::number(record.id)) else {
            return;
        };

        let start = self.names.len();
        record.push_name(&mut self.names);

        let row = Row {
            number,
            parent: usn::number(record.parent).try_into().unwrap_or(NO_ROW),
            name_start: start.try_into().expect("a volume has less than 4 GB of folder names"),
            name_length: (self.names.len() - start) as u32,
        };

        if (self.rows.len() + 1) * 2 > self.slots.len() {
            self.grow();
        }

        let slot = self.slot(number);

        match self.slots[slot] {
            0 => {
                self.rows.push(row);
                self.slots[slot] = self.rows.len() as u32;
            }
            taken => self.rows[taken as usize - 1] = row,
        }
    }

    /// Turns parents from record numbers into rows, once every folder is in.
    pub fn link(&mut self) {
        for at in 0..self.rows.len() {
            self.rows[at].parent = match self.rows[at].parent {
                ROOT => ROOT_ROW,
                parent => self.find(parent.into()).map_or(NO_ROW, |row| row as u32),
            };
        }
    }

    pub fn len(&self) -> usize {
        self.rows.len()
    }

    pub fn number(&self, row: usize) -> u64 {
        self.rows[row].number.into()
    }

    pub fn find(&self, number: u64) -> Option<usize> {
        let number = u32::try_from(number).ok().filter(|_| !self.rows.is_empty())?;
        (self.slots[self.slot(number)] as usize).checked_sub(1)
    }

    /// Writes the folder's path into `path`, which holds the volume's root in
    /// its first `root` bytes. False when the parents do not lead to the root.
    pub fn path(&self, row: usize, root: usize, path: &mut String, chain: &mut Vec<u32>) -> bool {
        chain.clear();
        let mut next = row as u32;

        while next != ROOT_ROW {
            if next == NO_ROW || chain.len() > MAX_DEPTH {
                return false;
            }

            chain.push(next);
            next = self.rows[next as usize].parent;
        }

        path.truncate(root);

        for (depth, &row) in chain.iter().rev().enumerate() {
            if depth > 0 {
                path.push('\\');
            }

            let Row { name_start, name_length, .. } = self.rows[row as usize];
            path.push_str(&self.names[name_start as usize..][..name_length as usize]);
        }

        true
    }

    /// The slot that holds `number`, or the free one it would go into.
    fn slot(&self, number: u32) -> usize {
        let mask = self.slots.len() - 1;
        let mut slot = (u64::from(number).wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 32) as usize & mask;

        while self.slots[slot] != 0 && self.rows[self.slots[slot] as usize - 1].number != number {
            slot = (slot + 1) & mask;
        }

        slot
    }

    fn grow(&mut self) {
        let size = (self.slots.len() * 2).max(1 << 12);
        // The old slots go first, so that both are never held at once.
        self.slots = Vec::new();
        self.slots.resize(size, 0);

        for at in 0..self.rows.len() {
            let slot = self.slot(self.rows[at].number);
            self.slots[slot] = at as u32 + 1;
        }
    }
}
