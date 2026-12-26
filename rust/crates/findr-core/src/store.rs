//! Paths kept in memory, for a PC without the index service: found by walking
//! a folder, or read from a list.

use std::collections::VecDeque;
use std::io;
use std::os::windows::fs::MetadataExt;
use std::path::Path;

use crate::priority::Priorities;
use crate::scorer::{SearchResult, Terms, TopList};

const SYSTEM: u32 = 0x4;
const DIRECTORY: u32 = 0x10;
const REPARSE_POINT: u32 = 0x400;

#[derive(Default)]
pub struct Store {
    /// All paths, one after the other.
    text: String,
    /// Where each path ends, and whether it is a folder.
    ends: Vec<(usize, bool)>,
}

impl Store {
    /// Reads one path per line. Empty lines and those that start with `#` are
    /// skipped; a separator at the end marks a folder.
    pub fn parse(lines: &str) -> Self {
        let mut store = Self::default();

        for line in lines.trim_start_matches('\u{feff}').lines().map(str::trim) {
            if line.is_empty() || line.starts_with('#') {
                continue;
            }

            let path = line.trim_end_matches(['\\', '/']);
            let is_directory = path.len() < line.len();

            // "C:" alone would be the current folder of that drive.
            if is_directory && path.len() == 2 && path.ends_with(':') {
                store.add(&format!(r"{path}\"), true);
            } else {
                store.add(path, is_directory);
            }
        }

        store
    }

    /// Walks a folder, level by level, until `most` paths are found. What
    /// Windows hides as its own is left out, and links are not followed, so a
    /// junction cannot lead the walk in circles.
    pub fn scan(root: &Path, most: usize) -> io::Result<Self> {
        let mut store = Self::default();
        let mut entries = std::fs::read_dir(root)?;
        let mut folders = VecDeque::new();

        loop {
            for entry in entries.map_while(Result::ok) {
                let Ok(attributes) = entry.metadata().map(|file| file.file_attributes()) else {
                    continue;
                };

                if attributes & (SYSTEM | REPARSE_POINT) != 0 {
                    continue;
                }

                if store.ends.len() == most {
                    return Ok(store);
                }

                let is_directory = attributes & DIRECTORY != 0;
                store.add(&entry.path().to_string_lossy(), is_directory);

                if is_directory {
                    folders.push_back(entry.path());
                }
            }

            entries = loop {
                match folders.pop_front().map(std::fs::read_dir) {
                    None => return Ok(store),
                    Some(Ok(entries)) => break entries,
                    Some(Err(_)) => {}
                }
            };
        }
    }

    pub fn len(&self) -> usize {
        self.ends.len()
    }

    pub fn is_empty(&self) -> bool {
        self.ends.is_empty()
    }

    /// The best `limit` rows, or the first ones for a query without terms.
    pub fn search(&self, query: &str, limit: usize, priorities: &Priorities) -> Vec<SearchResult> {
        let terms = Terms::new(query);

        if limit == 0 {
            return Vec::new();
        }

        if terms.is_empty() {
            let first = self.paths().take(limit);
            return first
                .map(|(path, is_directory)| SearchResult {
                    path: path.to_owned(),
                    is_directory,
                    score: 0,
                    positions: Vec::new(),
                })
                .collect();
        }

        let mut top = TopList::new(limit);

        for (path, is_directory) in self.paths() {
            if let Some(score) = terms.score(path, priorities, top.floor()) {
                top.offer(score, path, is_directory);
            }
        }

        let mut rows = top.into_rows();

        for row in &mut rows {
            row.positions = terms.highlight(&row.path);
        }

        rows
    }

    fn add(&mut self, path: &str, is_directory: bool) {
        self.text.push_str(path);
        self.ends.push((self.text.len(), is_directory));
    }

    fn paths(&self) -> impl Iterator<Item = (&str, bool)> {
        let mut start = 0;

        self.ends.iter().map(move |&(end, is_directory)| {
            let path = &self.text[start..end];
            start = end;
            (path, is_directory)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_is_walked_level_by_level_up_to_the_limit() {
        let root = std::env::temp_dir().join(format!("findr-store-{}", std::process::id()));
        std::fs::create_dir_all(root.join(r"a\deep")).unwrap();
        std::fs::write(root.join(r"a\deep\last.txt"), "").unwrap();
        std::fs::write(root.join("b.txt"), "").unwrap();

        let names = |most| {
            let store = Store::scan(&root, most).unwrap();
            let names = store.paths().map(|(path, is_directory)| {
                (path.strip_prefix(root.to_str().unwrap()).unwrap().to_owned(), is_directory)
            });
            names.collect::<Vec<_>>()
        };
        let (all, two) = (names(100), names(2));
        std::fs::remove_dir_all(&root).unwrap();

        let expected = [(r"\a", true), (r"\b.txt", false), (r"\a\deep", true), (r"\a\deep\last.txt", false)];
        assert_eq!(all, expected.map(|(path, is_directory)| (path.to_owned(), is_directory)));
        assert_eq!(two, all[..2]);
        assert!(Store::scan(&root, 10).is_err());
    }
}
