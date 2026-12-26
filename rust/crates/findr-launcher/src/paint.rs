//! Draws the window: the search line, the rows, and the strip with the keys.

use std::cell::RefCell;

use findr_core::motion::Swap;
use findr_core::palette::mix;
use findr_core::placement::Rect;
use findr_core::{commands, list};
use windows::Win32::Graphics::Gdi::{BeginPaint, EndPaint, HDC, PAINTSTRUCT};
use windows::Win32::UI::WindowsAndMessaging::HICON;

use crate::gdi::{Canvas, Fit, Font, from_win, units};
use crate::glass::Placed;
use crate::launcher::Launcher;
use crate::rows::{Kind, Row};
use crate::theme::{Fonts, Theme, glyph};

pub(crate) const HINT: &str = "Search files and apps";
/// What the strip says: a key, and what it does.
pub(crate) const KEYS: [(&str, &str); 4] =
    [("Enter", "Open"), ("Ctrl+Enter", "Open folder"), ("Tab", "Browse"), ("F2", "Actions")];

/// Rows with a digit that opens them.
pub(crate) const NUMBERED: usize = 9;

/// The key for a row.
#[derive(Clone, Copy, PartialEq)]
enum Key {
    None,
    /// Enter opens this row.
    Enter,
    /// Ctrl with this digit does.
    Digit(usize),
}

/// What stands at the right end of a row: its key, or for a moment that it was
/// copied.
#[derive(Clone, Copy)]
struct Hint {
    key: Key,
    copied: Option<Swap>,
}

impl Hint {
    fn is_there(self) -> bool {
        self.key != Key::None || self.copied.is_some()
    }

    fn key(self) -> String {
        match self.key {
            Key::None => String::new(),
            Key::Enter => "Enter".into(),
            Key::Digit(digit) => format!("Ctrl+{digit}"),
        }
    }
}

/// What is bold in a name.
#[derive(Clone, Copy)]
enum Bold<'a> {
    All,
    /// The letters the query found, by their place.
    Letters(&'a [u32]),
}

impl Bold<'_> {
    /// Cuts a name into pieces that are bold and pieces that are not.
    fn runs(self, length: usize) -> Vec<(std::ops::Range<usize>, bool)> {
        match self {
            Self::All => vec![(0..length, true)],
            Self::Letters(places) => runs(length, places),
        }
    }
}

/// One painting: the launcher with its colors and fonts, and what to draw on.
struct Painter<'a> {
    it: &'a Launcher,
    theme: &'a Theme,
    fonts: &'a Fonts,
    canvas: Canvas,
    width: i32,
    height: i32,
    /// What of the window is painted.
    part: Rect,
    /// Which row says that it was copied, and how.
    copied: Option<(usize, Swap)>,
    /// Where the icons go that glass draws itself.
    placed: Option<&'a RefCell<Vec<Placed>>>,
}

impl Launcher {
    pub(crate) fn paint(&self) {
        // The shell may take its time over an icon and let other messages in.
        // From here on, nothing does.
        let icons = self.icons_on_screen();
        let mut paint = PAINTSTRUCT::default();

        // SAFETY: the window belongs to this thread, and each begin has its
        // end.
        let target = unsafe { BeginPaint(self.window, &mut paint) };
        self.draw_part(target, from_win(paint.rcPaint), &icons);
        let _ = unsafe { EndPaint(self.window, &paint) };
    }

    /// The icons of the files on screen, from the first to the last.
    fn icons_on_screen(&self) -> Vec<HICON> {
        if self.sum.borrow().is_some() || (self.is_docked.get() && self.is_passive.get()) {
            return Vec::new();
        }

        let rows = self.rows();
        let on_screen = self.scroll.get()..rows.len().min(self.scroll.get() + self.visible_rows());
        let files = rows[on_screen].iter().filter(|row| row.is_file());
        let files = files.map(|row| (&*row.path, row.is_directory || row.path.ends_with('\\')));
        self.icons.of(files, !self.is_compact())
    }

    /// Draws what is in `part` anew, and copies the window to `target`.
    fn draw_part(&self, target: HDC, part: Rect, icons: &[HICON]) {
        let (theme, fonts, copied) = (self.theme(), self.fonts(), self.copied());
        let (width, height) = self.size();
        let mut picture = self.picture.borrow_mut();
        let mut draw = |placed: Option<&RefCell<Vec<Placed>>>| {
            picture.draw(target, (width, height), part, |canvas, part| {
                let (it, theme, fonts) = (self, &*theme, &*fonts);
                Painter { it, theme, fonts, canvas, width, height, part, copied, placed }.draw(icons);
            })
        };

        if let Some(glass) = &mut *self.glass.borrow_mut() {
            let placed = RefCell::default();
            let part = draw(Some(&placed));
            glass.show(target, &picture, part, &placed.into_inner());
        } else {
            draw(None);
            picture.copy(target, (0, 0), Rect::at(0, 0, width, height));
        }
    }
}

