//! The text, caret and selection of a one-line text box, with the rules of a
//! Windows edit box. Positions count UTF-16 units, as Windows does, and are
//! never inside a surrogate pair.

use std::ops::Range;

use crate::text;

pub struct LineEditor {
    text: Vec<u16>,
    limit: usize,
    caret: usize,
    /// The end of the selection that stays; the caret when nothing is selected.
    anchor: usize,
}

#[derive(PartialEq)]
pub(crate) enum Class {
    Space,
    Word,
    Punctuation,
}

impl LineEditor {
    /// An empty box that takes at most `limit` units.
    pub fn new(limit: usize) -> Self {
        Self { text: Vec::new(), limit, caret: 0, anchor: 0 }
    }

    pub fn text(&self) -> String {
        String::from_utf16_lossy(&self.text)
    }

    pub fn units(&self) -> &[u16] {
        &self.text
    }

    pub fn caret(&self) -> usize {
        self.caret
    }

    pub fn anchor(&self) -> usize {
        self.anchor
    }

    pub fn selection(&self) -> Range<usize> {
        self.caret.min(self.anchor)..self.caret.max(self.anchor)
    }

    pub fn selected(&self) -> String {
        String::from_utf16_lossy(&self.text[self.selection()])
    }

    /// Replaces everything and puts the caret at the end.
    pub fn set(&mut self, text: &[u16]) {
        self.text = fitting(text, self.limit).to_vec();
        self.move_to(self.text.len(), false);
    }

    pub fn select_all(&mut self) {
        self.anchor = 0;
        self.caret = self.text.len();
    }

    /// Puts the caret at `position`, or at the end when that is past it. With
    /// `extend` the selection grows to it.
    pub fn move_to(&mut self, position: usize, extend: bool) {
        self.caret = self.whole(position.min(self.text.len()));

        if !extend {
            self.anchor = self.caret;
        }
    }

    pub fn move_left(&mut self, by_word: bool, extend: bool) {
        let target = match self.selection() {
            selection if !extend && !by_word && !selection.is_empty() => selection.start,
            _ => self.before(by_word),
        };
        self.move_to(target, extend);
    }

    pub fn move_right(&mut self, by_word: bool, extend: bool) {
        let target = match self.selection() {
            selection if !extend && !by_word && !selection.is_empty() => selection.end,
            _ => self.after(by_word),
        };
        self.move_to(target, extend);
    }

    /// Selects the run of letters, spaces or signs at `position`. Past the end
    /// that is the last one.
    pub fn select_word_at(&mut self, position: usize) {
        let Some(last) = self.text.len().checked_sub(1) else {
            return;
        };

        let at = position.min(last);
        let kind = class(self.text[at]);
        self.anchor = self.whole(self.run_start(at, &kind));
        self.caret = self.whole(self.run_end(at, &kind));
    }

    /// Types over the selection, as much as fits. False when nothing changed.
    pub fn insert(&mut self, typed: &[u16]) -> bool {
        let selection = self.selection();
        let room = (self.limit + selection.len()).saturating_sub(self.text.len());
        let typed = fitting(typed, room);

        if typed.is_empty() && selection.is_empty() {
            return false;
        }

        let end = selection.start + typed.len();
        self.text.splice(selection, typed.iter().copied());
        self.caret = end;
        self.anchor = end;
        true
    }

    /// Backspace: the selection, or else what is before the caret.
    pub fn delete_backward(&mut self, by_word: bool) -> bool {
        if self.selection().is_empty() {
            self.anchor = self.before(by_word);
        }

        self.delete_selection()
    }

    /// Delete: the selection, or else what is after the caret.
    pub fn delete_forward(&mut self, by_word: bool) -> bool {
        if self.selection().is_empty() {
            self.anchor = self.after(by_word);
        }

        self.delete_selection()
    }

    pub fn delete_selection(&mut self) -> bool {
        !self.selection().is_empty() && self.insert(&[])
    }

    /// One character or word to the left of the caret.
    fn before(&self, by_word: bool) -> usize {
        if !by_word {
            return self.whole(self.caret.saturating_sub(1));
        }

        let start = self.run_start(self.caret, &Class::Space);

        match start.checked_sub(1) {
            Some(last) => self.whole(self.run_start(start, &class(self.text[last]))),
            None => 0,
        }
    }

    /// One character to the right of the caret, or past the word there and the
    /// spaces that follow it.
    fn after(&self, by_word: bool) -> usize {
        let Some(&next) = self.text.get(self.caret) else {
            return self.caret;
        };

        if !by_word {
            let is_pair = splits_pair(&self.text, self.caret + 1);
            return self.caret + if is_pair { 2 } else { 1 };
        }

        let end = match class(next) {
            Class::Space => self.caret,
            kind => self.run_end(self.caret, &kind),
        };
        self.whole(self.run_end(end, &Class::Space))
    }

    /// Where the run of `kind` that ends at `from` starts.
    fn run_start(&self, from: usize, kind: &Class) -> usize {
        self.text[..from].iter().rposition(|&unit| class(unit) != *kind).map_or(0, |at| at + 1)
    }

    /// Where the run of `kind` that starts at `from` ends.
    fn run_end(&self, from: usize, kind: &Class) -> usize {
        self.text[from..]
            .iter()
            .position(|&unit| class(unit) != *kind)
            .map_or(self.text.len(), |at| from + at)
    }

    /// `position`, or the start of the surrogate pair it is in.
    fn whole(&self, position: usize) -> usize {
        if splits_pair(&self.text, position) { position - 1 } else { position }
    }
}

pub(crate) fn splits_pair(text: &[u16], position: usize) -> bool {
    position > 0
        && text.get(position).is_some_and(|&unit| is_low_surrogate(unit))
        && is_high_surrogate(text[position - 1])
}

/// As much of the text as `limit` allows, without half a pair at its end.
fn fitting(text: &[u16], limit: usize) -> &[u16] {
    match text.get(..limit) {
        Some([start @ .., last]) if text.len() > limit && is_high_surrogate(*last) => start,
        Some(start) => start,
        None => text,
    }
}

fn is_high_surrogate(unit: u16) -> bool {
    (0xD800..0xDC00).contains(&unit)
}

fn is_low_surrogate(unit: u16) -> bool {
    (0xDC00..0xE000).contains(&unit)
}

pub(crate) fn class(unit: u16) -> Class {
    let is_surrogate = (0xD800..0xE000).contains(&unit);

    if text::is_space(unit) {
        Class::Space
    } else if is_surrogate || unit == u16::from(b'_') || text::is_letter_or_digit(unit) {
        Class::Word
    } else {
        Class::Punctuation
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn half_a_pair_is_never_split_or_kept_out_of_place() {
        let mut editor = LineEditor::new(4);
        let party: Vec<u16> = "ab😀😀".encode_utf16().collect();

        editor.set(&party);
        assert_eq!(editor.text(), "ab😀");
        editor.set(&party[..3]);
        assert_eq!(editor.units(), &party[..3]);
        assert!(editor.insert(&party[3..4]));
        assert_eq!((editor.text().as_str(), editor.caret()), ("ab😀", 4));

        editor.move_to(3, false);
        assert_eq!(editor.caret(), 2);
        assert!(editor.delete_forward(false));
        assert!(!editor.delete_forward(true) && editor.text() == "ab");
    }
}
