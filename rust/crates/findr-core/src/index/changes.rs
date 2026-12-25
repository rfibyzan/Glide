//! What changed on a volume since its index was built, as the journal tells
//! it, and writing that to the file `delta.rs` reads.

use std::collections::{HashMap, HashSet};
use std::io::{self, ErrorKind, Write};
use std::path::Path;

use super::delta::HEADER;
use super::usn::{self, Record};
use crate::replace::Replacement;
use crate::text;

const BUFFER_SIZE: usize = 16 * 1024;

/// The last change of every path that changed.
#[derive(Default)]
pub struct Changes {
    /// By path with its case folded; a deleted tree by the folder's path with a
    /// backslash at its end.
    entries: HashMap<String, Entry>,
    /// Counts the changes, so that they can be written in their order.
    sequence: u64,
    trees: usize,
}

struct Entry {
    sequence: u64,
    path: String,
    change: Change,
}

#[derive(Clone, Copy, PartialEq)]
enum Change {
    Added { is_directory: bool },
    Removed,
    RemovedTree,
}

impl Changes {
    pub fn add(&mut self, path: String, is_directory: bool) {
        self.set(text::fold(&path), path, Change::Added { is_directory });
    }

    pub fn remove(&mut self, path: String) {
        self.set(text::fold(&path), path, Change::Removed);
    }

    /// The folder is gone with everything in it. What is recorded below it
    /// later, when it is made again, stands.
    pub fn remove_tree(&mut self, folder: String) {
        self.remove(folder.clone());
        self.set(text::fold(&folder) + "\\", folder, Change::RemovedTree);
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Folders deleted whole; each can hide any number of index rows.
    pub fn trees(&self) -> usize {
        self.trees
    }

    /// Replaces the file at `path`, or deletes it when there are no changes.
    /// After an error the file is as it was.
    pub fn save(&mut self, path: &Path) -> io::Result<()> {
        self.prune();

        if self.is_empty() {
            return match std::fs::remove_file(path) {
                Err(error) if error.kind() != ErrorKind::NotFound => Err(error),
                _ => Ok(()),
            };
        }

        let mut entries: Vec<_> = self.entries.values().collect();
        entries.sort_unstable_by_key(|entry| entry.sequence);

        let mut replacement = Replacement::create(path, BUFFER_SIZE)?;
        let file = &mut replacement.file;
        writeln!(file, "{HEADER}")?;

        for Entry { path, change, .. } in entries {
            let kind = match change {
                Change::Added { is_directory: true } => "+\td",
                Change::Added { is_directory: false } => "+\tf",
                Change::Removed => "-",
                Change::RemovedTree => "x",
            };
            writeln!(file, "{kind}\t{path}")?;
        }

        replacement.commit()
    }

    fn set(&mut self, key: String, path: String, change: Change) {
        self.sequence += 1;
        self.trees += usize::from(change == Change::RemovedTree);

        let entry = Entry { sequence: self.sequence, path, change };

        if let Some(old) = self.entries.insert(key, entry) {
            self.trees -= usize::from(old.change == Change::RemovedTree);
        }
    }

    /// Drops the changes below each folder that was deleted after them. Done
    /// once for all, because a tree is deleted folder by folder.
    fn prune(&mut self) {
        if self.trees == 0 {
            return;
        }

        let is_stale = |path: &str, sequence: u64| {
            path.match_indices('\\').any(|(at, _)| {
                at + 1 < path.len()
                    && self.entries.get(&path[..=at]).is_some_and(|folder| folder.sequence > sequence)
            })
        };

        let stale: Vec<String> = self
            .entries
            .iter()
            .filter(|(path, entry)| is_stale(path, entry.sequence))
            .map(|(path, _)| path.clone())
            .collect();

        for path in stale {
            if self.entries.remove(&path).is_some_and(|entry| entry.change == Change::RemovedTree) {
                self.trees -= 1;
            }
        }
    }
}

const MAX_CACHED_FOLDERS: usize = 4096;

/// Reads a record may wait for its folder's own removal record.
const ORPHAN_PATIENCE: u8 = 2;

/// A search compares every row with each deleted folder; with more than this a
/// rebuild is cheaper.
const MAX_TREES: usize = 200;

/// Turns journal records into [`Changes`].
///
/// A record names its folder by number only, and the folder is looked up a
/// moment later, when it may be gone: made, filled and deleted between two
/// reads. NTFS deletes a folder only once it is empty, so the folder's own
/// removal follows in the journal and accounts for such a record. One that is
/// not accounted for within [`ORPHAN_PATIENCE`] reads needs a rebuild, and so
/// does a renamed folder, whose contents only a rebuild can list.
#[derive(Default)]
pub struct Recorder {
    changes: Changes,
    needs_rebuild: bool,
    folders: HashMap<u64, String>,
    /// Folders that could not be found, with the reads they have waited.
    missing: HashMap<u64, u8>,
    /// Folders removed in this read.
    removed: HashSet<u64>,
}

impl Recorder {
    pub fn changes(&mut self) -> &mut Changes {
        &mut self.changes
    }

    pub fn needs_rebuild(&self) -> bool {
        self.needs_rebuild
    }

    /// Records one change. `path_of` finds the path of a folder by its id.
    /// Returns true when the changes are different now.
    pub fn apply(&mut self, record: &Record, path_of: impl FnOnce(u64) -> Option<String>) -> bool {
        let is_removal = record.is_removal();

        if !is_removal && !record.is_addition() {
            return false;
        }

        if is_removal && record.is_directory() {
            self.removed.insert(usn::number(record.id));

            if record.reason & usn::RENAME_OLD_NAME != 0 {
                // The paths of folders below it are different now.
                self.folders.clear();
                self.needs_rebuild = true;
            }
        }

        let Some(folder) = self.folder(record.parent, path_of) else {
            self.missing.entry(usn::number(record.parent)).or_default();
            return false;
        };

        let mut path = folder.to_owned();

        if !path.ends_with('\\') {
            path.push('\\');
        }

        record.push_name(&mut path);

        match (is_removal, record.is_directory()) {
            (true, true) => self.changes.remove_tree(path),
            (true, false) => self.changes.remove(path),
            (false, is_directory) => self.changes.add(path, is_directory),
        }

        self.needs_rebuild |= self.changes.trees() > MAX_TREES;
        true
    }

    /// Called after each read of the journal.
    pub fn end_batch(&mut self) {
        self.missing.retain(|folder, waited| {
            *waited += 1;
            let is_explained = self.removed.contains(folder);
            let has_waited = *waited >= ORPHAN_PATIENCE;
            self.needs_rebuild |= has_waited && !is_explained;
            !is_explained && !has_waited
        });
        self.removed.clear();
    }

    /// Starts over after a rebuild: the index holds everything.
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    fn folder(&mut self, id: u64, path_of: impl FnOnce(u64) -> Option<String>) -> Option<&str> {
        if !self.folders.contains_key(&id) {
            let path = path_of(id)?;

            if self.folders.len() >= MAX_CACHED_FOLDERS {
                self.folders.clear();
            }

            self.folders.insert(id, path);
        }

        self.folders.get(&id).map(String::as_str)
    }
}