impl Painter<'_> {
    fn draw(&self, icons: &[HICON]) {
        let (it, theme) = (self.it, self.theme);
        let (header, footer) = (it.header_top(self.height), it.footer_height());
        self.canvas.fill(Rect::at(0, 0, self.width, self.height), &theme.background);

        if self.part.overlaps(Rect::at(0, header, self.width, it.header_height())) {
            self.header(header);
        }

        if it.content_rows() > 0 {
            let line = it.scale(1);
            let top = if it.is_input_at_bottom() { header - line } else { it.header_height() };
            let pad = it.side_padding();
            self.canvas.fill(Rect::at(pad, top, self.width - 2 * pad, line), &theme.border);
            self.list(icons);
        }

        if footer > 0 {
            let area = Rect::at(0, self.height - footer, self.width, footer);

            if self.part.overlaps(area) {
                self.strip(area);
            }
        }
    }

    /// The keys and what they do, as many as there is room for.
    fn strip(&self, area: Rect) {
        let (it, canvas, theme) = (self.it, self.canvas, self.theme);
        canvas.fill(area, &theme.foot);
        canvas.fill(Rect { bottom: area.top + it.scale(1), ..area }, &theme.border);
        canvas.font(&self.fonts.small);
        let mut left = it.side_padding() + it.scale(4);

        for (key, what) in KEYS {
            let (width, height) = (canvas.width(&units(key)) + it.scale(12), it.scale(20));
            let cap = Rect::at(left, area.top + (area.height() - height) / 2, width, height);
            let left_of_word = cap.right + it.scale(6);
            let word = Rect { left: left_of_word, right: left_of_word + canvas.width(&units(what)), ..area };

            if word.right > area.right - it.side_padding() {
                break;
            }

            self.key_cap(cap);
            canvas.text(key, cap, Fit::Center, theme.palette.dim);
            canvas.text(what, word, Fit::Left, theme.palette.dim);
            left = word.right + it.scale(18);
        }
    }

    /// A key as it looks on a keyboard, without what is written on it.
    fn key_cap(&self, area: Rect) {
        let it = self.it;
        self.canvas.rounded(area, it.scale(5), &self.theme.line);
        self.canvas.rounded(area.inset(it.scale(1)), it.scale(4), &self.theme.key);
    }

    fn header(&self, top: i32) {
        let (it, canvas, theme, colors) = (self.it, self.canvas, self.theme, &self.theme.palette);
        let editor = it.editor.borrow();
        let is_empty = editor.units().is_empty();
        let (pad, height, bottom) = (it.side_padding(), it.header_height(), top + it.header_height());

        let lens = it.sized(16, 22);
        let font = if it.is_compact() { &self.fonts.glyph } else { &self.fonts.glyph_large };
        let color = if is_empty { colors.placeholder } else { colors.ink };
        canvas.sign(font, glyph::SEARCH, Rect::at(pad, top, lens, height), color);

        // The bars have no gear.
        let mut right = self.width - pad;

        if !it.is_compact() {
            let gear = it.scale(22);
            right -= gear;
            let color = if it.pointer.is_on_gear.get() { colors.ink } else { colors.dim };
            canvas.sign(&self.fonts.glyph, glyph::SETTINGS, Rect::at(right, top, gear, height), color);
        }

        let left = pad + lens + it.sized(8, 12);
        right -= it.scale(10);

        // The filter in use: "Documents", "Google".
        if let Some(filter) = &*it.filter.borrow()
            && !is_empty
        {
            canvas.font(&self.fonts.small);
            let pill = it.scale(24);
            let width = canvas.width(&units(filter)) + it.scale(20);
            let area = Rect::at(right - width, top + (height - pill) / 2, width, pill);
            canvas.rounded(area, it.scale(12), &theme.lit);
            let text = Rect { left: area.left + it.scale(10), right: area.right - it.scale(8), ..area };
            canvas.text(filter, text, Fit::Left, colors.ink);
            right = area.left - it.scale(10);
        }

        it.place.text_left.set(left);
        it.place.text_right.set(right);
        canvas.font(it.query_font(self.fonts));

        let line = Rect { left, top, right, bottom };
        let inset = (height - it.sized(16, 20)) / 2;
        let bar = |from, to| Rect { left: from, top: top + inset, right: to, bottom: bottom - inset };
        let caret = it.scale(2);

        if is_empty {
            it.place.text_scroll.set(0);
            canvas.text(HINT, line, Fit::Left, colors.dim);

            if !it.is_passive.get() {
                canvas.fill(bar(left, left + caret), &theme.ink);
            }

            return;
        }

        // Text that does not fit slides sideways to keep the caret in view.
        let widths = canvas.widths(editor.units());
        let (full, caret_at) = (widths[widths.len() - 1], widths[editor.caret()]);
        let room = it.scale(8).max(right - left - it.scale(4));
        let scroll = scrolled(it.place.text_scroll.get(), caret_at, full, room);
        it.place.text_scroll.set(scroll);
        let origin = left - scroll;

        canvas.clipped(line, || {
            let selection = editor.selection();

            if !selection.is_empty() {
                let area = bar(origin + widths[selection.start], origin + widths[selection.end]);
                canvas.fill(area, &theme.lit);
            }

            let area = Rect { left: origin, right: right.max(origin + full + it.scale(4)), ..line };
            canvas.units(&mut editor.units().to_vec(), area, Fit::LeftWhole, colors.ink);
        });

        let caret_left = (origin + caret_at).min(right - caret);
        canvas.fill(bar(caret_left, caret_left + caret), &theme.ink);
    }

    fn list(&self, icons: &[HICON]) {
        let (it, canvas, colors) = (self.it, self.canvas, &self.theme.palette);
        let (pad, height) = (it.side_padding(), it.row_height());
        let mut top = it.list_top();

        let notice = it.notice();
        let is_notice = notice.is_some();

        if let Some(notice) = notice {
            // The first sentence is what is wrong, the rest what to do.
            let (title, detail) = notice.split_once(". ").unwrap_or((&notice, ""));

            if it.is_compact() {
                canvas.font(&self.fonts.small);
                canvas.text(&notice, self.line(pad, top), Fit::Left, colors.ink);
            } else {
                self.message(top, title, detail);
            }

            top += height;
        }

        if !it.searches.is_ready() {
            let title = it.searches.progress();

            if it.is_compact() {
                canvas.font(&self.fonts.small);
                canvas.text(&title, self.line(pad, top), Fit::Left, colors.dim);
            } else {
                self.message(top, &title, "Results show up here when the scan finishes.");
            }

            return;
        }

        if let Some(sum) = it.sum() {
            self.selection(top);
            self.sign(glyph::CALCULATOR, top);

            let (rest, fit) = if it.is_compact() {
                (self.name_first(&sum, Bold::All, self.words(top)), Fit::Right)
            } else {
                let about = "Calculator  ·  ";
                let hint = Hint { key: Key::None, copied: None };
                let below = self.two_lines(top, &sum, Bold::All, (about, Fit::Left), hint);
                let left = below.left + canvas.width(&units(about));
                (Some(Rect { left, ..below }), Fit::Left)
            };

            if let Some(rest) = rest {
                self.word("Enter to copy", rest, fit, colors.selection, self.copied_at(0));
            }

            return;
        }

        let rows = it.rows();

        if rows.is_empty() {
            if it.editor.borrow().units().is_empty() || it.searches.is_running.get() {
                return;
            }

            if it.is_compact() {
                canvas.font(&self.fonts.small);
                canvas.text("No matches", self.line(pad + it.scale(44), top), Fit::Left, colors.dim);
            } else {
                let advice =
                    r"Check the spelling, or type a folder path such as D:\Projects\ to look inside it.";
                self.message(top, "No matches", advice);
            }

            return;
        }

        let (scroll, visible) = (it.scroll.get(), it.visible_rows());
        let mut icons = icons.iter();

        for (at, row) in rows.iter().enumerate().skip(scroll).take(visible) {
            let icon = if row.is_file() { icons.next().copied() } else { None };
            let area = Rect::at(0, top, self.width, height);
            let top = std::mem::replace(&mut top, area.bottom);

            if !self.part.overlaps(area) {
                continue;
            }

            let is_selected = at == it.selected.get();
            let number = at - scroll + 1;
            let digit = if number <= NUMBERED { Key::Digit(number) } else { Key::None };
            let copied = self.copied_at(at);

            if is_selected {
                self.selection(top);
            }

            match row.kind {
                Kind::Web => self.sign(glyph::GLOBE, top),
                Kind::Command if row.path == commands::SETTINGS => self.sign(glyph::SETTINGS, top),
                Kind::Command => self.sign(glyph::COMMAND, top),
                _ => self.icon(icon.unwrap_or_default(), top),
            }

            if it.is_compact() {
                self.one_line(top, row, Hint { key: digit, copied }, is_selected);
            } else {
                let hint = Hint { key: if is_selected { Key::Enter } else { digit }, copied };
                let fit = if row.is_file() { Fit::LeftPath } else { Fit::Left };
                self.two_lines(top, row.name(), row.bold(), (&row.details(), fit), hint);
            }
        }

        let track = visible as i32 * height;

        if let Some((offset, thumb)) = list::thumb(track, it.scale(24), scroll, visible, rows.len()) {
            let top = it.list_top() + if is_notice { height } else { 0 } + offset;
            let width = it.scale(3);
            let area = Rect::at(self.width - it.scale(4) - width, top, width, thumb);
            canvas.rounded(area, it.scale(2), &self.theme.placeholder);
        }
    }

    /// A row from `left` to the side padding.
    fn line(&self, left: i32, top: i32) -> Rect {
        let right = self.width - self.it.side_padding();
        Rect { left, top, right, bottom: top + self.it.row_height() }
    }

    /// What happened, and below it what to do.
    fn message(&self, top: i32, title: &str, detail: &str) {
        let it = self.it;
        let line = self.line(it.side_padding() + it.scale(6), top);
        self.lines(line, title, Bold::All, (detail, Fit::Left));
    }

    /// Two lines of text in the height of a row. Returns where the second is.
    fn lines(&self, area: Rect, title: &str, bold: Bold, (detail, fit): (&str, Fit)) -> Rect {
        let (it, canvas) = (self.it, self.canvas);
        let middle = area.top + it.row_height() / 2;
        let first = Rect { top: area.top + it.scale(5), bottom: middle + it.scale(2), ..area };
        self.name(title, bold, first);
        canvas.font(&self.fonts.small);
        let second = Rect { top: middle, bottom: area.bottom - it.scale(6), ..area };
        canvas.text(detail, second, fit, self.theme.palette.dim);
        second
    }

    /// How a row says that it was copied, while it does.
    fn copied_at(&self, row: usize) -> Option<Swap> {
        self.copied.filter(|(copied, _)| *copied == row).map(|(_, swap)| swap)
    }

    /// The key for a row on the given color, or "Copied" in its place.
    fn word(&self, key: &str, area: Rect, fit: Fit, ground: u32, copied: Option<Swap>) {
        let colors = &self.theme.palette;
        let Some(Swap { is_new, shift, strength }) = copied else {
            self.canvas.text(key, area, fit, colors.dim);
            return;
        };

        let (word, color) = if is_new { ("Copied", colors.ink) } else { (key, colors.dim) };
        let down = (shift * f64::from(self.it.dpi.get()) / 96.0).round_ties_even() as i32;
        let area = Rect { top: area.top + down, bottom: area.bottom + down, ..area };
        self.canvas.text(word, area, fit, mix(color, ground, strength));
    }

    /// The background of the selected row, and the mark at its left.
    fn selection(&self, top: i32) {
        let (it, height) = (self.it, self.it.row_height());
        let inset = it.sized(4, 6);
        let area = Rect {
            left: inset,
            top: top + it.scale(1),
            right: self.width - inset - it.scale(6),
            bottom: top + height - it.scale(1),
        };
        self.canvas.rounded(area, it.sized(5, 8), &self.theme.selection);

        let mark = it.sized(12, 18);
        let area = Rect {
            left: inset + it.scale(2),
            top: top + (height - mark) / 2,
            right: inset + it.scale(5),
            bottom: top + (height - mark) / 2 + mark,
        };
        self.canvas.rounded(area, it.scale(2), &self.theme.ink);
    }

    /// Where the icon of a row goes, or the tile with its sign.
    fn tile(&self, top: i32) -> Rect {
        let it = self.it;
        let size = it.sized(16, 32);
        Rect::at(it.side_padding() + it.sized(4, 2), top + (it.row_height() - size) / 2, size, size)
    }

    fn icon(&self, icon: HICON, top: i32) {
        let place = self.tile(top);

        if icon.is_invalid() {
            return;
        }

        match self.placed {
            Some(placed) => placed.borrow_mut().push(Placed(icon, place)),
            None => self.canvas.icon(icon, place.left, place.top, place.width()),
        }
    }

    /// The sign of a row that is no file: bare in the bars, where it is small.
    fn sign(&self, sign: &str, top: i32) {
        let (canvas, tile, colors) = (self.canvas, self.tile(top), &self.theme.palette);

        if self.it.is_compact() {
            canvas.sign(&self.fonts.glyph_small, sign, tile, colors.ink);
        } else {
            canvas.rounded(tile, self.it.scale(8), &self.theme.ink);
            canvas.sign(&self.fonts.glyph, sign, tile, colors.on_ink);
        }
    }

    /// Where the words of a row of a bar go.
    fn words(&self, top: i32) -> Rect {
        let area = self.line(self.tile(top).right + self.it.scale(8), top);
        Rect { right: area.right - self.it.scale(6), ..area }
    }

    /// The name in a row of a bar, which may take two thirds of the area.
    /// Returns where the rest goes, if there is room for it.
    fn name_first(&self, name: &str, bold: Bold, area: Rect) -> Option<Rect> {
        let it = self.it;
        let width = (self.name_width(&units(name), bold) + it.scale(2)).min(area.width() * 2 / 3);
        self.name(name, bold, Rect { right: area.left + width, ..area });
        self.canvas.font(&self.fonts.small);
        let rest = Rect { left: area.left + width + it.scale(12), ..area };
        (rest.width() > it.scale(40)).then_some(rest)
    }

    /// A row of a bar: the name, then the folder, then the keys.
    fn one_line(&self, top: i32, row: &Row, hint: Hint, is_selected: bool) {
        let (it, canvas, colors) = (self.it, self.canvas, &self.theme.palette);
        let mut area = self.words(top);

        if hint.is_there() {
            let ground = if is_selected { colors.selection } else { colors.background };
            canvas.font(&self.fonts.small);
            let keys = Rect { left: area.right - it.scale(44), ..area };
            self.word(&hint.key(), keys, Fit::Right, ground, hint.copied);
            area.right -= it.scale(50);
        }

        if let Some(place) = self.name_first(row.name(), row.bold(), area) {
            canvas.text(row.place(), place, Fit::RightPath, colors.dim);
        }
    }

    /// A row of the launcher: the name above, the place below, the keys at the
    /// right. Returns where the place is.
    fn two_lines(&self, top: i32, title: &str, bold: Bold, detail: (&str, Fit), hint: Hint) -> Rect {
        let (it, colors) = (self.it, &self.theme.palette);
        let mut area = self.line(self.tile(top).right + it.scale(12), top);
        let end = area.right - it.scale(6);
        area.right -= it.scale(if hint.is_there() { 56 } else { 4 });
        let below = self.lines(area, title, bold, detail);

        if hint.key == Key::Enter {
            let (width, height) = (it.scale(46), it.scale(22));
            let key = Rect::at(end - width, top + (it.row_height() - height) / 2, width, height);
            self.key_cap(key);
            self.word(&hint.key(), key, Fit::Center, colors.key, hint.copied);
        } else if hint.is_there() {
            let keys = Rect { left: area.right, right: end, ..area };
            self.word(&hint.key(), keys, Fit::Right, colors.background, hint.copied);
        }

        below
    }

    /// A name with the letters the query found in bold. One that does not fit
    /// that way is drawn plain: "…" cannot be put after several pieces.
    fn name(&self, name: &str, bold: Bold, area: Rect) {
        let mut name = units(name);
        let is_plain = matches!(bold, Bold::Letters(_)) && self.name_width(&name, bold) > area.width();
        let mut left = area.left;

        for (run, is_bold) in (if is_plain { Bold::Letters(&[]) } else { bold }).runs(name.len()) {
            self.canvas.font(self.name_font(is_bold));
            let run = &mut name[run];
            self.canvas.units(run, Rect { left, ..area }, Fit::Left, self.theme.palette.ink);
            left += self.canvas.width(run);
        }
    }

    /// Bold letters are wider than others.
    fn name_width(&self, name: &[u16], bold: Bold) -> i32 {
        let width = |(run, is_bold): (std::ops::Range<usize>, bool)| {
            self.canvas.font(self.name_font(is_bold));
            self.canvas.width(&name[run])
        };
        bold.runs(name.len()).into_iter().map(width).sum()
    }

    fn name_font(&self, is_bold: bool) -> &Font {
        match (self.it.is_compact(), is_bold) {
            (true, false) => &self.fonts.row,
            (true, true) => &self.fonts.row_bold,
            (false, false) => &self.fonts.name,
            (false, true) => &self.fonts.name_bold,
        }
    }
}

