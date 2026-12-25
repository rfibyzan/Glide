//! Folder priorities: which paths are lifted, pushed down or left out.

use memchr::{memchr2, memmem};
use windows::Win32::System::Environment::ExpandEnvironmentStringsW;
use windows::core::{HSTRING, PCWSTR};

use crate::settings::FileSearch;
use crate::text;

pub const HIGH_PRIORITY_BOOST: i32 = 800;
pub const NORMAL_PRIORITY_BOOST: i32 = 500;
pub const RARELY_USED_PENALTY: i32 = -1500;

const NODE_MODULES: &str = "node_modules";
const INSIDE_NODE_MODULES: &str = r"\node_modules\";
const DOT_FOLDER: &str = r"\.";

/// The rules of `settings.json`, ready to run on every matching row. Each is
/// kept as bytes for ASCII paths and as UTF-16 for the rest.
pub struct Priorities {
    high: Vec<Rule>,
    normal: Vec<Rule>,
    rarely: Vec<Rule>,
    excluded: Vec<Rule>,
    node_modules: Rule,
    inside_node_modules: Rule,
    dot_folder: memmem::Finder<'static>,
}

struct Rule {
    bytes: Vec<u8>,
    units: Vec<u16>,
}

impl Priorities {
    pub fn new(settings: &FileSearch) -> Self {
        Self {
            high: rules(&settings.high_priority_paths),
            normal: rules(&settings.normal_priority_paths),
            rarely: rules(&settings.rarely_used_paths),
            excluded: rules(&settings.do_not_index_paths),
            node_modules: Rule::new(NODE_MODULES),
            inside_node_modules: Rule::new(INSIDE_NODE_MODULES),
            dot_folder: memmem::Finder::new(DOT_FOLDER),
        }
    }

    pub fn excludes_bytes(&self, path: &[u8]) -> bool {
        self.excluded.iter().any(|rule| rule.is_in_bytes(path))
    }

    pub fn excludes(&self, path: &[u16]) -> bool {
        self.excluded.iter().any(|rule| text::contains_ignore_case(path, &rule.units))
    }

    /// What the path's folder adds to or takes from the score.
    pub fn adjustment_bytes(&self, path: &[u8], name: &[u8]) -> i32 {
        // Dot files, temporary files and system files; node_modules; and
        // anything below a folder named with a leading dot: tool state, not
        // documents.
        if matches!(name.first(), Some(b'.' | b'~' | b'$'))
            || name.eq_ignore_ascii_case(&self.node_modules.bytes)
            || self.dot_folder.find(path).is_some()
            || self.inside_node_modules.is_in_bytes(path)
        {
            return RARELY_USED_PENALTY;
        }

        self.by_folder(|rule| starts_with_bytes(path, &rule.bytes))
    }

    /// Same rules as [`Self::adjustment_bytes`] on UTF-16 units.
    pub fn adjustment(&self, path: &[u16], name: &[u16]) -> i32 {
        let first = name.first().and_then(|&unit| u8::try_from(unit).ok());
        let dot_folder = [b'\\' as u16, b'.' as u16];

        if matches!(first, Some(b'.' | b'~' | b'$'))
            || (name.len() == self.node_modules.units.len()
                && text::starts_with_ignore_case(name, &self.node_modules.units))
            || path.windows(2).any(|pair| pair == dot_folder)
            || text::contains_ignore_case(path, &self.inside_node_modules.units)
        {
            return RARELY_USED_PENALTY;
        }

        self.by_folder(|rule| text::starts_with_ignore_case(path, &rule.units))
    }

    fn by_folder(&self, is_below: impl Fn(&Rule) -> bool) -> i32 {
        if self.high.iter().any(&is_below) {
            HIGH_PRIORITY_BOOST
        } else if self.normal.iter().any(&is_below) {
            NORMAL_PRIORITY_BOOST
        } else if self.rarely.iter().any(&is_below) {
            RARELY_USED_PENALTY
        } else {
            0
        }
    }
}

