//! JSON files as the C# launcher writes them, byte for byte: either one can
//! save a file without the other's version of it looking changed.

use std::io::{self, Write};
use std::path::Path;

use serde::Serialize;

use crate::replace::Replacement;

const BUFFER: usize = 4096;

/// Writes the file whole or not at all, and makes its folder when needed.
pub(crate) fn save(path: &Path, value: &impl Serialize) -> io::Result<()> {
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder)?;
    }

    let mut replacement = Replacement::create(path, BUFFER)?;
    replacement.file.write_all(format(value)?.as_bytes())?;
    replacement.commit()
}

/// Two spaces per level, Windows line ends, and .NET's cautious escapes:
/// everything outside ASCII, and the characters that mean something in HTML.
fn format(value: &impl Serialize) -> io::Result<String> {
    let plain = serde_json::to_string_pretty(value)?;
    let mut text = String::with_capacity(plain.len() * 9 / 8);
    let mut chars = plain.chars();

    while let Some(c) = chars.next() {
        match c {
            // Only between values: inside a text it is escaped.
            '\n' => text.push_str("\r\n"),
            '\\' => match chars.next() {
                Some('"') => escape(&mut text, '"'),
                Some('u') => {
                    text.push_str("\\u");
                    text.extend(chars.by_ref().take(4).map(|digit| digit.to_ascii_uppercase()));
                }
                other => {
                    text.push('\\');
                    text.extend(other);
                }
            },
            '&' | '\'' | '+' | '<' | '>' | '`' | '\x7f'.. => escape(&mut text, c),
            c => text.push(c),
        }
    }

    Ok(text)
}

fn escape(text: &mut String, c: char) {
    for unit in c.encode_utf16(&mut [0; 2]) {
        text.push_str(&format!("\\u{unit:04X}"));
    }
}