impl Row {
    /// The letters the query found. A title is not what it looked at.
    fn bold(&self) -> Bold<'_> {
        Bold::Letters(if self.title.is_some() { &[] } else { &self.positions })
    }
}

/// How far text of the width `full` is to be slid to the left for the caret to
/// be in `room`, moving it as little as possible.
fn scrolled(before: i32, caret: i32, full: i32, room: i32) -> i32 {
    before.max(caret - room).min(caret).clamp(0, (full - room).max(0))
}

/// Cuts a text into pieces that were found and pieces that were not.
fn runs(length: usize, lit: &[u32]) -> Vec<(std::ops::Range<usize>, bool)> {
    let mut runs: Vec<(std::ops::Range<usize>, bool)> = Vec::new();

    for at in 0..length {
        let is_lit = lit.contains(&(at as u32));

        match runs.last_mut() {
            Some((run, was_lit)) if *was_lit == is_lit => run.end = at + 1,
            _ => runs.push((at..at + 1, is_lit)),
        }
    }

    runs
}

#[cfg(test)]
mod tests {
    use std::rc::Rc;

    use findr_core::settings::Settings;

    use findr_core::settings::Theme as Choice;

    use super::*;
    use crate::copied::tests::wait;
    use crate::gdi::tests::{IS_GREY, clear_pixels, is_grey, pixels, texts};
    use crate::glass::Glass;
    use crate::launcher::tests::{asked, launcher, window};
    use crate::layout::Mode;
    use crate::theme::MAY_MOVE;

