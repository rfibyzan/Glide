//! `history.json` and `bookmarks.json`: paths, the latest first.

use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};

use crate::{json, text};

const MOST: usize = 50;

/// The list in memory, saved to its file at every change.
pub struct PathList {
    file: PathBuf,
    items: Vec<String>,
}

impl PathList {
    /// Empty when there is no file or it cannot be read.
    pub fn load(file: &Path) -> Self {
        let items = std::fs::read(file)
            .and_then(|bytes| Ok(parse(&String::from_utf8_lossy(&bytes))?))
            .unwrap_or_else(|error| {
                if error.kind() != ErrorKind::NotFound {
                    eprintln!("Findr: error loading {}: {error}", file.display());
                }

                Vec::new()
            });

        Self { file: file.to_owned(), items }
    }

    pub fn items(&self) -> &[String] {
        &self.items
    }

    pub fn contains(&self, path: &str) -> bool {
        self.items.iter().any(|item| text::eq_ignore_case(item, path))
    }

    /// Puts the path first, wherever it was. Like [`Self::remove`] it takes
    /// effect in memory even when saving fails.
    pub fn add(&mut self, path: &str) -> io::Result<()> {
        self.items.retain(|item| !text::eq_ignore_case(item, path));
        self.items.insert(0, path.to_owned());
        self.items.truncate(MOST);
        json::save(&self.file, &self.items)
    }

    pub fn remove(&mut self, path: &str) -> io::Result<()> {
        if !self.contains(path) {
            return Ok(());
        }

        self.items.retain(|item| !text::eq_ignore_case(item, path));
        json::save(&self.file, &self.items)
    }
}

fn parse(json: &str) -> serde_json::Result<Vec<String>> {
    let items: Option<Vec<Option<String>>> = serde_json::from_str(json.trim_start_matches('\u{feff}'))?;
    Ok(items.unwrap_or_default().into_iter().flatten().filter(|item| !item.is_empty()).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_hand_edited_file_is_read_as_far_as_it_makes_sense() {
        assert_eq!(parse("\u{feff}[\"C:\\\\a\", null, \"\", \"D:\\\\b\"]").unwrap(), [r"C:\a", r"D:\b"]);
        assert!(parse("null").unwrap().is_empty());
        assert!(parse("[1]").is_err());
        assert!(PathList::load(Path::new(r"C:\no such folder\history.json")).items().is_empty());
    }
}
