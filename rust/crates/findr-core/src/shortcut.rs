//! Keyboard shortcuts, between the way settings spell them and the numbers
//! `RegisterHotKey` takes.

use std::fmt;

use crate::text;

const ALT: u32 = 1;
const CONTROL: u32 = 2;
const SHIFT: u32 = 4;
const WINDOWS: u32 = 8;

const F1: u32 = 0x70;
const F12: u32 = 0x7B;

/// Virtual keys with their spellings, the one to write first. The signs are
/// where a US keyboard has them, so settings hold the sign and not the number.
const KEYS: [(u32, &[&str]); 26] = [
    (0x20, &["Space"]),
    (0x0D, &["Enter", "Return"]),
    (0x1B, &["Escape", "Esc"]),
    (0x09, &["Tab"]),
    (0x08, &["Backspace", "Back"]),
    (0x2E, &["Delete", "Del"]),
    (0x2D, &["Insert", "Ins"]),
    (0x24, &["Home"]),
    (0x23, &["End"]),
    (0x21, &["PageUp", "PgUp"]),
    (0x22, &["PageDown", "PgDn"]),
    (0x26, &["Up"]),
    (0x28, &["Down"]),
    (0x25, &["Left"]),
    (0x27, &["Right"]),
    (0xBA, &[";", "OEM_1"]),
    (0xBB, &["=", "OEM_PLUS"]),
    (0xBC, &[",", "OEM_COMMA"]),
    (0xBD, &["-", "OEM_MINUS"]),
    (0xBE, &[".", "OEM_PERIOD"]),
    (0xBF, &["/", "?", "OEM_2"]),
    (0xC0, &["`", "~", "OEM_3"]),
    (0xDB, &["[", "OEM_4"]),
    (0xDC, &["\\", "OEM_5"]),
    (0xDD, &["]", "OEM_6"]),
    (0xDE, &["'", "OEM_7"]),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shortcut {
    pub modifiers: u32,
    pub key: u32,
}

impl Shortcut {
    /// `None` when a part is unknown, or when the key alone would take a
    /// letter away from every other program.
    pub fn new<S: AsRef<str>>(modifiers: &[S], key: &str) -> Option<Self> {
        let modifiers = modifiers.iter().try_fold(0, |all, name| Some(all | modifier(name.as_ref())?))?;
        let key = key_code(key)?;
        (modifiers != 0 || (F1..=F12).contains(&key)).then_some(Self { modifiers, key })
    }

    /// Reads `Ctrl+Shift+Alt+/`.
    pub fn from_spec(spec: &str) -> Option<Self> {
        let parts: Vec<&str> = spec.split('+').map(str::trim).filter(|part| !part.is_empty()).collect();

        match parts.split_last() {
            Some((key, modifiers)) if !modifiers.is_empty() => Self::new(modifiers, key),
            _ => None,
        }
    }
}

impl fmt::Display for Shortcut {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (flag, name) in [(CONTROL, "Ctrl+"), (SHIFT, "Shift+"), (ALT, "Alt+"), (WINDOWS, "Win+")] {
            if self.modifiers & flag != 0 {
                f.write_str(name)?;
            }
        }

        match self.key {
            key @ (0x30..=0x39 | 0x41..=0x5A) => write!(f, "{}", key as u8 as char),
            key @ F1..=F12 => write!(f, "F{}", key - F1 + 1),
            key => match KEYS.iter().find(|(code, _)| *code == key) {
                Some((_, names)) => f.write_str(names[0]),
                None => write!(f, "0x{key:02X}"),
            },
        }
    }
}

fn modifier(name: &str) -> Option<u32> {
    let is = |names: &[&str]| names.iter().any(|known| text::eq_ignore_case(known, name));

    match () {
        _ if is(&["Ctrl", "Control"]) => Some(CONTROL),
        _ if is(&["Alt"]) => Some(ALT),
        _ if is(&["Shift"]) => Some(SHIFT),
        _ if is(&["Win", "Windows"]) => Some(WINDOWS),
        _ => None,
    }
}

fn key_code(name: &str) -> Option<u32> {
    if let &[key] = name.as_bytes()
        && key.is_ascii_alphanumeric()
    {
        return Some(key.to_ascii_uppercase().into());
    }

    (F1..=F12).find(|key| text::eq_ignore_case(&format!("F{}", key - F1 + 1), name)).or_else(|| {
        let known = |names: &[&str]| names.iter().any(|known| text::eq_ignore_case(known, name));
        KEYS.iter().find(|(_, names)| known(names)).map(|&(code, _)| code)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nonsense_is_no_shortcut() {
        for (modifiers, key) in [
            (&["Ctrl", ""][..], "a"),
            (&[], "a"),
            (&[], "/"),
            (&["Ctrl"], ""),
            (&["Alt"], "F01"),
            (&["Alt"], "é"),
        ] {
            assert_eq!(Shortcut::new(modifiers, key), None, "{modifiers:?} {key}");
        }

        assert_eq!(Shortcut::new::<&str>(&[], "f5"), Some(Shortcut { modifiers: 0, key: 0x74 }));
        assert_eq!(Shortcut { modifiers: CONTROL, key: 0xFF }.to_string(), "Ctrl+0xFF");
    }
}