    const SCREEN: Rect = Rect { left: 0, top: 0, right: 1920, bottom: 1032 };

    fn row(kind: Kind, path: &str, title: Option<&str>) -> Row {
        Row {
            kind,
            path: path.to_owned(),
            is_directory: false,
            title: title.map(str::to_owned),
            positions: vec![0, 1],
        }
    }

    /// A launcher or the bar of an Explorer window, on a screen.
    fn placed(settings: Settings, is_bar: bool, dpi: i32) -> Launcher {
        let it = launcher(settings);

        if is_bar {
            it.place.mode.set(Mode::Explorer);
            it.place.owner.set(window(Rect::at(100, 100, 1500, 800)));
        }

        it.place_on(SCREEN, dpi);
        assert_eq!(it.is_compact(), is_bar);
        it
    }

    /// The window after these parts of it were painted anew.
    fn picture(it: &Launcher, parts: &[Rect]) -> Vec<u32> {
        let (width, height) = it.size();
        let icons = it.icons_on_screen();
        // The last one draws nothing, and copies the window if nothing else did.
        let parts = parts.iter().copied().chain([Rect::default()]);
        pixels(width, height, |dc| parts.for_each(|part| it.draw_part(dc, part, &icons)))
    }

    /// The window as one that was never painted before.
    fn picture_of_all(it: &Launcher) -> Vec<u32> {
        let (width, height) = it.size();
        let kept = it.picture.take();
        let all = picture(it, &[Rect::at(0, 0, width, height)]);
        it.picture.replace(kept);
        all
    }

