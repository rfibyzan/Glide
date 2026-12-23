//! What changed on a volume since its index was built: the service writes it as
//! `index-c.delta` beside `index-c.gidx`, and a search lays it over the index.
//!
//! The file is UTF-8 text, one change per line after a header, oldest first; the
//! last line for a path wins. `+<TAB>d|f<TAB>path` exists now, `-<TAB>path` does
//! not, and `x<TAB>path` is a deleted folder: nothing the index holds below it
//! exists any more.

use std::collections::HashMap;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex, PoisonError};
use std::time::SystemTime;

use crate::text;

const HEADERS: [&str; 2] = ["glide-delta 2", "glide-delta 1"];

#[derive(Default)]
pub struct IndexDelta {
    /// By path with its case folded; the number is the change's line.
    changes: HashMap<String, (usize, Change)>,
    added: Vec<(String, bool)>,
    trees: Vec<String>,
    removed: usize,
}

#[derive(PartialEq)]
enum Change {
    Added { path: String, is_directory: bool },
    Removed,
    RemovedTree,
}

impl IndexDelta {
    pub fn parse(text: &str) -> Self {
        let mut lines = text.lines();

        if !lines.next().is_some_and(|header| HEADERS.contains(&header)) {
            return Self::default();
        }

        let mut changes = HashMap::new();

        for (at, line) in lines.enumerate() {
            if let Some((path, change)) = parse_line(line) {
                changes.insert(text::fold(&path), (at, change));
            }
        }

        let mut added: Vec<_> = changes
            .values()
            .filter_map(|(at, change)| match change {
                Change::Added { path, is_directory } => Some((*at, path.clone(), *is_directory)),
                _ => None,
            })
            .collect();
        added.sort_unstable_by_key(|&(at, ..)| at);

        Self {
            removed: changes.len() - added.len(),
            added: added.into_iter().map(|(_, path, is_directory)| (path, is_directory)).collect(),
            trees: changes
                .iter()
                .filter(|(_, (_, change))| *change == Change::RemovedTree)
                .map(|(prefix, _)| prefix.clone())
                .collect(),
            changes,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.changes.is_empty()
    }

    /// Paths and folders that went away.
    pub fn removed_count(&self) -> usize {
        self.removed
    }

    /// Folders deleted whole; each can hide any number of index rows.
    pub fn removed_tree_count(&self) -> usize {
        self.trees.len()
    }

    /// What exists now, oldest change first, with whether it is a folder.
    pub fn added(&self) -> &[(String, bool)] {
        &self.added
    }

    /// True when an index row at `path` must not be shown: the delta names it,
    /// or a folder above it was deleted.
    pub fn hides(&self, path: &str) -> bool {
        if self.is_empty() {
            return false;
        }

        let path = text::fold(path);
        self.changes.contains_key(&path) || self.trees.iter().any(|tree| path.starts_with(tree.as_str()))
    }
}

fn parse_line(line: &str) -> Option<(String, Change)> {
    if let Some(path) = line.strip_prefix("-\t") {
        return (!path.is_empty()).then(|| (path.to_owned(), Change::Removed));
    }

    if let Some(folder) = line.strip_prefix("x\t") {
        let name = folder.trim_end_matches('\\');
        let is_folder = !name.is_empty() && !name.ends_with(':');
        // Kept with a backslash at its end, so that it is a prefix of paths
        // below the folder and of no other.
        return is_folder.then(|| (format!("{name}\\"), Change::RemovedTree));
    }

    let (kind, path) = line.strip_prefix("+\t")?.split_once('\t')?;
    let is_change = kind.chars().count() == 1 && !path.is_empty();
    is_change.then(|| (path.to_owned(), Change::Added { path: path.to_owned(), is_directory: kind == "d" }))
}

struct Cached {
    length: u64,
    written: Option<SystemTime>,
    delta: Arc<IndexDelta>,
}

static CACHE: LazyLock<Mutex<HashMap<PathBuf, Cached>>> = LazyLock::new(Mutex::default);

/// The delta beside an index, read again only when the file changed. No file
/// means no changes; one that cannot be read right now means the last one seen.
pub fn load_for(index: &Path) -> Arc<IndexDelta> {
    let path = index.with_extension("delta");
    let mut cache = CACHE.lock().unwrap_or_else(PoisonError::into_inner);

    let (length, written) = match std::fs::metadata(&path) {
        Ok(file) => (file.len(), file.modified().ok()),
        Err(error) => {
            if error.kind() == ErrorKind::NotFound {
                cache.remove(&path);
            }

            return last_seen(&cache, &path);
        }
    };

    if let Some(cached) = cache.get(&path)
        && (cached.length, cached.written) == (length, written)
    {
        return cached.delta.clone();
    }

    let Ok(bytes) = std::fs::read(&path) else {
        return last_seen(&cache, &path);
    };

    let delta = Arc::new(IndexDelta::parse(&String::from_utf8_lossy(&bytes)));
    cache.insert(path, Cached { length, written, delta: delta.clone() });
    delta
}

fn last_seen(cache: &HashMap<PathBuf, Cached>, path: &Path) -> Arc<IndexDelta> {
    cache.get(path).map(|cached| cached.delta.clone()).unwrap_or_default()
}
