//! Text the way file names are matched: UTF-16 units, and .NET's letter classes
//! and case mappings.

use std::cmp::Ordering;

use crate::text_tables::{LETTER_OR_DIGIT, LOWER_CASE, TO_LOWER, TO_UPPER, UPPER_CASE};

pub fn to_lower(unit: u16) -> u16 {
    if unit < 128 {
        return (unit as u8).to_ascii_lowercase() as u16;
    }

    mapped(&TO_LOWER, unit as u32) as u16
}

pub fn to_upper(unit: u16) -> u16 {
    if unit < 128 {
        return (unit as u8).to_ascii_uppercase() as u16;
    }

    mapped(&TO_UPPER, unit as u32) as u16
}

pub fn is_letter_or_digit(unit: u16) -> bool {
    contains(&LETTER_OR_DIGIT, unit)
}

pub fn is_upper(unit: u16) -> bool {
    contains(&UPPER_CASE, unit)
}

pub fn is_lower(unit: u16) -> bool {
    contains(&LOWER_CASE, unit)
}

pub fn is_space(unit: u16) -> bool {
    char::from_u32(unit.into()).is_some_and(char::is_whitespace)
}

/// Lower-cases a whole string, letters outside the basic plane included.
pub fn lower(text: &str) -> String {
    text.chars().map(|c| mapped_char(&TO_LOWER, c)).collect()
}

/// The form two strings share when they differ only in case.
pub fn fold(text: &str) -> String {
    if text.is_ascii() {
        return text.to_ascii_uppercase();
    }

    text.chars().map(|c| mapped_char(&TO_UPPER, c)).collect()
}

pub fn eq_ignore_case(a: &str, b: &str) -> bool {
    a.chars().map(|c| mapped_char(&TO_UPPER, c)).eq(b.chars().map(|c| mapped_char(&TO_UPPER, c)))
}

pub fn starts_with_ignore_case(text: &[u16], prefix: &[u16]) -> bool {
    text.len() >= prefix.len() && text.iter().zip(prefix).all(|(&a, &b)| a == b || to_upper(a) == to_upper(b))
}

pub fn contains_ignore_case(text: &[u16], pattern: &[u16]) -> bool {
    pattern.is_empty() || text.windows(pattern.len()).any(|window| starts_with_ignore_case(window, pattern))
}

/// Orders by UTF-16 unit, which differs from byte order for characters outside
/// the basic plane.
pub fn compare(a: &str, b: &str) -> Ordering {
    if a.is_ascii() && b.is_ascii() {
        return a.as_bytes().cmp(b.as_bytes());
    }

    a.encode_utf16().cmp(b.encode_utf16())
}

pub fn utf16_len(text: &str) -> usize {
    if text.is_ascii() { text.len() } else { text.encode_utf16().count() }
}

/// The part after the last separator.
pub fn name_of(path: &str) -> &str {
    path.rfind(['\\', '/']).map_or(path, |at| &path[at + 1..])
}

fn mapped_char(table: &[(u32, u32)], c: char) -> char {
    char::from_u32(mapped(table, c as u32)).unwrap_or(c)
}

fn mapped(table: &[(u32, u32)], code: u32) -> u32 {
    table.binary_search_by_key(&code, |&(from, _)| from).map_or(code, |at| table[at].1)
}

fn contains(ranges: &[(u16, u16)], unit: u16) -> bool {
    let after = ranges.partition_point(|&(start, _)| start <= unit);
    after > 0 && unit <= ranges[after - 1].1
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unit(c: char) -> u16 {
        c as u32 as u16
    }

    #[test]
    fn case_follows_dotnet() {
        assert_eq!(to_lower(unit('É')), unit('é'));
        assert_eq!(to_lower(unit('Z')), unit('z'));
        assert_eq!(to_upper(unit('я')), unit('Я'));
        assert_eq!(lower("ΣΊΣ É 𐐀"), "σίσ é 𐐨");
        assert_eq!(to_lower(unit('ß')), unit('ß'));
    }

    #[test]
    fn letter_classes_follow_dotnet_not_unicode_properties() {
        assert!(is_letter_or_digit(unit('é')) && is_letter_or_digit(unit('写')));
        assert!(!is_letter_or_digit(unit('½')) && !is_letter_or_digit(unit('_')));
        assert!(!is_upper(unit('Ⅷ')) && !is_lower(unit('ⅷ')));
        assert!(is_upper(unit('A')) && is_lower(unit('z')) && is_letter_or_digit(unit('0')));
        assert!(!is_letter_or_digit(0) && !is_letter_or_digit(u16::MAX));
    }

    #[test]
    fn order_and_length_count_utf16_units() {
        assert_eq!(compare("😀", "！"), Ordering::Less);
        assert_eq!(compare("a", "b"), Ordering::Less);
        assert_eq!(utf16_len("a😀é"), 4);
    }

    #[test]
    fn comparisons_ignore_case() {
        let units = |s: &str| s.encode_utf16().collect::<Vec<_>>();

        assert!(eq_ignore_case("RELATÓRIO", "relatório"));
        assert!(!eq_ignore_case("strasse", "straße"));
        assert!(starts_with_ignore_case(&units(r"D:\ÁREA\x"), &units(r"d:\área\")));
        assert!(contains_ignore_case(&units(r"D:\privÉ\x"), &units(r"\Privé\")));
        assert!(!contains_ignore_case(&units("abc"), &units("abcd")));
    }

    #[test]
    fn names_follow_the_last_separator() {
        assert_eq!(name_of(r"C:\a\b.txt"), "b.txt");
        assert_eq!(name_of("C:/a/b"), "b");
        assert_eq!(name_of("plain"), "plain");
    }
}