    /// It looks as if all of the window were painted after every step.
    #[test]
    fn only_what_changes_is_painted_again() {
        MAY_MOVE.set(Some(false));
        let at_row = |it: &Launcher, row: i32| (it.scale(100), it.list_top() + row * it.row_height() + 5);
        type Step<'a> = (&'a str, &'a dyn Fn(&Launcher), bool);
        let steps: [Step; 14] = [
            ("down", &|it| it.select_by(1), true),
            ("down again", &|it| it.select_by(1), true),
            ("copied", &|it| it.say_copied(), true),
            ("up", &|it| it.select_by(-1), true),
            ("another one copied", &|it| it.say_copied(), true),
            ("the pointer on a row", &|it| it.on_mouse_move(0, at_row(it, 3)), true),
            ("a click", &|it| assert!(it.select_at(at_row(it, 1))), true),
            ("said for long enough", &|it| wait(it, 5000), true),
            ("the pointer on the gear", &|it| it.on_mouse_move(0, (it.size().0 - it.scale(20), 5)), false),
            ("and gone", &|it| it.on_mouse_leave(), false),
            ("the wheel", &|it| it.scroll_by(2), false),
            ("one past the end", &|it| it.select_by(20), false),
            ("up from there", &|it| it.select_by(-1), true),
            ("to the start", &|it| it.select_by(-20), false),
        ];

        for (is_bar, dpi, notice) in [
            (false, 96, false),
            (false, 144, true),
            (true, 96, true),
            (true, 144, false),
            (false, 120, false),
        ] {
            let it = placed(Settings::default(), is_bar, dpi);

            if notice {
                it.set_notice("Ctrl+Space is taken by another program. Choose another one.".to_owned());
                it.place_on(SCREEN, dpi);
            }

            let (width, height) = it.size();
            let all = Rect::at(0, 0, width, height);
            picture(&it, &[all]);

            for (what, step, is_small) in &steps {
                let parts = asked(|| step(&it));
                let what = format!("{what}, in a bar: {is_bar}, at {dpi}, with a notice: {notice}");
                let is_part =
                    parts.iter().all(|part| part.is_some_and(|part| part.height() == it.row_height()));
                assert!(is_part || !is_small, "{what}: {parts:?}");
                let parts: Vec<Rect> = parts.into_iter().map(|part| part.unwrap_or(all)).collect();
                assert!(picture(&it, &parts) == picture_of_all(&it), "{what}: {parts:?}");
            }
        }
    }

