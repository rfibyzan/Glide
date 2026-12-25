//! Steps through a line of text, the way UI Automation wants them for a screen
//! reader. Never inside a surrogate pair.

use std::ops::Range;

use crate::editor::{Class, class, splits_pair};

/// What a line of text is read by.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unit {
    Character,
    /// A run of letters or of signs, with the spaces after it.
    Word,
    All,
}

/// The unit at a position. At the end of the text there is no character or
/// word.
pub fn around(text: &[u16], at: usize, unit: Unit) -> Range<usize> {
    if at >= text.len() {
        return if unit == Unit::All { 0 } else { text.len() }..text.len();
    }

    let start = (0..=at).rev().find(|&at| is_edge(text, at, unit)).unwrap_or_default();
    start..next(text, start, unit)
}

/// Goes some units on, or back when there are less than none. Returns where
/// that is and how many it were.
pub fn step(text: &[u16], from: usize, unit: Unit, count: i32) -> (usize, i32) {
    let (mut at, mut made) = (from, 0);

    while made < count && at < text.len() {
        at = next(text, at, unit);
        made += 1;
    }

    while made > count && at > 0 {
        at = previous(text, at, unit);
        made -= 1;
    }

    (at, made)
}

/// Moves a range. One with text in it becomes the unit it gets to, and stops at
/// the last one. An empty one stays empty.
pub fn moved(text: &[u16], range: Range<usize>, unit: Unit, count: i32) -> (Range<usize>, i32) {
    if count == 0 {
        return (range, 0);
    }

    if range.is_empty() {
        let (at, made) = step(text, range.start, unit, count);
        return (at..at, made);
    }

    let (mut at, mut made) = step(text, around(text, range.start, unit).start, unit, count);

    if at == text.len() {
        at = previous(text, at, unit);
        made -= 1;
    }

    (at..next(text, at, unit), made)
}

fn next(text: &[u16], from: usize, unit: Unit) -> usize {
    (from + 1..text.len()).find(|&at| is_edge(text, at, unit)).unwrap_or(text.len())
}

fn previous(text: &[u16], from: usize, unit: Unit) -> usize {
    (0..from).rev().find(|&at| is_edge(text, at, unit)).unwrap_or_default()
}

/// Whether a unit starts here, or the text ends.
fn is_edge(text: &[u16], at: usize, unit: Unit) -> bool {
    if at == 0 || at >= text.len() {
        return true;
    }

    match unit {
        Unit::Character => !splits_pair(text, at),
        Unit::Word => {
            let kind = class(text[at]);
            kind != Class::Space && kind != class(text[at - 1])
        }
        Unit::All => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn units(text: &str) -> Vec<u16> {
        text.encode_utf16().collect()
    }

    #[test]
    fn a_word_is_its_letters_and_the_spaces_after_them() {
        let text = units("ab  c-d");
        let word = |at| around(&text, at, Unit::Word);
        assert_eq!([word(0), word(3), word(4), word(5), word(7)], [0..4, 0..4, 4..5, 5..6, 7..7]);
        assert_eq!(around(&units("  ab"), 1, Unit::Word), 0..2);
        assert_eq!(around(&[], 0, Unit::Word), 0..0);
    }

    #[test]
    fn a_character_is_a_whole_pair_and_nothing_at_the_end() {
        let text = units("a😀b");
        assert_eq!([1, 2, 4].map(|at| around(&text, at, Unit::Character)), [1..3, 1..3, 4..4]);
        assert_eq!(around(&text, 4, Unit::All), 0..4);
    }

    #[test]
    fn steps_stop_at_the_ends_and_are_counted() {
        let text = units("a😀b");
        let step = |from, count| step(&text, from, Unit::Character, count);
        assert_eq!([step(0, 1), step(0, 2), step(0, 9)], [(1, 1), (3, 2), (4, 3)]);
        assert_eq!([step(4, -2), step(4, -9), step(1, 0)], [(1, -2), (0, -3), (1, 0)]);
    }

    #[test]
    fn a_range_ends_on_the_last_unit_and_an_empty_one_behind_it() {
        let text = units("one two three");
        let moved = |range, count| moved(&text, range, Unit::Word, count);
        assert_eq!(moved(0..4, 1), (4..8, 1));
        assert_eq!(moved(0..4, 5), (8..13, 2));
        assert_eq!(moved(8..13, 1), (8..13, 0));
        assert_eq!(moved(9..12, -5), (0..4, -2));
        assert_eq!(moved(0..0, 5), (13..13, 3));
        assert_eq!(moved(2..3, 0), (2..3, 0));
        assert_eq!(super::moved(&[], 0..0, Unit::Character, 1), (0..0, 0));
    }
}
