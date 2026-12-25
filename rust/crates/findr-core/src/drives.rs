//! What can be said about a path without waiting for a network or a drive
//! that sleeps.

use std::path::Path;

use windows::Win32::Storage::FileSystem::GetDriveTypeW;
use windows::core::PCWSTR;

const FIXED: u32 = 3;

/// Whether the path is on a disk of this machine.
pub fn is_fixed(path: &str) -> bool {
    let &[letter, b':', b'\\' | b'/', ..] = path.as_bytes() else {
        return false;
    };

    let root = [letter.into(), u16::from(b':'), u16::from(b'\\'), 0];
    // SAFETY: the text ends in a zero and outlives the call.
    letter.is_ascii_alphabetic() && unsafe { GetDriveTypeW(PCWSTR(root.as_ptr())) } == FIXED
}

/// True only when the path is surely gone. Elsewhere than on a fixed disk
/// nothing is asked, and nothing is sure.
pub fn is_known_missing(path: &str) -> bool {
    is_fixed(path) && !Path::new(path).exists()
}

/// Whether the path is a folder, as far as can be told without waiting.
pub fn is_known_directory(path: &str) -> bool {
    path.ends_with(['\\', '/']) || (is_fixed(path) && Path::new(path).is_dir())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_fixed_disks_are_asked() {
        let here = env!("CARGO_MANIFEST_DIR");
        let file = format!(r"{here}\Cargo.toml");
        let gone = format!(r"{here}\no such file");

        assert!(is_fixed(here) && is_known_directory(here) && !is_known_missing(here));
        assert!(!is_known_directory(&file) && !is_known_missing(&file) && is_known_missing(&gone));

        for path in [r"\\nas\share\a", "C:", "C:a", r"1:\a", r"é:\a", ""] {
            assert!(!is_fixed(path) && !is_known_missing(path) && !is_known_directory(path), "{path}");
        }

        assert!(is_known_directory(r"\\nas\share\a\"));
    }
}