    /// While the shell gets ready in another test, it has no icons.
    fn wait_for_icons(it: &Launcher) {
        let has_icons = || it.icons_on_screen().iter().all(|icon| !icon.is_invalid());
        assert!((0..100).any(|_| has_icons() || {
            it.icons.clear();
            std::thread::sleep(std::time::Duration::from_millis(20));
            false
        }));
    }

    /// Whatever is painted anew, a sheet of glass with its own color behind it
    /// is the solid window.
    #[test]
    fn glass_over_its_own_color_is_the_solid_window() {
        MAY_MOVE.set(Some(false));
        let steps: [&dyn Fn(&Launcher); 6] = [
            &|it| it.select_by(1),
            &|it| it.say_copied(),
            &|it| it.on_mouse_move(0, (it.size().0 - it.scale(20), 5)),
            &|it| it.select_by(3),
            &|it| it.scroll_by(2),
            &|it| it.select_by(-1),
        ];

        for (theme, is_bar, dpi) in [
            (Choice::Dark, false, 96),
            (Choice::Light, false, 144),
            (Choice::Dark, true, 144),
            (Choice::Light, true, 96),
        ] {
            let it = placed(Settings { theme, ..Settings::default() }, is_bar, dpi);
            let (width, height) = it.size();
            wait_for_icons(&it);
            it.glass.replace(Some(Glass::new(&it.theme().palette)));
            let glass = clear_pixels(width, height, |dc| {
                let all = Rect::at(0, 0, width, height);
                it.draw_part(dc, all, &it.icons_on_screen());

                for step in steps {
                    for part in asked(|| step(&it)) {
                        it.draw_part(dc, part.unwrap_or(all), &it.icons_on_screen());
                    }
                }
            });

            it.glass.take();
            let surface = it.theme().palette.background & 0xFF;
            let behind = |pixel: u32| (surface * (255 - (pixel >> 24)) + 127) / 255;
            let far = |pixel: u32, solid: u32| {
                let part = |color: u32, shift: u32| color >> shift & 0xFF;
                let far = |shift| (part(pixel, shift) + behind(pixel)).abs_diff(part(solid, shift));
                far(0).max(far(8)).max(far(16))
            };
            let solid = picture_of_all(&it);
            let farthest = glass.iter().zip(&solid).map(|(&pixel, &solid)| far(pixel, solid)).max();
            assert!(farthest <= Some(2), "{theme:?}, in a bar: {is_bar}, at {dpi}: {farthest:?}");
            let clear = glass.iter().filter(|&&pixel| pixel >> 24 < 200).count();
            assert!(clear > glass.len() / 2, "{clear} of {}", glass.len());
        }
    }

