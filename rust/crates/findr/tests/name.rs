//! The program had another name up to version 0.8.0. Nothing in it may still say
//! that: not a text on the screen, a folder, the service or a window class.

use std::path::Path;

const OLD: &str = "glide";
/// How a change list begins, as part of the format of the files. The compiler
/// cuts the text in pieces, so this is only the first of them.
const FORMAT: &str = "glide-de";

#[test]
fn the_program_has_one_name() {
    let program = std::fs::read(env!("CARGO_BIN_EXE_findr")).unwrap();
    // A build for tests names the folder of the source, whatever it is called.
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(3).unwrap();
    let source = source.to_str().unwrap().to_lowercase();

    // Texts for Windows have two bytes for each letter, and begin anywhere.
    let single: String = program.iter().map(|&byte| byte as char).collect();
    let wide = |from: usize| -> String {
        let units = program[from..].as_chunks::<2>().0.iter();
        units.map(|&unit| char::from_u32(u16::from_le_bytes(unit).into()).unwrap_or(' ')).collect()
    };

    for text in [single, wide(0), wide(1)] {
        let text = text.to_lowercase().replace(&source, "").replace(FORMAT, "");
        let left: Vec<&str> = text.match_indices(OLD).map(|(at, _)| around(&text, at)).collect();
        assert!(left.is_empty(), "{} times, such as {:?}", left.len(), &left[..left.len().min(12)]);
    }
}

fn around(text: &str, at: usize) -> &str {
    let start = (0..=at.saturating_sub(20)).rev().find(|&at| text.is_char_boundary(at)).unwrap_or(0);
    let end = (at + 30..text.len()).find(|&at| text.is_char_boundary(at)).unwrap_or(text.len());
    &text[start..end]
}
