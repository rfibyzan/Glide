//! Draws the window: the search line, the rows, and the strip with the keys.

use glide_core::motion::Swap;
use glide_core::placement::Rect;
use glide_core::{accent, commands, list};
use windows::Win32::Graphics::Gdi::{BeginPaint, EndPaint, PAINTSTRUCT};
use windows::Win32::UI::WindowsAndMessaging::HICON;

use crate::gdi::{Canvas, Fit, units};
use crate::launcher::Launcher;
use crate::rows::{Kind, Row};
use crate::theme::{Fonts, Theme, glyph};

pub(crate) const HINT: &str = "Search files and apps";
pub(crate) const KEYS: &str =
    "Enter  Open        Ctrl+Enter  Open folder        Tab  Browse        F2  Actions";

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

/// One painting: the launcher with its colors and fonts, and what to draw on.
struct Painter<'a> {
    it: &'a Launcher,
    theme: &'a Theme,
    fonts: &'a Fonts,
    canvas: Canvas,
    width: i32,
    height: i32,
    /// Which row says that it was copied, and how.
    copied: Option<(usize, Swap)>,
}

impl Launcher {
    pub(crate) fn paint(&self) {
        // The shell may take its time over an icon and let other messages in.
        // From here on, nothing does.
        let rows = self.rows();
        let on_screen = self.scroll.get()..rows.len().min(self.scroll.get() + self.visible_rows());
        let files = rows[on_screen].iter().filter(|row| row.is_file());
        let icons = if self.sum.borrow().is_none() && !(self.is_docked.get() && self.is_passive.get()) {
            self.icons.of(files.map(|row| (&*row.path, row.is_directory || row.path.ends_with('\\'))))
        } else {
            Vec::new()
        };

        let (theme, fonts) = (self.theme(), self.fonts());
        let (width, height) = self.size();
        let copied = self.copied();
        let mut paint = PAINTSTRUCT::default();

        // SAFETY: the window belongs to this thread, and each begin has its
        // end.
        let target = unsafe { BeginPaint(self.window, &mut paint) };
        self.picture.borrow_mut().paint(target, width, height, |canvas| {
            Painter { it: self, theme: &theme, fonts: &fonts, canvas, width, height, copied }.draw(&icons);
        });
        let _ = unsafe { EndPaint(self.window, &paint) };
    }
}