impl Rule {
    fn new(text: &str) -> Self {
        Self { bytes: text.as_bytes().to_vec(), units: text.encode_utf16().collect() }
    }

    /// Jumps between occurrences of the first byte and compares the rest there.
    fn is_in_bytes(&self, path: &[u8]) -> bool {
        let Some(&first) = self.bytes.first() else {
            return true;
        };
        let Some(last_start) = path.len().checked_sub(self.bytes.len()) else {
            return false;
        };

        let (lower, upper) = (first.to_ascii_lowercase(), first.to_ascii_uppercase());
        let mut from = 0;

        while let Some(at) = memchr2(lower, upper, &path[from..=last_start]) {
            if starts_with_bytes(&path[from + at..], &self.bytes) {
                return true;
            }

            from += at + 1;

            if from > last_start {
                break;
            }
        }

        false
    }
}

fn starts_with_bytes(path: &[u8], prefix: &[u8]) -> bool {
    path.get(..prefix.len()).is_some_and(|start| start.eq_ignore_ascii_case(prefix))
}

fn rules(paths: &[String]) -> Vec<Rule> {
    paths
        .iter()
        .map(|path| expand(path).trim().to_owned())
        .filter(|path| !path.is_empty())
        .map(|path| Rule::new(&path))
        .collect()
}

/// Replaces `%NAME%` with the variable; a name that is not set stays as typed.
fn expand(path: &str) -> String {
    if !path.contains('%') {
        return path.to_owned();
    }

    let source = HSTRING::from(path);
    let mut buffer = vec![0u16; 512];

    loop {
        // SAFETY: the source is NUL-terminated and outlives the call; the API
        // is given the buffer's real length.
        let needed =
            unsafe { ExpandEnvironmentStringsW(PCWSTR(source.as_ptr()), Some(&mut buffer)) } as usize;

        match needed {
            0 => return path.to_owned(),
            _ if needed <= buffer.len() => return String::from_utf16_lossy(&buffer[..needed - 1]),
            _ => buffer.resize(needed, 0),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn adjust(path: &str) -> i32 {
        let priorities = Priorities::new(&FileSearch::default());
        let name = text::name_of(path);
        let units = |s: &str| s.encode_utf16().collect::<Vec<_>>();
        let bytes = priorities.adjustment_bytes(path.as_bytes(), name.as_bytes());

        assert_eq!(bytes, priorities.adjustment(&units(path), &units(name)));
        bytes
    }

    #[test]
    fn start_menu_is_lifted_and_tool_state_pushed_down() {
        assert_eq!(
            adjust(r"C:\ProgramData\Microsoft\Windows\Start Menu\Programs\Visual Studio Code.lnk"),
            NORMAL_PRIORITY_BOOST
        );

        for path in [
            r"D:\Projects\Repo\.gitignore",
            r"D:\Projects\Repo\.git\config",
            r"D:\Docs\~$Proposal.docx",
            r"C:\$SysReset",
            r"D:\Projects\App\node_modules\lodash\index.js",
            r"D:\Projects\App\Node_Modules",
            r"C:\Windows.old\Program Files\app.exe",
            r"C:\windows\notepad.exe",
        ] {
            assert_eq!(adjust(path), RARELY_USED_PENALTY, "{path}");
        }

        assert_eq!(adjust(r"D:\Projects\App\src\main.py"), 0);
    }

    #[test]
    fn recycle_bin_is_left_out() {
        let priorities = Priorities::new(&FileSearch::default());

        assert!(priorities.excludes_bytes(br"C:\$RECYCLE.BIN\S-1-5-21\deleted.txt"));
        assert!(!priorities.excludes_bytes(br"C:\$Recycle"));
        assert!(!priorities.excludes_bytes(b""));
    }

    #[test]
    fn unknown_variables_stay_as_typed() {
        assert_eq!(expand(r"%FINDR_NOT_SET%\x"), r"%FINDR_NOT_SET%\x");
        assert_eq!(expand(r"C:\plain"), r"C:\plain");
        assert_eq!(expand("%SystemRoot%"), std::env::var("SystemRoot").unwrap());
    }
}
