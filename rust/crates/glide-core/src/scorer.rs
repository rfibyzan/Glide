//! Scoring whole paths, and the order of the result list.

use std::cmp::Ordering;

use memchr::memrchr2;

use crate::priority::{HIGH_PRIORITY_BOOST, Priorities};
use crate::{matcher, query, text};

/// Added per term found in the file name, so that any name match outranks a
/// match that needs the folder.
const NAME_TIER: i32 = 1000;
const PATH_PENALTY: i32 = 50;

/// A name match worth at least this per character is a clean one: a mostly
/// unbroken run clears it, letters scattered over a long name do not.
const STRONG_PER_CHARACTER: i32 = 10;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SearchResult {
    pub path: String,
    pub is_directory: bool,
    pub score: i32,
    /// Offsets in the file name, in UTF-16 units, of what the first term matched.
    pub positions: Vec<u32>,
}

/// A query's terms, ready to be matched against ASCII and other paths.
pub struct Terms {
    units: Vec<Vec<u16>>,
    bytes: Vec<Vec<u8>>,
    is_ascii: bool,
}

impl Terms {
    pub fn new(query: &str) -> Self {
        let terms = query::parse(query);

        Self {
            units: terms.iter().map(|term| term.encode_utf16().collect()).collect(),
            is_ascii: terms.iter().all(|term| term.is_ascii()),
            bytes: terms.into_iter().map(String::into_bytes).collect(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.units.is_empty()
    }

    /// True when [`Self::score_bytes`] can be used for ASCII paths.
    pub fn is_ascii(&self) -> bool {
        self.is_ascii
    }

    /// The path's score, or `None` when a term does not match, the path is
    /// excluded, or it cannot reach `floor`.
    pub fn score(&self, path: &str, priorities: &Priorities, floor: i32) -> Option<i32> {
        if self.is_ascii && path.is_ascii() {
            return self.score_bytes(path.as_bytes(), priorities, floor);
        }

        let units: Vec<u16> = path.encode_utf16().collect();
        self.score_units(&units, priorities, floor)
    }

    pub(crate) fn score_bytes(&self, path: &[u8], priorities: &Priorities, floor: i32) -> Option<i32> {
        let name = &path[memrchr2(b'\\', b'/', path).map_or(0, |at| at + 1)..];

        rank(
            &self.bytes,
            |term| matcher::score_bytes(term, name),
            |term| matcher::score_bytes(term, path),
            floor,
            || priorities.excludes_bytes(path),
            || priorities.adjustment_bytes(path, name),
        )
    }

    pub(crate) fn score_units(&self, path: &[u16], priorities: &Priorities, floor: i32) -> Option<i32> {
        let separator = path.iter().rposition(|&unit| unit == b'\\' as u16 || unit == b'/' as u16);
        let name = &path[separator.map_or(0, |at| at + 1)..];

        rank(
            &self.units,
            |term| matcher::score(term, name),
            |term| matcher::score(term, path),
            floor,
            || priorities.excludes(path),
            || priorities.adjustment(path, name),
        )
    }

    /// Where the first term matched in the file name; empty when it matched
    /// only the folder.
    pub fn highlight(&self, path: &str) -> Vec<u32> {
        let Some(first) = self.units.first() else {
            return Vec::new();
        };

        let name: Vec<u16> = text::name_of(path).encode_utf16().collect();
        matcher::positions(first, &name)
    }
}

#[inline(always)]
fn rank<T>(
    terms: &[Vec<T>],
    in_name: impl Fn(&[T]) -> Option<i32>,
    in_path: impl Fn(&[T]) -> Option<i32>,
    floor: i32,
    is_excluded: impl Fn() -> bool,
    adjustment: impl Fn() -> i32,
) -> Option<i32> {
    let mut total = 0;
    let mut strong = true;

    for term in terms {
        if let Some(score) = in_name(term) {
            total += NAME_TIER + score;
            strong &= score >= STRONG_PER_CHARACTER * term.len() as i32;
        } else {
            total += in_path(term)? - PATH_PENALTY;
            strong = false;
        }
    }

    // The checks below search the whole path and cost more than the matching,
    // so a row that cannot reach the list is dropped before them.
    let highest = if strong { total + HIGH_PRIORITY_BOOST } else { total };

    if highest < floor || is_excluded() {
        return None;
    }

    // A priority folder lifts a clean match, never a scattered one: the Start
    // Menu must not put "M...a...c...r...o" above "Macro".
    let adjustment = adjustment();
    Some(if adjustment > 0 && !strong { total } else { total + adjustment })
}

/// The best rows so far, best first: by score, then shorter file name, then
/// path.
pub(crate) struct TopList {
    limit: usize,
    rows: Vec<SearchResult>,
    /// Length of the last row's file name, kept to turn away ties cheaply.
    last_name_len: usize,
}

impl TopList {
    pub(crate) fn new(limit: usize) -> Self {
        Self { limit, rows: Vec::with_capacity(limit.min(64) + 1), last_name_len: 0 }
    }

    /// A row scoring below this cannot enter the list.
    pub(crate) fn floor(&self) -> i32 {
        match self.rows.last() {
            Some(last) if self.rows.len() == self.limit => last.score,
            _ => i32::MIN,
        }
    }

    /// Offers a row straight from the index. The path becomes a string only
    /// when it enters the list.
    pub(crate) fn offer_bytes(&mut self, score: i32, path: &[u8], is_ascii: bool, is_directory: bool) {
        if is_ascii && self.turns_away(score, path) {
            return;
        }

        self.offer(score, &String::from_utf8_lossy(path), is_directory);
    }

    /// Returns false when the row does not enter the list.
    pub(crate) fn offer(&mut self, score: i32, path: &str, is_directory: bool) -> bool {
        let name_len = text::utf16_len(text::name_of(path));
        let at = self.rows.partition_point(|row| order(score, name_len, path, row) != Ordering::Less);

        if at == self.limit {
            return false;
        }

        self.rows.truncate(self.limit - 1);
        self.rows
            .insert(at, SearchResult { path: path.to_owned(), is_directory, score, positions: Vec::new() });

        if let Some(last) = self.rows.last() {
            self.last_name_len = text::utf16_len(text::name_of(&last.path));
        }

        true
    }

    pub(crate) fn into_rows(self) -> Vec<SearchResult> {
        self.rows
    }

    fn turns_away(&self, score: i32, path: &[u8]) -> bool {
        let Some(last) = self.rows.last().filter(|_| self.rows.len() == self.limit) else {
            return false;
        };

        let name_len = path.len() - memrchr2(b'\\', b'/', path).map_or(0, |at| at + 1);

        match last.score.cmp(&score).then(name_len.cmp(&self.last_name_len)) {
            Ordering::Equal => last.path.is_ascii() && path >= last.path.as_bytes(),
            order => order == Ordering::Greater,
        }
    }
}

/// `Less` when the candidate belongs before `row`.
fn order(score: i32, name_len: usize, path: &str, row: &SearchResult) -> Ordering {
    row.score
        .cmp(&score)
        .then_with(|| name_len.cmp(&text::utf16_len(text::name_of(&row.path))))
        .then_with(|| text::compare(path, &row.path))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_list_keeps_the_best_rows_in_order() {
        let mut top = TopList::new(3);

        for (score, path) in [(5, r"C:\bbb"), (9, r"C:\long"), (5, r"C:\aaa"), (5, r"C:\zz"), (1, r"C:\q")] {
            top.offer_bytes(score, path.as_bytes(), true, false);
        }

        assert_eq!(top.floor(), 5);
        assert!(!top.offer(5, r"C:\aaa", false));
        let paths: Vec<_> = top.into_rows().into_iter().map(|row| row.path).collect();
        assert_eq!(paths, [r"C:\long", r"C:\zz", r"C:\aaa"]);
    }

    #[test]
    fn a_name_match_outranks_a_folder_match() {
        let priorities = Priorities::new(&Default::default());
        let terms = Terms::new("report");
        let score = |path| terms.score(path, &priorities, i32::MIN);

        assert!(score(r"D:\x\report.txt") > score(r"D:\report\x.txt"));
        assert_eq!(score(r"D:\x\notes.txt"), None);
        assert_eq!(terms.score(r"D:\x\report.txt", &priorities, 5000), None);
    }
}