impl Painter<'_> {
    fn draw(&self, icons: &[HICON]) {
        let (it, theme) = (self.it, self.theme);
        let (header, footer) = (it.header_top(self.height), it.footer_height());
        self.canvas.fill(Rect::at(0, 0, self.width, self.height), &theme.background);
        self.header(header);

        if it.content_rows() > 0 {
            let line = it.scale(1);
            let top = if it.is_input_at_bottom() { header - line } else { it.header_height() };
            let pad = it.side_padding();
            self.canvas.fill(Rect::at(pad, top, self.width - 2 * pad, line), &theme.border);
            self.list(icons);
        }

        if footer > 0 {
            let top = self.height - footer;
            self.canvas.fill(Rect::at(0, top, self.width, footer), &theme.surface);
            self.canvas.fill(Rect::at(0, top, self.width, it.scale(1)), &theme.border);
            self.canvas.font(&self.fonts.small);
            let area = Rect {
                left: it.side_padding() + it.scale(4),
                top,
                right: self.width - it.side_padding(),
                bottom: self.height,
            };
            self.canvas.text(KEYS, area, Fit::Left, theme.palette.dim);
        }
    }

    fn header(&self, top: i32) {
        let (it, canvas, theme, colors) = (self.it, self.canvas, self.theme, &self.theme.palette);
        let editor = it.editor.borrow();
        let is_empty = editor.units().is_empty();
        let (pad, height, bottom) = (it.side_padding(), it.header_height(), top + it.header_height());

        let lens = it.sized(16, 22);
        canvas.font(if it.is_compact() { &self.fonts.glyph } else { &self.fonts.glyph_large });
        let color = if is_empty { colors.placeholder } else { colors.accent };
        canvas.text(glyph::SEARCH, Rect::at(pad, top, lens, height), Fit::Center, color);

        // The bars have no gear.
        let mut right = self.width - pad;

        if !it.is_compact() {
            let gear = it.scale(22);
            right -= gear;
            canvas.font(&self.fonts.glyph);
            let color = if it.pointer.is_on_gear.get() { colors.accent } else { colors.placeholder };
            canvas.text(glyph::SETTINGS, Rect::at(right, top, gear, height), Fit::Center, color);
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
            canvas.rounded(area, it.scale(12), &theme.accent_soft);
            let text = Rect { left: area.left + it.scale(10), right: area.right - it.scale(8), ..area };
            canvas.text(filter, text, Fit::Left, colors.accent);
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
                canvas.fill(bar(left, left + caret), &theme.accent);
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
                canvas.fill(area, &theme.accent_soft);
            }

            let area = Rect { left: origin, right: right.max(origin + full + it.scale(4)), ..line };
            canvas.units(&mut editor.units().to_vec(), area, Fit::LeftWhole, colors.ink);
        });

        let caret_left = (origin + caret_at).min(right - caret);
        canvas.fill(bar(caret_left, caret_left + caret), &theme.accent);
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
                canvas.text(&notice, self.line(pad, top), Fit::Left, colors.accent);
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
            self.glyph(glyph::CALCULATOR, top);

            let (rest, fit) = if it.is_compact() {
                (self.name_first(&sum, &[], self.words(top), colors.accent), Fit::Right)
            } else {
                let about = "Calculator  ·  ";
                let hint = Hint { key: Key::None, copied: None };
                let below = self.two_lines(top, &sum, &[], (about, Fit::Left), colors.accent, hint);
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
            let is_selected = at == it.selected.get();
            let number = at - scroll + 1;
            let digit = if number <= NUMBERED { Key::Digit(number) } else { Key::None };
            let copied = self.copied_at(at);

            if is_selected {
                self.selection(top);
            }

            match row.kind {
                Kind::Web => self.glyph(glyph::GLOBE, top),
                Kind::Command if row.path == commands::SETTINGS => self.glyph(glyph::SETTINGS, top),
                Kind::Command => self.glyph(glyph::COMMAND, top),
                _ => self.icon(icons.next().copied().unwrap_or_default(), top),
            }

            if it.is_compact() {
                self.one_line(top, row, Hint { key: digit, copied }, is_selected);
            } else {
                let hint = Hint { key: if is_selected { Key::Enter } else { digit }, copied };
                let fit = if row.is_file() { Fit::LeftPath } else { Fit::Left };
                self.two_lines(top, row.name(), row.lit(), (&row.details(), fit), colors.ink, hint);
            }

            top += height;
        }

        let track = visible as i32 * height;

        if let Some((offset, thumb)) = list::thumb(track, it.scale(24), scroll, visible, rows.len()) {
            let top = it.list_top() + if is_notice { height } else { 0 } + offset;
            let width = it.scale(3);
            let area = Rect::at(self.width - it.scale(4) - width, top, width, thumb);
            canvas.rounded(area, it.scale(2), &self.theme.thumb);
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
        self.lines(line, title, &[], self.theme.palette.ink, (detail, Fit::Left));
    }

    /// Two lines of text in the height of a row. Returns where the second is.
    fn lines(&self, area: Rect, title: &str, lit: &[u32], color: u32, (detail, fit): (&str, Fit)) -> Rect {
        let (it, canvas) = (self.it, self.canvas);
        let middle = area.top + it.row_height() / 2;
        canvas.font(&self.fonts.name);
        let first = Rect { top: area.top + it.scale(5), bottom: middle + it.scale(2), ..area };
        self.highlighted(title, lit, first, color);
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
        self.canvas.text(word, area, fit, accent::mix(color, ground, strength));
    }

    /// The background of the selected row.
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

        if it.is_compact() {
            let pill = it.scale(12);
            let left = inset + it.scale(2);
            let area = Rect {
                left,
                top: top + (height - pill) / 2,
                right: inset + it.scale(5),
                bottom: top + (height - pill) / 2 + pill,
            };
            self.canvas.rounded(area, it.scale(2), &self.theme.accent);
        }
    }

    /// Where the icon of a row goes. In the launcher that is a tile, on which a
    /// white icon does not outshine the name.
    fn tile(&self, top: i32) -> Rect {
        let it = self.it;
        let size = it.sized(16, 32);
        Rect::at(it.side_padding() + it.sized(4, 2), top + (it.row_height() - size) / 2, size, size)
    }

    fn icon(&self, icon: HICON, top: i32) {
        let it = self.it;
        let (tile, size) = (self.tile(top), it.scale(16));

        if !it.is_compact() {
            self.canvas.rounded(tile, it.scale(8), &self.theme.raised);
        }

        if !icon.is_invalid() {
            let inset = (tile.width() - size) / 2;
            self.canvas.icon(icon, tile.left + inset, tile.top + inset, size);
        }
    }

    fn glyph(&self, sign: &str, top: i32) {
        let it = self.it;
        let tile = self.tile(top);

        if !it.is_compact() {
            self.canvas.rounded(tile, it.scale(8), &self.theme.raised);
        }

        self.canvas.font(if it.is_compact() { &self.fonts.glyph_small } else { &self.fonts.glyph });
        self.canvas.text(sign, tile, Fit::Center, self.theme.palette.accent);
    }

    /// Where the words of a row of a bar go.
    fn words(&self, top: i32) -> Rect {
        let area = self.line(self.tile(top).right + self.it.scale(8), top);
        Rect { right: area.right - self.it.scale(6), ..area }
    }

    /// The name in a row of a bar, which may take two thirds of the area.
    /// Returns where the rest goes, if there is room for it.
    fn name_first(&self, name: &str, lit: &[u32], area: Rect, color: u32) -> Option<Rect> {
        let (it, canvas) = (self.it, self.canvas);
        canvas.font(&self.fonts.row);
        let width = (canvas.width(&units(name)) + it.scale(2)).min(area.width() * 2 / 3);
        self.highlighted(name, lit, Rect { right: area.left + width, ..area }, color);
        canvas.font(&self.fonts.small);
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

        if let Some(place) = self.name_first(row.name(), row.lit(), area, colors.ink) {
            canvas.text(row.place(), place, Fit::RightPath, colors.dim);
        }
    }

    /// A row of the launcher: the name above, the place below, the keys at the
    /// right. Returns where the place is.
    fn two_lines(
        &self,
        top: i32,
        title: &str,
        lit: &[u32],
        detail: (&str, Fit),
        color: u32,
        hint: Hint,
    ) -> Rect {
        let (it, canvas, colors) = (self.it, self.canvas, &self.theme.palette);
        let mut area = self.line(self.tile(top).right + it.scale(12), top);
        let end = area.right - it.scale(6);
        area.right -= it.scale(if hint.is_there() { 56 } else { 4 });
        let below = self.lines(area, title, lit, color, detail);

        if hint.key == Key::Enter {
            let (width, height, edge) = (it.scale(46), it.scale(22), it.scale(1));
            let key = Rect::at(end - width, top + (it.row_height() - height) / 2, width, height);
            canvas.rounded(key, it.scale(5), &self.theme.border);
            canvas.rounded(key.inset(edge), it.scale(4), &self.theme.raised);
            self.word(&hint.key(), key, Fit::Center, colors.raised, hint.copied);
        } else if hint.is_there() {
            let keys = Rect { left: area.right, right: end, ..area };
            self.word(&hint.key(), keys, Fit::Right, colors.background, hint.copied);
        }

        below
    }

    /// A name with the letters the query found in the accent color. One that
    /// does not fit is drawn plain: "…" cannot be put after several pieces.
    fn highlighted(&self, text: &str, lit: &[u32], area: Rect, color: u32) {
        let mut text = units(text);

        if lit.is_empty() || self.canvas.width(&text) > area.width() {
            self.canvas.units(&mut text, area, Fit::Left, color);
            return;
        }

        let mut left = area.left;

        for (run, is_lit) in runs(text.len(), lit) {
            let color = if is_lit { self.theme.palette.accent } else { color };
            let run = &mut text[run];
            self.canvas.units(run, Rect { left, ..area }, Fit::Left, color);
            left += self.canvas.width(run);
        }
    }
}

