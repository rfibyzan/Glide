//! The contents of one folder, for a query typed as a path. Read from the disk
//! and not from the index, so it works for network shares and USB sticks too.

use std::cmp::Reverse;
use std::os::windows::fs::MetadataExt;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::index::search::SearchError;
use crate::scorer::{SearchResult, TopList};
use crate::{matcher, text};

const HIDDEN: u32 = 0x2;
const SYSTEM: u32 = 0x4;
const DIRECTORY: u32 = 0x10;

const PREFIX_BONUS: i32 = 2000;
const MOST_READ: usize = 20_000;

/// The best `limit` rows for `filter`, or all by name when it is empty. A
/// folder that cannot be read has no rows.
pub fn list(
    folder: &str,
    filter: &str,
    limit: usize,
    show_hidden: bool,
    cancel: &AtomicBool,
) -> Result<Vec<SearchResult>, SearchError> {
    let entries = std::path::absolute(folder).and_then(std::fs::read_dir);
    let (Ok(entries), true) = (entries, limit > 0) else {
        return Ok(Vec::new());
    };

    let pattern: Vec<u16> = text::lower(filter.trim()).encode_utf16().collect();
    let skipped = if show_hidden { 0 } else { HIDDEN | SYSTEM };
    let mut top = TopList::new(limit);

    // An error, such as a share that went away, ends the listing.
    let visible = entries.map_while(Result::ok).filter_map(|entry| {
        // Windows returned these along with the name.
        let attributes = entry.metadata().ok()?.file_attributes();
        (attributes & skipped == 0).then_some((entry, attributes & DIRECTORY != 0))
    });

    for (read, (entry, is_directory)) in visible.take(MOST_READ).enumerate() {
        if read % 256 == 255 && cancel.load(Ordering::Relaxed) {
            return Err(SearchError::Cancelled);
        }

        let mut score = 0;

        if !pattern.is_empty() {
            let name: Vec<u16> = entry.file_name().to_string_lossy().encode_utf16().collect();
            let Some(matched) = matcher::score(&pattern, &name) else {
                continue;
            };

            score = matched;

            if text::starts_with_ignore_case(&name, &pattern) {
                score += PREFIX_BONUS;
            }
        }

        // A folder before a file that matches as well.
        top.offer(score + i32::from(is_directory), &entry.path().to_string_lossy(), is_directory);
    }

    let mut rows = top.into_rows();

    if pattern.is_empty() {
        rows.sort_by_cached_key(|row| (Reverse(row.is_directory), text::fold(text::name_of(&row.path))));
    } else {
        for row in &mut rows {
            let name: Vec<u16> = text::name_of(&row.path).encode_utf16().collect();
            row.positions = matcher::positions(&pattern, &name);
        }
    }

    Ok(rows)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_that_cannot_be_read_has_no_rows() {
        let cancel = AtomicBool::new(false);

        for folder in
            [r"C:\no such folder\", "", r"\\?\nothing", concat!(env!("CARGO_MANIFEST_DIR"), r"\Cargo.toml")]
        {
            assert!(list(folder, "", 10, true, &cancel).unwrap().is_empty(), "{folder}");
        }
    }

    #[test]
    fn hidden_files_and_a_cancelled_listing() {
        let folder = std::env::temp_dir().join(format!("findr-browse-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();

        for number in 0..300 {
            std::fs::write(folder.join(format!("file{number}")), "").unwrap();
        }

        let hidden = folder.join("hidden");
        std::fs::write(&hidden, "").unwrap();
        let hid = std::process::Command::new("attrib").arg("+h").arg(&hidden).status().unwrap();
        assert!(hid.success());

        let count = |show_hidden, cancel| {
            let folder = folder.to_str().unwrap();
            list(folder, "", 1000, show_hidden, &AtomicBool::new(cancel)).map(|rows| rows.len())
        };
        let counts = (count(false, false), count(true, false), count(false, true));
        std::fs::remove_dir_all(&folder).unwrap();

        assert!(matches!(counts, (Ok(300), Ok(301), Err(SearchError::Cancelled))));
    }
}