    /// Bold letters are wider, so a name may only fit without them.
    #[test]
    fn a_name_stays_in_its_place() {
        for is_bar in [false, true] {
            let it = placed(Settings::default(), is_bar, 96);
            let mut were_bold = Vec::new();

            for length in 5..150 {
                let name = "mi".repeat(length);
                let positions = (0..2 * length as u32).step_by(2).collect();
                it.rows.replace([Row { positions, ..row(Kind::Found, &format!(r"C:\{name}"), None) }].into());
                let texts = texts(|| drop(picture_of_all(&it)));
                let pieces: Vec<_> = texts.iter().filter(|text| ["m", "i"].contains(&&*text.text)).collect();
                let is_bold = !pieces.is_empty();
                assert!(is_bold || texts.iter().any(|text| text.text == name), "{length}: {texts:?}");
                assert!(!pieces.iter().any(|piece| piece.is_shortened()), "in a bar: {is_bar}, {length}");
                were_bold.push(is_bold);
            }

            assert!(were_bold[0] && !were_bold[144] && were_bold.is_sorted_by(|a, b| a >= b));
        }
    }

    #[test]
    fn only_icons_have_a_color() {
        IS_GREY.set(true);

        for (theme, is_bar) in [Choice::Dark, Choice::Light].into_iter().flat_map(|t| [(t, false), (t, true)])
        {
            let it = placed(Settings { theme, ..Settings::default() }, is_bar, 120);
            let check = |what: &str, has_color: bool| {
                it.place_on(SCREEN, 120);
                let pixels = picture_of_all(&it);
                let colored = pixels.iter().filter(|&&pixel| !is_grey(pixel)).count();
                assert_eq!(colored > 0, has_color, "{what}, {theme:?}, in a bar: {is_bar}: {colored}");
                assert!(pixels.iter().max() > Some(&0x808080) && pixels.iter().min() < Some(&0x808080));
            };

            wait_for_icons(&it);
            check("folders", true);
            it.rows.replace([].into());
            check("nothing", false);
            it.editor.borrow_mut().set(&units("doc: a question"));
            it.editor.borrow_mut().select_all();
            it.filter.replace(Some("Documents".into()));
            check("no matches", false);
            it.rows.replace(
                [
                    row(Kind::Web, "https://example.com/?q=a", Some("Search Example for “a”")),
                    row(Kind::Command, commands::SETTINGS, Some("Findr Options")),
                    row(Kind::Command, "shutdown", Some("Shut down")),
                ]
                .into(),
            );
            it.say_copied();
            it.on_mouse_move(0, (it.size().0 - it.scale(20), 5));
            check("signs", false);
            it.notice.replace(Some("Ctrl+Space is taken by another program. Choose another one.".into()));
            check("a notice", false);
            it.sum.replace(Some("84.3333333333333".into()));
            check("a sum", false);
        }
    }