impl Row {
    /// The letters to light up. A title is not what the query looked at.
    fn lit(&self) -> &[u32] {
        if self.title.is_some() { &[] } else { &self.positions }
    }
}

/// How far text of the width `full` is to be slid to the left for the caret to
/// be in `room`, moving it as little as possible.
fn scrolled(before: i32, caret: i32, full: i32, room: i32) -> i32 {
    before.max(caret - room).min(caret).clamp(0, (full - room).max(0))
}

/// Cuts a text into pieces that are lit and pieces that are not.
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

    use glide_core::settings::Settings;

    use super::*;
    use crate::gdi::tests::texts;
    use crate::launcher::tests::{launcher, window};
    use crate::layout::Mode;

    /// Every text has the height it needs, and one that is too wide says so.
    #[test]
    fn no_text_is_cut_off() {
        let row = |kind, path: &str, title: Option<&str>| Row {
            kind,
            path: path.to_owned(),
            is_directory: false,
            title: title.map(str::to_owned),
            positions: vec![0, 1],
        };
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
            row(Kind::Command, commands::SETTINGS, Some("Glide Options")),
        ]
        .into();

        for (is_bar, dpi) in
            [false, true].into_iter().flat_map(|bar| [96, 120, 144, 192, 288].map(|dpi| (bar, dpi)))
        {
            let it = launcher(Settings::default());

            if is_bar {
                it.place.mode.set(Mode::Explorer);
                it.place.owner.set(window(Rect::at(100, 100, 1500, 800)));
            }

            let check = |what: &str| {
                it.place_on(Rect::at(0, 0, 1920, 1032), dpi);
                assert_eq!(it.is_compact(), is_bar);
                let texts = texts(|| it.paint());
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
