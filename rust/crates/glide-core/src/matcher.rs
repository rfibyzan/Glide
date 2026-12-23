//! Scores a term against one string. A term matches when its characters appear
//! in order, ignoring case; the score rewards runs, word starts and a match that
//! reaches the end, and charges for gaps.

use memchr::memchr2;

use crate::text;

const PER_CHARACTER: i32 = 1;
const CONSECUTIVE_BONUS: i32 = 25;
const WORD_START_BONUS: i32 = 20;
const EXACT_CASE_BONUS: i32 = 1;
const TAIL_BONUS: i32 = 10;
const GAP_PENALTY_PER_CHARACTER: i32 = 2;
const MAX_PENALIZED_GAP: usize = 6;

/// The score, or `None` when the term does not match. An empty term matches
/// everything with 0.
pub fn score(pattern: &[u16], candidate: &[u16]) -> Option<i32> {
    score_with(
        pattern,
        candidate,
        |wanted, from| find(wanted, &candidate[from..]),
        |at| starts_word(candidate, at),
    )
}

/// Same result as [`score`] when both sides are ASCII, without decoding.
pub fn score_bytes(pattern: &[u8], candidate: &[u8]) -> Option<i32> {
    score_with(
        pattern,
        candidate,
        |wanted, from| memchr2(wanted.to_ascii_lowercase(), wanted.to_ascii_uppercase(), &candidate[from..]),
        |at| starts_word_bytes(candidate, at),
    )
}

/// Where each character of the term matched, in UTF-16 units, for highlighting.
/// Empty when it does not match.
pub fn positions(pattern: &[u16], candidate: &[u16]) -> Vec<u32> {
    let mut positions = Vec::with_capacity(pattern.len());
    let mut from = 0;

    for &wanted in pattern {
        let Some(at) = find(wanted, &candidate[from..]) else {
            return Vec::new();
        };

        positions.push((from + at) as u32);
        from += at + 1;
    }

    positions
}

#[inline(always)]
fn score_with<T: Copy + PartialEq>(
    pattern: &[T],
    candidate: &[T],
    find_from: impl Fn(T, usize) -> Option<usize>,
    is_word_start: impl Fn(usize) -> bool,
) -> Option<i32> {
    if pattern.is_empty() {
        return Some(0);
    }

    if pattern.len() > candidate.len() {
        return None;
    }

    let mut score = 0;
    let mut from = 0;

    for &wanted in pattern {
        let gap = find_from(wanted, from)?;
        let found = from + gap;

        score += PER_CHARACTER - gap.min(MAX_PENALIZED_GAP) as i32 * GAP_PENALTY_PER_CHARACTER;

        if from > 0 && gap == 0 {
            score += CONSECUTIVE_BONUS;
        } else if is_word_start(found) {
            score += WORD_START_BONUS;
        }

        if candidate[found] == wanted {
            score += EXACT_CASE_BONUS;
        }

        from = found + 1;
    }

    if from == candidate.len() {
        score += TAIL_BONUS;
    }

    Some(score)
}

fn find(wanted: u16, candidate: &[u16]) -> Option<usize> {
    let wanted = text::to_lower(wanted);
    candidate.iter().position(|&unit| text::to_lower(unit) == wanted)
}

fn starts_word(candidate: &[u16], at: usize) -> bool {
    let Some(before) = at.checked_sub(1).map(|i| candidate[i]) else {
        return true;
    };

    !text::is_letter_or_digit(before) || (text::is_upper(candidate[at]) && text::is_lower(before))
}

fn starts_word_bytes(candidate: &[u8], at: usize) -> bool {
    let Some(before) = at.checked_sub(1).map(|i| candidate[i]) else {
        return true;
    };

    !before.is_ascii_alphanumeric() || (candidate[at].is_ascii_uppercase() && before.is_ascii_lowercase())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ascii(pattern: &str, candidate: &str) -> Option<i32> {
        score_bytes(pattern.as_bytes(), candidate.as_bytes())
    }

    #[test]
    fn rewards_the_shapes_people_expect_first() {
        assert!(ascii("abc", "abcX") > ascii("abc", "aXbXc"));
        assert!(ascii("fp", "file-picker") > ascii("fp", "flip"));
        assert!(ascii("mw", "MainWindow.xaml") > ascii("mw", "amxw"));
        assert!(ascii("note", "notes.txt") > ascii("note", "mynotes.txt"));
    }

    #[test]
    fn needs_every_character_in_order() {
        assert_eq!(ascii("xyz", "report.docx"), None);
        assert_eq!(ascii("longer", "abc"), None);
        assert_eq!(ascii("a", ""), None);
        assert_eq!(ascii("", ""), Some(0));
    }
}
