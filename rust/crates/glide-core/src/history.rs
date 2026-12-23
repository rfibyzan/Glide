//! `history.json`: what was opened before, most recent first. Reading only: the
//! launcher still writes the file.

use std::io::ErrorKind;
use std::path::Path;

/// The opened paths; empty when there is no file or it cannot be read.
pub fn load(path: &Path) -> Vec<String> {
    match std::fs::read(path) {
        Ok(bytes) => parse(&String::from_utf8_lossy(&bytes)).unwrap_or_else(|error| {
            eprintln!("Glide: error loading history: {error}");
            Vec::new()
        }),
        Err(error) => {
            if error.kind() != ErrorKind::NotFound {
                eprintln!("Glide: error loading history: {error}");
            }

            Vec::new()
        }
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
        assert!(load(Path::new(r"C:\no such folder\history.json")).is_empty());
    }
}