    /// Every text has the height it needs, and one that is too wide says so.
    #[test]
    fn no_text_is_cut_off() {
        let rows: Rc<[Row]> = [
            row(Kind::Found, r"C:\Users\Someone\Documents\project0\readme-036300.md", None),
            row(
                Kind::Recent,
                r"D:\Work\A folder with a long name\Another one\A file with a long name.txt",
                None,
            ),
            row(
                Kind::Web,
                "https://example.com/?q=a%20long%20question",
                Some("Search Example for “a long question”"),
            ),
            row(Kind::Command, commands::SETTINGS, Some("Findr Options")),
        ]
        .into();

        for (is_bar, dpi) in
            [false, true].into_iter().flat_map(|bar| [96, 120, 144, 192, 288].map(|dpi| (bar, dpi)))
        {
            let it = placed(Settings::default(), is_bar, dpi);

            let check = |what: &str| {
                it.place_on(SCREEN, dpi);
                let texts = texts(|| drop(picture_of_all(&it)));
                assert!(texts.len() > 2, "{what}: {texts:?}");
                let wrong: Vec<_> = texts.iter().filter(|text| text.is_cut_off()).collect();
                assert!(wrong.is_empty(), "{what}, in a bar: {is_bar}, at {dpi}: {wrong:?}");
            };

            check("folders");
            it.rows.replace(rows.clone());
            it.editor.borrow_mut().set(&units("doc: a question"));
            it.filter.replace(Some("Documents".into()));
            check("rows");
            it.notice.replace(Some(
                "Ctrl+Space is taken by another program. Choose another one in Options.".into(),
            ));
            check("a notice");
            it.notice.take();
            it.rows.replace(Rc::default());
            check("no matches");
            it.sum.replace(Some("84.3333333333333".into()));
            check("a sum");
        }
    }

    #[test]
    fn the_caret_stays_in_view() {
        assert_eq!(scrolled(0, 50, 80, 100), 0);
        assert_eq!(scrolled(0, 150, 150, 100), 50);
        assert_eq!(scrolled(50, 120, 150, 100), 50);
        assert_eq!(scrolled(50, 20, 150, 100), 20);
        // After most of a long text is deleted.
        assert_eq!(scrolled(200, 90, 90, 100), 0);
    }

    #[test]
    fn found_letters_are_cut_into_runs() {
        assert_eq!(runs(5, &[1, 2, 4]), [(0..1, false), (1..3, true), (3..4, false), (4..5, true)]);
        assert_eq!(runs(2, &[]), [(0..2, false)]);
        assert_eq!(runs(0, &[3]), []);
    }
}
